// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

mod instruction;
mod irq;

use std::cell::RefCell;
use std::rc::Rc;

use bitmask_enum::bitmask;
use instruction::{DecodedOperation, Instruction, OperationFlags};
pub use irq::IrqRequester;

use crate::console;
use crate::emulator::{MemoryMap, PeripheralValue};

#[derive(Clone)]
pub struct Motorola68k<'a>
{
	peripherals: MemoryMap<'a, u32>,
	#[allow(unused)]
	clock_frequency: u32,
	inner: Rc<RefCell<Motorola68kInner<'a>>>,
}

struct Motorola68kInner<'a>
{
	peripherals: MemoryMap<'a, u32>,
	interrupt_requesters: [Option<Rc<RefCell<dyn IrqRequester + 'a>>>; 7],

	// There are 8 data registers, 7 address registers, 3 stack pointers,
	// a program counter and a status register in a m68k
	d: [u32; 8],
	a: [u32; 7],
	system_stack_pointer: u32,
	#[allow(unused)]
	interrupt_stack_pointer: u32,
	user_stack_pointer: u32,
	program_counter: u32,

	status: M68kStatusBits,
	// What IRQs are pending execution (7 levels, masked by the status register IRQ bits)
	pending_irqs: u8,

	trap_state: bool,
}

#[bitmask(u16)]
enum M68kStatusBits
{
	// User byte bit meanings
	Carry = 1 << 0,
	Overflow = 1 << 1,
	Zero = 1 << 2,
	Negative = 1 << 3,
	Extend = 1 << 4,

	// System byte bit meanings
	// 8-10 are interrupt bits
	Supervisor = 1 << 13,
	Trace = 1 << 15,
}

#[derive(Debug, PartialEq, Eq)]
pub enum StepResult
{
	Valid,
	Trap,
	Invalid,
	Stop,
}

trait Cast<T>: Sized
{
	fn cast_into(self) -> T;
	fn cast_from(value: T) -> Self;
}

trait UnderlyingStorageFor: Sized
{
	type Width8: Default + PeripheralValue + Into<Self>;
	type Width16: Default + PeripheralValue + Into<Self>;
	type Width32: Default + PeripheralValue + Into<Self>;
}

impl<'a> Motorola68k<'a>
{
	pub fn new(peripherals: MemoryMap<'a, u32>, clock_frequency: u32) -> Self
	{
		Self {
			peripherals: peripherals.clone(),
			clock_frequency,
			inner: Rc::new(RefCell::new(Motorola68kInner::new(peripherals))),
		}
	}

	pub fn execute_from(&mut self, entry_address: u32, stack_top: u32, as_user: bool)
	{
		self.inner.borrow_mut().execute_from(entry_address, stack_top, as_user);
	}

	#[cfg(test)]
	pub(self) fn execute_from_exception(&mut self, entry_address: u32, stack_top: u32, vector_number: u8)
	{
		self.inner
			.borrow_mut()
			.execute_from_exception(entry_address, stack_top, vector_number);
	}

	pub fn execute_to_return(&mut self, entry_address: u32, stack_top: u32, as_user: bool) -> bool
	{
		// Set up where we're going to execute from
		self.execute_from(entry_address, stack_top, as_user);
		// Now run till we RTS and hit the sentinel program counter state
		loop {
			// Grab the program counter at the start
			let program_counter = self.read_program_counter();
			// Try and run another instruction
			let result = self.step();
			// Check that something bad didn't happen
			if matches!(result, StepResult::Trap | StepResult::Invalid) {
				// Something bad happened, so display the program counter at the faulting instruction and restore it
				console::debug!("Bad instruction at 0x{program_counter:06x}");
				self.inner.borrow_mut().program_counter = program_counter;
				return false;
			}
			// Check for the sentinel program counter value
			if self.inner.borrow().program_counter == 0xffffffff {
				return true;
			}
		}
	}

	pub fn request_interrupt(&mut self, level: u8)
	{
		self.inner.borrow_mut().request_interrupt(level);
	}

	pub fn register_interrupt_requester(&mut self, requester: Rc<RefCell<dyn IrqRequester + 'a>>)
	{
		self.inner.borrow_mut().register_interrupt_requester(requester);
	}

	pub fn has_pending_interrupts(&self) -> bool
	{
		self.inner.borrow().has_pending_interrupts()
	}

	pub fn read_data_register(&self, reg: usize) -> u32
	{
		self.inner.borrow().read_data_register(reg)
	}

	pub fn write_data_register(&self, reg: usize, value: u32)
	{
		self.inner.borrow_mut().write_data_register(reg, value);
	}

	pub fn read_addr_register(&self, reg: usize) -> u32
	{
		self.inner.borrow().read_addr_register(reg)
	}

	pub fn write_addr_register(&self, reg: usize, value: u32)
	{
		self.inner.borrow_mut().write_addr_register(reg, value);
	}

	pub fn read_program_counter(&self) -> u32
	{
		self.inner.borrow().read_program_counter()
	}

	pub fn read_status(&self) -> u16
	{
		self.inner.borrow().read_status()
	}

	#[cfg(test)]
	pub(self) fn write_status(&mut self, value: u16)
	{
		self.inner.borrow_mut().write_status(value);
	}

	pub fn step(&mut self) -> StepResult
	{
		// See if there are any pending interrupt requests
		if Motorola68kInner::check_pending_irqs(&self.inner) {
			// There was, so return a step result indicating we "executed" an "instruction"
			return StepResult::Valid;
		}
		// Start by fetching a u16 for the instruction and trying to decode it
		let raw_insn = self.peripherals.read_address::<u16>(self.read_program_counter());
		let insn: DecodedOperation = raw_insn.into();
		let mut inner = self.inner.borrow_mut();
		inner.program_counter += 2;
		// Now we have an instruction to run, try to dispatch it
		inner.step(raw_insn, &insn)
	}

	pub fn advance_clock(&mut self) -> bool
	{
		// Let's run an instruction
		let result = self.step();
		let mut inner = self.inner.borrow_mut();
		// Unpack if the instruction trapped
		inner.trap_state = result == StepResult::Trap;
		// If this was a trap instruction or was not a valid instruction, reset the program counter back
		// an instruction so display works right
		if result == StepResult::Invalid || inner.trap_state {
			inner.program_counter -= 2;
		}
		// Return if the instruction was valid
		result == StepResult::Valid
	}

	pub fn trapped(&mut self) -> bool
	{
		self.inner.borrow_mut().trapped()
	}

	pub fn display_regs(&self)
	{
		self.inner.borrow().display_regs()
	}
}

impl<'a> Motorola68kInner<'a>
{
	pub fn new(peripherals: MemoryMap<'a, u32>) -> Self
	{
		Self {
			peripherals,
			interrupt_requesters: [const { None }; 7],

			d: [0; 8],
			a: [0; 7],
			system_stack_pointer: 0,
			interrupt_stack_pointer: 0,
			user_stack_pointer: 0,
			program_counter: u32::MAX,

			// By default the system starts up in supervisor (system) mode
			status: M68kStatusBits::Supervisor,
			pending_irqs: 0,

			trap_state: false,
		}
	}

	pub fn execute_from(&mut self, entry_address: u32, stack_top: u32, as_user: bool)
	{
		// Copy in the new program counter value, and set up the stack pointer and CPU state
		self.program_counter = entry_address;
		if as_user {
			self.user_stack_pointer = stack_top;
			self.status &= !M68kStatusBits::Supervisor;
		} else {
			self.system_stack_pointer = stack_top;
			self.status |= M68kStatusBits::Supervisor;
		}
		// Set up a sentinel value on the stack for RTS to hit to tell us we're done
		let stack_pointer = *self.active_stack_pointer() - 4;
		self.peripherals.write_address::<u32>(stack_pointer, 0xffffffff);
		*self.active_stack_pointer_mut() = stack_pointer;
	}

	#[cfg(test)]
	pub(self) fn execute_from_exception(&mut self, entry_address: u32, stack_top: u32, vector_number: u8)
	{
		// Copy in the new program counter value
		self.program_counter = entry_address;
		// Force supervisor mode
		self.status |= M68kStatusBits::Supervisor;
		// Start stacking up a throwaway exception frame at the new stack top
		let mut stack_pointer = stack_top - 2;
		// Stack the start of a throwaway frame for the selected vector number
		self.peripherals
			.write_address(stack_pointer, 0x1000 | ((vector_number as u16) << 2));
		// Set up a sentinel value on the stack for RTE to hit to tell us we're done
		stack_pointer -= 4;
		self.peripherals.write_address(stack_pointer, u32::MAX);
		// Set up a dummy status register to complete the exception frame
		stack_pointer -= 2;
		self.peripherals.write_address::<u16>(stack_pointer, 0x0000);
		*self.active_stack_pointer_mut() = stack_pointer;
	}

	pub fn request_interrupt(&mut self, level: u8)
	{
		// Make sure the caller isn't asking for an insane interrupt level, then mark it pending
		if level > 0 && level <= 7 {
			self.pending_irqs |= 1 << level;
		}
	}

	pub fn register_interrupt_requester(&mut self, requester: Rc<RefCell<dyn IrqRequester + 'a>>)
	{
		// Extract what IRQ level this is for
		let level = requester.borrow().irq_level();
		// Stick it in the requesters array
		self.interrupt_requesters[level as usize] = Some(requester);
	}

	fn check_pending_irqs(this: &Rc<RefCell<Self>>) -> bool
	{
		// Extract the current exception mask from the status register
		let min_irq_priority = ((this.borrow().status.bits & 0x0700) >> 8) as u8;
		// Calculate a mask from this number
		let irq_mask = !((1u16 << (min_irq_priority + 1)) - 1) as u8;
		// Now see which (if any) pending IRQ bits are still set (level 7 is always allowed, it is NMI)
		let unmasked_irqs = this.borrow().pending_irqs & (irq_mask | 0x80);
		// If there are no bits set, we're done here..
		if unmasked_irqs == 0 {
			return false;
		}

		// Otherwise, figure out which priorty level of IRQ to stack
		for slot in 0..7 - min_irq_priority {
			let level = 7 - slot;
			// Check if this priorty is pending (level is a number from 0 to 7, but we have
			// to step backwards through the priorities)
			let irq_pending = unmasked_irqs & (1 << level);
			if irq_pending == 0 {
				continue;
			}
			// Ok, we've identified the current most high priority pending interrupt, clear it from pending
			this.borrow_mut().pending_irqs &= !(1 << level);
			// Dispatch it using any available interrupt requester
			let requester = this.borrow().interrupt_requesters[level as usize].clone();
			if let Some(requester) = requester {
				// Identify the IRQ cause and stack the associated vector address
				let cause = requester.borrow_mut().irq_cause();
				this.borrow_mut().stage_irq_call((cause as u32) << 2);
			} else {
				// Turn this IRQ level into a request for the associated autovector slot and stack that
				this.borrow_mut().stage_irq_call((level as u32 + 24) << 2);
			}
			// Mask any further IRQs at this level till the IRQ is handled
			this.borrow_mut().mask_irqs(level);
		}

		// We entered an IRQ in this cycle, so step needs to stop here
		true
	}

	pub fn has_pending_interrupts(&self) -> bool
	{
		// Extract the current exception mask from the status register
		let min_irq_priority = ((self.status.bits & 0x0700) >> 8) as u8;
		// Calculate a mask from this number
		let irq_mask = !((1 << (min_irq_priority + 1)) - 1) as u8;
		// Now see which (if any) pending IRQ bits are still set (level 7 is always allowed, it is NMI)
		let unmasked_irqs = self.pending_irqs & (irq_mask | 0x80);
		unmasked_irqs != 0
	}

	fn mask_irqs(&mut self, level: u8)
	{
		// Extract the status register minus the current mask value
		let status_reg = self.status.bits & 0xf8ff;
		// Set the new one masking the new IRQ level
		self.status.bits = status_reg | (((level & 0x07) as u16) << 8);
	}

	fn stage_irq_call(&mut self, vector_address: u32)
	{
		// Grab the old status register value
		let status = self.status.bits;
		// Force supervisor mode
		self.status |= M68kStatusBits::Supervisor;
		// Grab the active stack and start stacking up a throwaway exception frame
		let mut stack_pointer = *self.active_stack_pointer();
		// Stack the start of a throwaway frame for the selected vector number
		stack_pointer -= 2;
		self.peripherals
			.write_address(stack_pointer, (0x1000 | (vector_address & 0x0fff)) as u16);
		// Push the current program counter to the stack and set it to value at the requested vector address
		stack_pointer -= 4;
		self.peripherals.write_address(stack_pointer, self.program_counter);
		self.program_counter = self.peripherals.read_address(vector_address);
		// Stack up the previous status register to be restored on RTE
		stack_pointer -= 2;
		self.peripherals.write_address(stack_pointer, status);
		// Write the stack pointer back now we're done modifying it
		*self.active_stack_pointer_mut() = stack_pointer;
	}

	fn data_register(&self, reg: usize) -> &u32
	{
		&self.d[reg]
	}

	fn data_register_mut(&mut self, reg: usize) -> &mut u32
	{
		&mut self.d[reg]
	}

	fn addr_register(&self, reg: usize) -> &u32
	{
		if reg == 7 {
			self.active_stack_pointer()
		} else {
			&self.a[reg]
		}
	}

	fn addr_register_mut(&mut self, reg: usize) -> &mut u32
	{
		if reg == 7 {
			self.active_stack_pointer_mut()
		} else {
			&mut self.a[reg]
		}
	}

	pub fn read_data_register(&self, reg: usize) -> u32
	{
		*self.data_register(reg)
	}

	pub fn write_data_register(&mut self, reg: usize, value: u32)
	{
		*self.data_register_mut(reg) = value;
	}

	pub fn read_addr_register(&self, reg: usize) -> u32
	{
		*self.addr_register(reg)
	}

	pub fn write_addr_register(&mut self, reg: usize, value: u32)
	{
		*self.addr_register_mut(reg) = value;
	}

	pub fn read_program_counter(&self) -> u32
	{
		self.program_counter
	}

	pub fn read_status(&self) -> u16
	{
		self.status.bits
	}

	#[cfg(test)]
	pub(self) fn write_status(&mut self, value: u16)
	{
		self.status.bits = value;
	}

	pub fn step(&mut self, raw_insn: u16, insn: &DecodedOperation) -> StepResult
	{
		match insn.operation {
			Instruction::Add => return self.dispatch_add(insn),
			Instruction::Adda => return self.dispatch_adda(insn),
			Instruction::Addi => return self.dispatch_addi(insn),
			Instruction::Addq => return self.dispatch_addq(insn),
			Instruction::Addx => return self.dispatch_addx(insn),
			Instruction::And => return self.dispatch_and(insn),
			Instruction::Andi => return self.dispatch_andi(insn),
			Instruction::Asl => return self.dispatch_asl(insn),
			Instruction::Asr => return self.dispatch_asr(insn),
			Instruction::Bcc => return self.dispatch_bcc(insn),
			Instruction::Bclr => return self.dispatch_bclr(insn),
			Instruction::Bra => return self.dispatch_bra(insn),
			Instruction::Bset => return self.dispatch_bset(insn),
			Instruction::Bsr => return self.dispatch_bsr(insn),
			Instruction::Btst => return self.dispatch_btst(insn),
			Instruction::Cinva | Instruction::Cinvl | Instruction::Cinvp => return self.dispatch_cinv(insn),
			Instruction::Clr => return self.dispatch_clr(insn),
			Instruction::Cmp => return self.dispatch_cmp(insn),
			Instruction::Cmpa => return self.dispatch_cmpa(insn),
			Instruction::Cmpi => return self.dispatch_cmpi(insn),
			Instruction::Cpusha | Instruction::Cpushl | Instruction::Cpushp => return self.dispatch_cpush(insn),
			Instruction::Dbcc => return self.dispatch_dbcc(insn),
			Instruction::Divs => return self.dispatch_divs(insn),
			Instruction::Divu => return self.dispatch_divu(insn),
			Instruction::Eor => return self.dispatch_eor(insn),
			Instruction::Eori => return self.dispatch_eori(insn),
			Instruction::Ext => return self.dispatch_ext(insn),
			Instruction::Extb => return self.dispatch_extb(insn),
			Instruction::Illegal => return self.dispatch_illegal(),
			Instruction::Jmp => return self.dispatch_jmp(insn),
			Instruction::Jsr => return self.dispatch_jsr(insn),
			Instruction::Lea => return self.dispatch_lea(insn),
			Instruction::Link => return self.dispatch_link(insn),
			Instruction::Lsl => return self.dispatch_lsl(insn),
			Instruction::Lsr => return self.dispatch_lsr(insn),
			Instruction::Move => return self.dispatch_move(insn),
			Instruction::Movea => return self.dispatch_movea(insn),
			Instruction::Movem => return self.dispatch_movem(insn),
			Instruction::Movep => return self.dispatch_movep(insn),
			Instruction::Moveq => return self.dispatch_moveq(insn),
			Instruction::Muls => return self.dispatch_muls(insn),
			Instruction::Mulu => return self.dispatch_mulu(insn),
			Instruction::Neg => return self.dispatch_neg(insn),
			Instruction::Nop => return StepResult::Valid,
			Instruction::Or => return self.dispatch_or(insn),
			Instruction::Ori => return self.dispatch_ori(insn),
			Instruction::Rte => return self.dispatch_rte(),
			Instruction::Rts => return self.dispatch_rts(),
			Instruction::Scc => return self.dispatch_scc(insn),
			Instruction::Stop => return self.dispatch_stop(insn),
			Instruction::Sub => return self.dispatch_sub(insn),
			Instruction::Suba => return self.dispatch_suba(insn),
			Instruction::Subi => return self.dispatch_subi(insn),
			Instruction::Subq => return self.dispatch_subq(insn),
			Instruction::Swap => return self.dispatch_swap(insn),
			Instruction::Trap => return self.dispatch_trap(insn),
			Instruction::Tst => return self.dispatch_tst(insn),
			Instruction::Unlk => return self.dispatch_unlk(insn),
			_ => {},
		}

		console::debug!("Unimplemented instruction {raw_insn:04x} encountered, aborting");
		StepResult::Invalid
	}

	pub fn trapped(&self) -> bool
	{
		self.trap_state
	}

	pub fn display_regs(&self)
	{
		// Start by displaying the d-regs
		for idx in 0..8 {
			if (idx & 3) == 0 {
				print!(" [DBG] ");
			}
			print!("  d{idx}: {:08x}", self.d[idx]);

			if (idx & 3) == 3 {
				println!()
			} else {
				print!(" ");
			}
		}

		// Now the a-regs, including the active the stack pointer
		for idx in 0..8 {
			if (idx & 3) == 0 {
				print!(" [DBG] ");
			}
			if idx != 7 {
				print!("  a{idx}: {:08x}", self.a[idx]);
			} else {
				print!(
					"  a7: {:08x}",
					if self.status.contains(M68kStatusBits::Supervisor) {
						self.system_stack_pointer
					} else {
						self.user_stack_pointer
					}
				);
			}

			if (idx & 3) == 3 {
				println!()
			} else {
				print!(" ");
			}
		}

		// Now display the stack pointers, program counter, and finally the status register
		console::debug!(
			" ssp: {:08x}  usp: {:08x}   pc: {:08x}   sr: {:04x}",
			self.system_stack_pointer,
			self.user_stack_pointer,
			self.program_counter,
			self.status.bits
		);

		// Display the current instruction pointed to by the program counter
		let raw_instruction = self.peripherals.read_address::<u16>(self.program_counter);
		let instruction: DecodedOperation = raw_instruction.into();
		console::debug!("insn: {raw_instruction:04x}");
		instruction.display_at(self.program_counter);
	}

	fn read_index(&mut self, extension: u16) -> i32
	{
		// Get the index value that will be used
		let index = {
			let needs_extending = (extension & 0x0800) == 0;
			// Extract out the register value that will be used to construct this index
			let value = {
				// Determine data or address, then extract that register's value
				if (extension & 0x8000) != 0 {
					self.a[((extension & 0x7000) >> 12) as usize]
				} else {
					self.d[((extension & 0x7000) >> 12) as usize]
				}
			};
			// Fix up anything that we need to fix up
			if needs_extending {
				value as i16 as i32
			} else {
				value as i32
			}
		};
		// Extract what scaling it needs, and dispatch
		match extension & 0x0600 {
			// * 1
			0x0000 => index,
			// * 2
			0x0200 => index * 2,
			// * 4
			0x0400 => index * 4,
			// * 8
			0x0600 => index * 8,
			_ => unreachable!(),
		}
	}

	fn read_extra_displacement(&mut self, displacement_size: u16) -> i32
	{
		match displacement_size {
			// s16 displacement follows
			2 => {
				let result = self.peripherals.read_address::<i16>(self.program_counter);
				self.program_counter += 2;
				result as i32
			},
			// s32 displacement follows
			3 => {
				let result = self.peripherals.read_address::<i32>(self.program_counter);
				self.program_counter += 4;
				result
			},
			// No displacement follows (or we got the reserved size)
			_ => 0,
		}
	}

	fn read_immediate_unsigned(&mut self, immediate_size: usize) -> u32
	{
		// Extract the immediate from just after the instruction
		let immedate = match immediate_size {
			1 => self.peripherals.read_address::<u16>(self.program_counter) as u8 as u32,
			2 => self.peripherals.read_address::<u16>(self.program_counter) as u32,
			_ => self.peripherals.read_address::<u32>(self.program_counter),
		};

		// Adjust the program counter by the number of u16's just consumed
		self.program_counter += if immediate_size == 4 {
			4
		} else {
			2
		};
		immedate
	}

	fn read_immediate_signed(&mut self, immediate_size: usize) -> i32
	{
		// Extract the immediate from just after the instruction
		let immedate = match immediate_size {
			1 => self.peripherals.read_address::<i16>(self.program_counter) as i8 as i32,
			2 => self.peripherals.read_address::<i16>(self.program_counter) as i32,
			_ => self.peripherals.read_address::<i32>(self.program_counter),
		};

		// Adjust the program counter by the number of u16's just consumed
		self.program_counter += if immediate_size == 4 {
			4
		} else {
			2
		};
		immedate
	}

	fn compute_indrect(&mut self, base_address: u32) -> u32
	{
		let extra = self.peripherals.read_address::<u16>(self.program_counter);
		self.program_counter += 2;
		// Determine which extension mode we're in
		if (extra & 0x0100) != 0 {
			// Figure out what do for the base displacement
			let base_displacement = {
				// If it's suppressed, make it 0
				if (extra & 0x0080) != 0 {
					0
				} else {
					// Otherwise, determine how many bytes follow and read them
					self.read_extra_displacement((extra & 0x0030) >> 4)
				}
			};
			// Now the index, which can also be suppressed
			let index = if (extra & 0x0040) == 0 {
				self.read_index(extra)
			} else {
				0
			};
			// Extract the indirection action selection
			let action = extra & 0x0007;
			let outer_displacement = {
				// If it is 4, for any reason, that is reserved and should be ignored
				if action == 4 {
					0
				}
				// If the index is being suppressed, it changes what happens next
				else if (extra & 0x0040) != 0 {
					// If the action is above 4, it is reserved in this mode
					if action > 4 {
						0
					} else {
						self.read_extra_displacement(action)
					}
				}
				// All combinations are allowed, get the displacement back
				else {
					self.read_extra_displacement(action & 0x0003)
				}
			};

			// If indexing is being suppressed
			if (extra & 0x0040) != 0 {
				// Determine what outer displacement needs applying (treat reserved modes as no memory indirection)
				// Memory Indirect with Outer Displacement
				if let 1..=3 = action {
					// Start by pulling back the indirect memory address to use
					let indirect_address = self
						.peripherals
						.read_address::<u32>(base_address.wrapping_add_signed(base_displacement));
					// Now compute the final address
					return indirect_address.wrapping_add_signed(outer_displacement);
				}
			} else {
				// Determine what outer displacement needs applying (treat reserved modes as no memory indirection)
				match action {
					// Indirect Pre-Indexed with Outer Displacement
					1..=3 => {
						// Start by pulling back the indexed indirect memory address to use
						let indirect_address = self.peripherals.read_address::<u32>(
							base_address
								.wrapping_add_signed(base_displacement)
								.wrapping_add_signed(index),
						);
						// Now build the final address
						return indirect_address.wrapping_add_signed(outer_displacement);
					},
					// Indirect Post-Indexed with Outer Displacement
					5..=7 => {
						// Start by pulling back the indirect memory address to use
						let indirect_address = self
							.peripherals
							.read_address::<u32>(base_address.wrapping_add_signed(base_displacement));
						// Now build the indexed final address
						return indirect_address
							.wrapping_add_signed(index)
							.wrapping_add_signed(outer_displacement);
					},
					_ => {},
				}
			}

			base_address
				.wrapping_add_signed(base_displacement)
				.wrapping_add_signed(index)
		} else {
			let index = self.read_index(extra);
			let displacement = extra as i8;
			base_address
				.wrapping_add_signed(displacement as i32)
				.wrapping_add_signed(index)
		}
	}

	fn compute_effective_address(&mut self, mode: u8, reg: u8, operation_size: usize) -> u32
	{
		match mode {
			// (An)
			2 => *self.addr_register(reg as usize),
			// (An)+
			3 => {
				let ptr = *self.addr_register(reg as usize);
				// Special-case for the stack pointer to maintain alignment
				if reg == 7 && operation_size == 1 {
					*self.addr_register_mut(reg as usize) = ptr + 2;
				} else {
					*self.addr_register_mut(reg as usize) = ptr + operation_size as u32;
				}
				ptr
			},
			// -(An)
			4 => {
				let ptr = *self.addr_register(reg as usize) - {
					// Special-case for the stack pointer to maintain alignment
					if reg == 7 && operation_size == 1 {
						2
					} else {
						operation_size as u32
					}
				};
				*self.addr_register_mut(reg as usize) = ptr;
				ptr
			},
			// (d16,An)
			5 => {
				let displacement = self.peripherals.read_address::<i16>(self.program_counter);
				self.program_counter += 2;
				self.addr_register(reg as usize)
					.wrapping_add_signed(displacement as i32)
			},
			// (d8,An,Xn.SIZE*SCALE), (bd,An,Xn.SIZE*SCALE),
			// ([bd,An],Xn.SIZE*SCALE,od), and ([bd,An,Xn.SIZE*SCALE].od)
			6 => self.compute_indrect(*self.addr_register(reg as usize)),
			// PC-rel and absolute modes
			7 => match reg {
				// (xxx).W
				0 => {
					let ptr = self.peripherals.read_address::<i16>(self.program_counter);
					self.program_counter += 2;
					ptr as i32 as u32
				},
				// (xxx).L
				1 => {
					let ptr = self.peripherals.read_address::<i32>(self.program_counter);
					self.program_counter += 4;
					ptr as u32
				},
				// (d16,PC)
				2 => {
					let ptr = self
						.program_counter
						.wrapping_add_signed(self.peripherals.read_address::<i16>(self.program_counter) as i32);
					self.program_counter += 2;
					ptr
				},
				// (d8,PC,Xn.SIZE*SCALE), (bd,PC,Xn.SIZE*SCALE),
				// ([bd,PC],Xn.SIZE*SCALE,od), and ([bd,PC,Xn.SIZE*SCALE],od)
				3 => self.compute_indrect(self.program_counter),
				// #<xxx>
				4 => {
					// u8 and u16 operation is trivial enough
					if operation_size == 1 || operation_size == 2 {
						// Read the u16 that follows the instruction
						let value = self.peripherals.read_address::<u16>(self.program_counter);
						self.program_counter += 2;
						// Truncate if only a byte is needed
						if operation_size == 1 {
							value as u8 as u32
						} else {
							value as u32
						}
					}
					// u32 is even easier, just read the u32 and return it
					else if operation_size == 4 {
						let value = self.peripherals.read_address::<u32>(self.program_counter);
						self.program_counter += 4;
						value
					} else {
						// TODO: Deal with float modes
						todo!()
					}
				},
				_ => unreachable!(),
			},
			_ => u32::MAX,
		}
	}

	fn read_value<T>(&self, mode: u8, reg: u8, address: u32) -> T
	where
		T: Default + PeripheralValue,
		u32: Cast<T>,
	{
		// Dispatch the effective addressing mode used
		match mode {
			// Dn
			0 => (*self.data_register(reg as usize)).cast_into(),
			// An
			1 => (*self.addr_register(reg as usize)).cast_into(),
			_ => {
				if mode == 7 && reg == 4 {
					// #<xxx> form so just return the value
					address.cast_into()
				} else {
					// Everything else needs us to actually access memory
					self.peripherals.read_address(address)
				}
			},
		}
	}

	fn read_value_sized<T>(&self, mode: u8, reg: u8, address: u32, operation_size: usize) -> T
	where
		T: UnderlyingStorageFor,
		u32: Cast<<T as UnderlyingStorageFor>::Width8>
			+ Cast<<T as UnderlyingStorageFor>::Width16>
			+ Cast<<T as UnderlyingStorageFor>::Width32>,
	{
		// Dispatch the access width requested
		match operation_size {
			1 => self.read_value::<T::Width8>(mode, reg, address).into(),
			2 => self.read_value::<T::Width16>(mode, reg, address).into(),
			4 => self.read_value::<T::Width32>(mode, reg, address).into(),
			_ => unreachable!(),
		}
	}

	fn read_effective_address<T>(&mut self, mode: u8, reg: u8, operation_size: u8) -> T
	where
		T: UnderlyingStorageFor,
		u32: Cast<<T as UnderlyingStorageFor>::Width8>
			+ Cast<<T as UnderlyingStorageFor>::Width16>
			+ Cast<<T as UnderlyingStorageFor>::Width32>,
	{
		// Compute the effective address to use and read
		let effective_address = self.compute_effective_address(mode, reg, operation_size as usize);
		self.read_value_sized(mode, reg, effective_address, operation_size as usize)
	}

	fn write_value<T>(&mut self, mode: u8, reg: u8, address: u32, value: T)
	where
		T: PeripheralValue,
		u32: Cast<T>,
	{
		let mask = ((1u64 << (size_of::<T>() * 8)) - 1) as u32;
		match mode {
			// Dn
			0 => {
				// Mask out bits that need touching for this write, then put the new value for the register
				// in via bitwise or to preserve the value of the untouched bits
				*self.data_register_mut(reg as usize) &= !mask;
				*self.data_register_mut(reg as usize) |= u32::cast_from(value);
			},
			// An
			1 => {
				// Mask out bits that need touching for this write, then put the new value for the register
				// in via bitwise or to preserve the value of the untouched bits
				*self.addr_register_mut(reg as usize) &= !mask;
				*self.addr_register_mut(reg as usize) |= u32::cast_from(value);
			},
			_ => self.peripherals.write_address(address, value),
		}
	}

	fn write_value_sized<T>(&mut self, mode: u8, reg: u8, address: u32, operation_size: usize, value: T)
	where
		T: UnderlyingStorageFor
			+ Cast<<T as UnderlyingStorageFor>::Width8>
			+ Cast<<T as UnderlyingStorageFor>::Width16>
			+ Cast<<T as UnderlyingStorageFor>::Width32>,
		u32: Cast<<T as UnderlyingStorageFor>::Width8>
			+ Cast<<T as UnderlyingStorageFor>::Width16>
			+ Cast<<T as UnderlyingStorageFor>::Width32>,
	{
		// Dispatch the access width requested
		match operation_size {
			1 => self.write_value::<T::Width8>(mode, reg, address, value.cast_into()),
			2 => self.write_value::<T::Width16>(mode, reg, address, value.cast_into()),
			4 => self.write_value::<T::Width32>(mode, reg, address, value.cast_into()),
			_ => unreachable!(),
		}
	}

	fn write_effective_address<T>(&mut self, mode: u8, reg: u8, operation_size: usize, value: T)
	where
		T: UnderlyingStorageFor
			+ Cast<<T as UnderlyingStorageFor>::Width8>
			+ Cast<<T as UnderlyingStorageFor>::Width16>
			+ Cast<<T as UnderlyingStorageFor>::Width32>,
		u32: Cast<<T as UnderlyingStorageFor>::Width8>
			+ Cast<<T as UnderlyingStorageFor>::Width16>
			+ Cast<<T as UnderlyingStorageFor>::Width32>,
	{
		// Compute the effective address to use and write
		let effective_address = self.compute_effective_address(mode, reg, operation_size);
		self.write_value_sized(mode, reg, effective_address, operation_size, value);
	}

	fn active_stack_pointer(&self) -> &u32
	{
		if self.status.contains(M68kStatusBits::Supervisor) {
			&self.system_stack_pointer
		} else {
			&self.user_stack_pointer
		}
	}

	fn active_stack_pointer_mut(&mut self) -> &mut u32
	{
		if self.status.contains(M68kStatusBits::Supervisor) {
			&mut self.system_stack_pointer
		} else {
			&mut self.user_stack_pointer
		}
	}

	fn read_immediate_displacement(&mut self, insn: &DecodedOperation) -> i32
	{
		if insn.trailing_bytes == 0 {
			// If the branch includes the displacement in the instruction itself, extract and sign extend it
			(insn.rx as i8) as i32
		} else if insn.trailing_bytes == 2 {
			// If the branch is for a 16-bit displacement, extract, and sign-extend it
			self.peripherals.read_address::<i16>(self.program_counter) as i32
		} else {
			// Otherwise, extract a 32-bit displacement
			self.peripherals.read_address(self.program_counter)
		}
	}

	fn check_condition(&self, condition: u8) -> bool
	{
		match condition {
			// T
			0x0 => true,
			// F
			0x1 => false,
			// HI
			0x2 => self.status.excludes(M68kStatusBits::Carry | M68kStatusBits::Zero),
			// LS
			0x3 => self.status.includes(M68kStatusBits::Carry) || self.status.includes(M68kStatusBits::Zero),
			// CC
			0x4 => self.status.excludes(M68kStatusBits::Carry),
			// CS
			0x5 => self.status.includes(M68kStatusBits::Carry),
			// NE
			0x6 => self.status.excludes(M68kStatusBits::Zero),
			// EQ
			0x7 => self.status.includes(M68kStatusBits::Zero),
			// VC
			0x8 => self.status.excludes(M68kStatusBits::Overflow),
			// VS
			0x9 => self.status.includes(M68kStatusBits::Overflow),
			// PL
			0xa => self.status.excludes(M68kStatusBits::Negative),
			// MI
			0xb => self.status.includes(M68kStatusBits::Negative),
			// GE
			0xc => {
				self.status
					.includes(M68kStatusBits::Negative | M68kStatusBits::Overflow) ||
					self.status
						.excludes(M68kStatusBits::Negative | M68kStatusBits::Overflow)
			},
			// LT
			0xd => {
				(self.status.includes(M68kStatusBits::Negative) && self.status.excludes(M68kStatusBits::Overflow)) ||
					(self.status.excludes(M68kStatusBits::Negative) &&
						self.status.includes(M68kStatusBits::Overflow))
			},
			// GT
			0xe => {
				(self
					.status
					.includes(M68kStatusBits::Negative | M68kStatusBits::Overflow) ||
					self.status
						.excludes(M68kStatusBits::Negative | M68kStatusBits::Overflow)) &&
					self.status.excludes(M68kStatusBits::Zero)
			},
			// LE
			0xf => {
				self.status.includes(M68kStatusBits::Zero) ||
					(self.status.includes(M68kStatusBits::Negative) &&
						self.status.excludes(M68kStatusBits::Overflow)) ||
					(self.status.excludes(M68kStatusBits::Negative) &&
						self.status.includes(M68kStatusBits::Overflow))
			},
			_ => unreachable!(),
		}
	}

	fn recompute_status_flags(
		&mut self,
		lhs: u32,
		rhs: u32,
		result: u64,
		operation_size: usize,
		inhibit_extend: bool,
		signed: bool,
	)
	{
		// Compute which bit is the sign bit of the result, and which is the carry
		let sign_bit = 1 << ((8 * operation_size) - 1);
		let carry_bit = if signed {
			1 << 32
		} else {
			1 << (8 * operation_size)
		};

		// Recompute all the flags, starting with the negative bit
		if ((result as u32) & sign_bit) != 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}
		// Then the zero bit
		if (result & (u32::MAX as u64)) == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// Check if overflow occurred during the calculation
		let overflow = {
			// If the sign bits of the inputs disagree, this can't overflow
			if (lhs & sign_bit) != (rhs & sign_bit) {
				false
			} else {
				// However, if they do agree and the sign of the output is different, we did
				(lhs & sign_bit) != ((result as u32) & sign_bit)
			}
		};
		if overflow {
			self.status |= M68kStatusBits::Overflow;
		} else {
			self.status &= !M68kStatusBits::Overflow;
		}
		// Check if we should not be modifying the extend bit
		if inhibit_extend {
			// And finally check and see if the calculation would generate a carry
			if (result & carry_bit) != 0 {
				self.status |= M68kStatusBits::Carry;
			} else {
				self.status &= !M68kStatusBits::Carry;
			}
		} else {
			// And finally check and see if the calculation would generate a carry
			if (result & carry_bit) != 0 {
				self.status |= M68kStatusBits::Extend | M68kStatusBits::Carry;
			} else {
				self.status &= !(M68kStatusBits::Extend | M68kStatusBits::Carry);
			}
		}
	}

	fn recompute_status_flags_shift(&mut self, result: u32, carry: bool, sign_bit: u32, zero: bool)
	{
		// Recompute all the status bits, starting with negative
		if (result & sign_bit) != 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}
		// Now check for zero
		if result == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// Overflow is always cleared
		self.status &= !M68kStatusBits::Overflow;
		// Check if the shift amount was zero or not (inihibits extend changes)
		if zero {
			// Shits of zero always clear the carry bit
			self.status &= !M68kStatusBits::Carry;
		} else {
			// And finally, set carry and extend accordingly
			if carry {
				self.status |= M68kStatusBits::Extend | M68kStatusBits::Carry;
			} else {
				self.status &= !(M68kStatusBits::Extend | M68kStatusBits::Carry);
			}
		}
	}

	fn recompute_status_flags_arithmetic(&mut self, result: u32, carry: bool, overflow: bool, sign_bit: u32)
	{
		// Recompute all the status bits, starting with negative
		if (result & sign_bit) != 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}
		// Now check for zero
		if result == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// Overflow happens if the sign bit changes during shift, but this is computed in advance and passed in to us
		if overflow {
			self.status |= M68kStatusBits::Overflow;
		} else {
			self.status &= !M68kStatusBits::Overflow;
		}
		// And finally, set carry and extend accordingly
		if carry {
			self.status |= M68kStatusBits::Extend | M68kStatusBits::Carry;
		} else {
			self.status &= !(M68kStatusBits::Extend | M68kStatusBits::Carry);
		}
	}

	fn read_data_register_signed(&self, reg: u8, size: usize) -> i32
	{
		// Extract the register's value
		let value = self.d[reg as usize];
		// Properly sign extend it to int32_t based on the operation size to be performed
		if size == 1 {
			value as i8 as i32
		} else if size == 2 {
			value as i16 as i32
		} else {
			value as i32
		}
	}

	fn write_data_register_sized(&mut self, reg: u8, size: usize, value: u32)
	{
		// Write the result back to the register, preserving bits not touched by the width of the operation
		*self.data_register_mut(reg as usize) = {
			// Extract the current register value
			let data = *self.data_register(reg as usize);
			// Narrow the result and overwrite just those bits in the register value
			if size == 1 {
				(data & 0xffffff00) | ((value as u8) as u32)
			} else if size == 2 {
				(data & 0xffff0000) | ((value as u16) as u32)
			} else {
				value
			}
		};
	}

	fn dispatch_add(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Unpack the operation size to a value in bytes
		let operation_size = insn.unpack_size();
		// Figure out the effective address operand as much as possible so we know where to go poking
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Grab the data register value used as one of the operands (add is commutative, so don't care
		// which order we grab them here.. unlike for subtract which matters)
		let lhs = self.read_data_register_signed(insn.rx, operation_size) as u32;
		// Grab the other operand using the computed address
		let rhs = self.read_value_sized::<i32>(insn.mode, insn.ry, effective_address, operation_size) as u32;
		// With the two values retreived, do the addition
		let result = (lhs as u64) + (rhs as u64);

		// Recompute all the flags
		self.recompute_status_flags(lhs, rhs, result, operation_size, false, true);

		// Store the result back
		if insn.op_mode == 0 {
			self.write_data_register_sized(insn.rx, operation_size, result as u32);
		} else {
			self.write_value_sized::<u32>(insn.mode, insn.ry, effective_address, operation_size, result as u32);
		}

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_adda(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Extract the value to be added to the target address register
		let value = self.read_effective_address::<i32>(insn.mode, insn.ry, insn.operation_size);
		// Now update the target address register
		*self.addr_register_mut(insn.rx as usize) = self.addr_register(insn.rx as usize).wrapping_add_signed(value);
		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_addi(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Unpack the operation size to a value in bytes
		let operation_size = insn.unpack_size();
		// Extract the immediate that follows this instruction
		let lhs = self.read_immediate_signed(operation_size) as u32;
		// Figure out the effective address operand as much as possible so we know where to go poking
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Grab the RHS using the computed address
		let rhs = self.read_value_sized::<i32>(insn.mode, insn.ry, effective_address, operation_size) as u32;
		// With the two values retreived, do the addition
		let result = (lhs as u64) + (rhs as u64);

		// Recompute all the flags
		self.recompute_status_flags(lhs, rhs, result, operation_size, false, true);

		// Store the result back and return that this instruction succeeded and was valid
		self.write_value_sized(insn.mode, insn.ry, effective_address, operation_size, result as u32);
		StepResult::Valid
	}

	fn dispatch_addq(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Unpack the operation size to a value in bytes
		let operation_size = insn.unpack_size();
		// Figure out the effective address operand as much as possible so we know where to go poking
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Grab the LHS using the computed address
		let lhs = self.read_value_sized::<i32>(insn.mode, insn.ry, effective_address, operation_size) as u32;
		// Unpack the value to add as the RHS (remapping 0 as 8)
		let rhs = if insn.rx == 0 {
			8
		} else {
			insn.rx as u32
		};
		// With the two values retreived, do the addition
		let result = (lhs as u64) + (rhs as u64);

		// Recompute all the flags if not poking an address register
		if insn.mode != 1 {
			self.recompute_status_flags(lhs, rhs, result, operation_size, false, true);
		}

		// Store the result back
		self.write_value_sized(insn.mode, insn.ry, effective_address, operation_size, result as u32);

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_addx(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Unpack the operation size to a value in bytes
		let operation_size = insn.unpack_size();
		// Convert the instruction flags into an EA mode value (`-(An)` form if memory, `Dn` if register)
		let mode = if insn.flags.contains(OperationFlags::MemoryNotRegister) {
			4
		} else {
			0
		};
		// Figure out the effective addresses for the operands as much as possible so we know where to go poking
		let lhs_effective_address = self.compute_effective_address(mode, insn.ry, operation_size);
		let rhs_effective_address = self.compute_effective_address(mode, insn.rx, operation_size);
		// Grab the LHS as being the value held using the source register
		let lhs = self.read_value_sized::<u32>(mode, insn.ry, lhs_effective_address, operation_size);
		// Now do the same for the RHS using the value held using the destination register
		let rhs = self.read_value_sized::<u32>(mode, insn.rx, rhs_effective_address, operation_size);
		// Do the addition with the extend bit too
		let result = (lhs as u64)
			.wrapping_add(rhs as u64)
			.wrapping_add(self.status.includes(M68kStatusBits::Extend) as u64);

		let zero_set = self.status.contains(M68kStatusBits::Zero);
		// Recompute all the flags bits and store the result back
		self.recompute_status_flags(lhs, rhs, result, operation_size, false, false);
		self.write_value_sized(mode, insn.rx, rhs_effective_address, operation_size, result as u32);
		// If the result is zero, restore the zero bit as this instruction should not change that bit
		if self.status.includes(M68kStatusBits::Zero) && !zero_set {
			self.status &= M68kStatusBits::Zero;
		}

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_and(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Unpack the operation size to a value in bytes
		let operation_size = insn.unpack_size();
		// Figure out the effective address operand as much as possible so we know where to go poking
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Grab the data register value used as one of the operands (logical and is commutative, so don't
		// care which order we grab them here..)
		let lhs = self.read_data_register(insn.rx as usize);
		// Grab the other operand using the computed address
		let rhs = self.read_value_sized::<u32>(insn.mode, insn.ry, effective_address, operation_size);
		// With the two values retreived, do the logical and
		let result = lhs & rhs;

		// Compute which bit is the sign bit of the result and build a value mask from it
		let sign_bit = 1 << ((8 * operation_size) - 1);
		let mask = sign_bit | (sign_bit - 1);
		// Recompute all the flags, starting with the negative bit
		if (result & sign_bit) != 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}
		// Then the zero bit
		if (result & mask) == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// The overflow and carry bits are always cleared by this instruction
		self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Overflow);

		// Store the result back
		if insn.op_mode == 0 {
			self.write_data_register_sized(insn.rx, operation_size, result);
		} else {
			self.write_value_sized(insn.mode, insn.ry, effective_address, operation_size, result);
		}

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_andi(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Deal with the special register forms first
		if insn.ry == 8 || insn.ry == 9 {
			return self.dispatch_andi_special_ccr(insn);
		}
		// Unpack the operation size to a value in bytes
		let operation_size = insn.unpack_size();
		// Extract the immediate that follows this instruction
		let rhs = self.read_immediate_unsigned(operation_size);
		// Figure out the effective address operand as much as possible so we know where to go poking
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Grab the LHS using the computed address
		let lhs = self.read_value_sized::<u32>(insn.mode, insn.ry, effective_address, operation_size);
		// With the two values retreived, do the logical and
		let result = lhs & rhs;

		// Compute which bit is the sign bit of the result
		let sign_bit = 1 << ((8 * operation_size) - 1);
		// Recompute all the flags, starting with the negative bit
		if (result & sign_bit) != 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}
		// Then the zero bit
		if result == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// The overflow and carry bits are always cleared by this instruction
		self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Overflow);

		// Store the result back
		self.write_value_sized(insn.mode, insn.ry, effective_address, operation_size, result);

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_andi_special_ccr(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// If this instruction is for the SR specifically, it is privileged, so check that
		if insn.ry == 9 && !self.status.contains(M68kStatusBits::Supervisor) {
			return StepResult::Trap;
		}
		// Extract the immediate that follows this instruction and widen it to 16-bit
		let rhs = if insn.ry == 9 {
			self.read_immediate_unsigned(2) as u16
		} else {
			self.read_immediate_unsigned(1) as u16 | 0xff00
		};
		// Grab the SR
		let lhs = self.status.bits;
		// Apply the mask and write it back
		self.status.bits = lhs & rhs;

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_asl(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// ASL has 3 forms, check if this is the effective addressed form
		if insn.flags.contains(OperationFlags::MemoryNotRegister) {
			return self.dispatch_asl_memory(insn);
		}

		// Figure out the operation width
		let operation_size = insn.unpack_size();
		let operation_bits = operation_size * 8;
		// Compute which bit is the sign bit of the result
		let sign_bit = 1u32 << ((8 * operation_size) - 1);
		// Convert that into a mask to apply to the value
		let mask = sign_bit | (sign_bit - 1);

		// Figure out the shift amount to use
		let shift = if insn.flags.contains(OperationFlags::ImmediateNotRegister) {
			// Unpack the immediate as the shift amount (remapping 0 as 8)
			if insn.rx == 0 {
				8
			} else {
				insn.rx
			}
		} else {
			// Otherwise, extract the data register specified and bound the shift
			(self.data_register(insn.rx as usize) & 0x3f) as u8
		} as usize;

		// Extract the data to shift from the data register, and mask it
		let value = self.data_register(insn.ry as usize) & mask;
		// Extract the value to use as the new carry and extend bits
		let carry = if shift == 0 {
			0
		} else {
			(value >> (operation_bits - shift)) & 1
		} != 0;
		// Now actually do the shift on the value
		let result = (value << shift) & mask;
		// Figure out if the conditions for overflow (sign bit changing at *any* time during calculation) were met
		let overflow = {
			// Build a bit fill of the new sign bit to detect changes with
			let sign_fill = if (result & sign_bit) == 0 {
				0
			} else {
				u32::MAX
			};
			// Build a mask for the bits shifted through the sign bit
			let sign_mask = ((1 << shift) - 1) << (operation_bits - shift);
			// Extract the sign bits and compare them
			(value & sign_mask) != (sign_fill & sign_mask)
		};

		// Recompute all the status bits
		let extend = self.status.includes(M68kStatusBits::Extend);
		self.recompute_status_flags_arithmetic(result, carry, overflow, sign_bit);
		// if this was a shift of 0 bits, restore the extend bit if it was set
		if shift == 0 && extend {
			self.status |= M68kStatusBits::Extend;
		}

		// Finally, write the result back and get done
		self.write_data_register_sized(insn.ry, operation_size, result);
		StepResult::Valid
	}

	fn dispatch_asl_memory(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Figure out the operation width
		let operation_size = insn.unpack_size();
		// Compute which bit is the sign bit of the result
		let sign_bit = 1 << ((8 * operation_size) - 1);
		// Extract the address of the manipulation target
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Extract the data to shift from the EA target
		let value = self.read_value::<u16>(insn.mode, insn.ry, effective_address);
		// Extract the value to use as the new carry and extend bits
		let carry = ((value >> 15) & 1) != 0;
		// Extract the old sign bit value for flags recomputation
		let old_sign = value & sign_bit;
		// Now actually do the shift on the value
		let result = value << 1;
		// Recompute all the status bits
		self.recompute_status_flags_arithmetic(result as u32, carry, old_sign != sign_bit, sign_bit as u32);

		// Finally, write the result back to the EA target and get done
		self.write_value(insn.mode, insn.ry, effective_address, result);
		StepResult::Valid
	}

	fn dispatch_asr(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// ASR has 3 forms, check if this is the effective addressed form
		if insn.flags.contains(OperationFlags::MemoryNotRegister) {
			return self.dispatch_asr_memory(insn);
		}

		// Figure out the operation width
		let operation_size = insn.unpack_size();
		let operation_bits = operation_size * 8;
		// Compute which bit is the sign bit of the result
		let sign_bit = 1u32 << ((8 * operation_size) - 1);
		// Convert that into a mask to apply to the value
		let mask = sign_bit | (sign_bit - 1);

		// Figure out the shift amount to use
		let shift = if insn.flags.contains(OperationFlags::ImmediateNotRegister) {
			// Unpack the immediate as the shift amount (remapping 0 as 8)
			if insn.rx == 0 {
				8
			} else {
				insn.rx
			}
		} else {
			// Otherwise, extract the data register specified and bound the shift
			(self.data_register(insn.rx as usize) & 0x3f) as u8
		} as usize;

		// Extract the data to shift from the data register, and mask it
		let value = self.data_register(insn.ry as usize) & mask;
		// Extract the value to use as the new carry and extend bits
		let carry = if shift == 0 {
			0
		} else {
			(value >> (shift - 1)) & 1
		} != 0;
		// Build the new sign bits to use in the shifting
		let extension_bits = if (value & sign_bit) == 0 {
			0
		} else {
			u32::MAX
		};
		// Now actually do the shift on the value, sign extending it appropriately
		let result = ((value >> shift) | (extension_bits << (operation_bits - shift))) & mask;
		// Recompute all the status bits
		self.recompute_status_flags_shift(result, carry, sign_bit, shift == 0);

		// Finally, write the result back and get done
		self.write_data_register_sized(insn.ry, operation_size, result);
		StepResult::Valid
	}

	fn dispatch_asr_memory(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Figure out the operation width
		let operation_size = insn.unpack_size();
		// Compute which bit is the sign bit of the result
		let sign_bit = 1 << ((8 * operation_size) - 1);
		// Extract the address of the manipulation target
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Extract the data to shift from the EA target
		let value = self.read_value::<u16>(insn.mode, insn.ry, effective_address);
		// Extract the value to use as the new carry and extend bits
		let carry = (value & 1) != 0;
		// Now actually do the shift on the value
		let result = (value >> 1) | (value & sign_bit);
		// Recompute all the status bits
		self.recompute_status_flags_shift(result as u32, carry, sign_bit as u32, false);

		// Finally, write the result back to the EA target and get done
		self.write_value(insn.mode, insn.ry, effective_address, result);
		StepResult::Valid
	}

	fn dispatch_bcc(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Extract the displacement for this instruction
		let displacement = self.read_immediate_displacement(insn);
		// Determine if the branch condition is met
		let branch = self.check_condition(insn.op_mode);
		if branch {
			// If we should branch, update the program counter with the displacement
			self.program_counter = self.program_counter.wrapping_add_signed(displacement);
		} else {
			// Otherwise, update it with the size of the displacement to get past the trailing bytes
			self.program_counter += insn.trailing_bytes as u32;
		}
		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_bclr(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Determine if the target is a data register or not
		let is_data_reg = insn.mode == 0;
		let operation_size = if is_data_reg {
			4
		} else {
			1
		};
		// Grab the bit number to poke at - if the bit number is coming from a trailing immediate
		let bit_index = if insn.flags.contains(OperationFlags::ImmediateNotRegister) {
			// Read the 8-bit immediate
			self.read_immediate_unsigned(1) as u8
		} else {
			// Otherwise, if the bit number is coming from a register, extract that
			*self.data_register(insn.rx as usize) as u8
		} & ((((operation_size as u16) * 8) - 1) as u8); // Make sure the bit number is in range for the destination width
		// Now extract the address of the manipulation target
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Read back the value at the destination
		let value = self.read_value_sized::<u32>(insn.mode, insn.ry, effective_address, operation_size);

		// Test to see if the bit at the requested position is zero or not
		if (value & (1 << bit_index)) == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// Now clear that bit position and write it back, then return
		self.write_value_sized(insn.mode, insn.ry, effective_address, operation_size, value & !(1 << bit_index));
		StepResult::Valid
	}

	fn dispatch_bra(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Extract the displacement for this instruction
		let displacement = self.read_immediate_displacement(insn);
		// Now we have a displacement, update the program counter and get done
		self.program_counter = self.program_counter.wrapping_add_signed(displacement);
		StepResult::Valid
	}

	fn dispatch_bset(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Determine if the target is a data register or not
		let is_data_reg = insn.mode == 0;
		let operation_size = if is_data_reg {
			4
		} else {
			1
		};
		// Grab the bit number to poke at - if the bit number is coming from a trailing immediate
		let bit_index = if insn.flags.contains(OperationFlags::ImmediateNotRegister) {
			// Read the 8-bit immediate
			self.read_immediate_unsigned(1) as u8
		} else {
			// Otherwise, if the bit number is coming from a register, extract that
			*self.data_register(insn.rx as usize) as u8
		} & ((((operation_size as u16) * 8) - 1) as u8); // Make sure the bit number is in range for the destination width
		// Now extract the address of the manipulation target
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Read back the value at the destination
		let value = self.read_value_sized::<u32>(insn.mode, insn.ry, effective_address, operation_size);

		// Test to see if the bit at the requested position is zero or not
		if (value & (1 << bit_index)) == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// Now clear that bit position and write it back, then return
		self.write_value_sized(insn.mode, insn.ry, effective_address, operation_size, value | (1 << bit_index));
		StepResult::Valid
	}

	fn dispatch_bsr(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Extract the displacement for this instruction
		let displacement = self.read_immediate_displacement(insn);
		// Now we have the displacement, calculate the post-instruction program counter, and push it to stack
		let stack_pointer = *self.active_stack_pointer() - 4;
		self.peripherals
			.write_address(stack_pointer, self.program_counter + insn.trailing_bytes as u32);
		*self.active_stack_pointer_mut() = stack_pointer;
		// Now update the program counter to the new execution address and get done
		self.program_counter = self.program_counter.wrapping_add_signed(displacement);
		StepResult::Valid
	}

	fn dispatch_btst(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Determine if the target is a data register or not
		let is_data_reg = insn.mode == 0;
		let operation_size = if is_data_reg {
			4
		} else {
			1
		};
		// Grab the bit number to poke at - if the bit number is coming from a trailing immediate
		let bit_index = if insn.flags.contains(OperationFlags::ImmediateNotRegister) {
			// Read the 8-bit immediate
			self.read_immediate_unsigned(1) as u8
		} else {
			// Otherwise, if the bit number is coming from a register, extract that
			*self.data_register(insn.rx as usize) as u8
		} & ((((operation_size as u16) * 8) - 1) as u8); // Make sure the bit number is in range for the destination width
		// Read the data to test a bit in from the EA target
		let value = self.read_effective_address::<u32>(insn.mode, insn.ry, operation_size);

		// Test to see if the bit at the requested position is zero or not
		if (value & (1 << bit_index)) == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_cinv(&mut self, _insn: &DecodedOperation) -> StepResult
	{
		// This instruction is (for now) a no-op
		StepResult::Valid
	}

	fn dispatch_clr(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Figure out the operation width
		let operation_size = insn.unpack_size();
		// Clear (0) the target of the effective address
		self.write_effective_address(insn.mode, insn.ry, operation_size, 0u32);
		// Set the condition flags for zero
		self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Overflow | M68kStatusBits::Negative);
		self.status |= M68kStatusBits::Zero;

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_cmp(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Figure out the operation width
		let operation_size = insn.unpack_size();
		// Grab the data register to be used on the LHS of the subtraction
		let lhs = self.read_data_register_signed(insn.rx, operation_size) as u32;
		// Grab the data to be used on the RHS of the subtraction from the EA
		let rhs = self.read_effective_address::<i32>(insn.mode, insn.ry, operation_size as u8) as u32;
		// With the two values retreived, do the subtraction
		// We do the subtraction unsigned so we don't UB on overflow
		let result = (lhs as u64).wrapping_sub(rhs as u64);

		// Recompute all the flags
		self.recompute_status_flags(lhs, (!rhs).wrapping_add(1), result, operation_size, true, true);

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_cmpa(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Grab the address register to be used as the LHS
		let lhs = *self.addr_register(insn.rx as usize);
		// Grab the data to be used on the RHS of the subtraction from the EA
		let rhs = self.read_effective_address::<i32>(insn.mode, insn.ry, insn.operation_size) as u32;
		// With the two values retreived, do the subtraction
		// We do the subtraction unsigned so we don't UB on overflow
		let result = (lhs as u64).wrapping_sub(rhs as u64);

		// Recompute all the flags
		self.recompute_status_flags(lhs, (!rhs).wrapping_add(1), result, insn.operation_size as usize, true, true);

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_cmpi(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Figure out the operation width
		let operation_size = insn.unpack_size();
		// Grab the address register to be used as the LHS
		let rhs = self.read_immediate_signed(operation_size) as u32;
		// Grab the data to be used on the RHS of the subtraction from the EA
		let lhs = self.read_effective_address::<i32>(insn.mode, insn.ry, operation_size as u8) as u32;
		// With the two values retreived, do the subtraction
		// We do the subtraction unsigned so we don't UB on overflow
		let result = (lhs as u64).wrapping_sub(rhs as u64);

		// Recompute all the flags
		self.recompute_status_flags(lhs, (!rhs).wrapping_add(1), result, operation_size, true, true);

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_cpush(&mut self, _insn: &DecodedOperation) -> StepResult
	{
		// This instruction is (for now) a no-op
		StepResult::Valid
	}

	fn dispatch_dbcc(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Grab the current program counter value as this is used as the base value for the displacement calculation
		let branch_base = self.program_counter;
		// Extract the displacement specified by the instruction and
		// set the program counter for just after the instruction
		let displacement = self.read_immediate_displacement(insn);
		self.program_counter += insn.trailing_bytes as u32;
		// Now test the condition for the instruction
		let condition = self.check_condition(insn.op_mode);
		// If it is false, then we decrement the data register for the instruction
		if !condition {
			// Decrement the target register and write back the result to only the bottom 16 bits
			let value = *self.data_register(insn.ry as usize) as i16 - 1;
			self.write_data_register_sized(insn.ry, 2, value as u32);
			// If the result of that calculation is not -1, adjust the program counter by the displacement
			if value != -1 {
				self.program_counter = branch_base.wrapping_add_signed(displacement);
			}
		}

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_divs(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// This form of DIVS is required to be in s32/s16 mode, so grab the register to operate on as the LHS
		let lhs = *self.data_register(insn.rx as usize) as i32;
		// And then the RHS from the target of the EA as a s16
		let rhs = self.read_effective_address::<i32>(insn.mode, insn.ry, 2) as i16;
		// Check that we're not about to try dividing by zero (if we are, trap)
		if rhs == 0 {
			// Stack the DBZ exception vector and return
			self.stage_irq_call(0x00000014);
			return StepResult::Valid;
		}
		// If we're about to try dividing the smallest negative number by -1, special-case
		if lhs == i32::MIN && rhs == -1 {
			// Set up the flags for a zero result and no other special conditions
			self.status |= M68kStatusBits::Zero;
			self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Overflow | M68kStatusBits::Negative);
			// Turn the result of this operation into 0
			*self.data_register_mut(insn.rx as usize) = 0;
			return StepResult::Valid;
		}
		// Now do the division, getting both the quotient and remainder
		let quotient = lhs / rhs as i32;
		let remainder = lhs % rhs as i32;
		// Recompute the flags, starting by clearing carry
		self.status &= !M68kStatusBits::Carry;
		// Now do zero
		if quotient as i16 == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// Check for negative
		if (quotient as i16) < 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}
		// And finally, if any of the upper 16 bits of the quotient are anything other than the sign bit
		// (This works by converting the quotient to a 16-bit integer and then making it sign extend to
		// compare it against the 32-bit one - if any of the upper bits are different, the comparison fails)
		if (quotient as i16) as i32 != quotient {
			self.status |= M68kStatusBits::Overflow;
		} else {
			self.status &= !M68kStatusBits::Overflow;
			// Now, as overflow hasn't occured, write the result back to the target register,
			// packing the remainder in the upper 16 bits and the quotient in the lower
			*self.data_register_mut(insn.rx as usize) =
				((quotient as u16) as u32) | (((remainder as u16) as u32) << 16);
		}

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_divu(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// This form of DIVU is required to be in u32/u16 mode, so grab the register to operate on as the LHS
		let lhs = *self.data_register(insn.rx as usize);
		// And then the RHS from the target of the EA
		let rhs = self.read_effective_address::<u32>(insn.mode, insn.ry, 2) as u16;
		// Check that we're not about to try dividing by zero (if we are, trap)
		if rhs == 0 {
			// Stack the DBZ exception vector and return
			self.stage_irq_call(0x00000014);
			return StepResult::Valid;
		}
		// Now do the division, getting both the quotient and remainder
		let quotient = lhs / rhs as u32;
		let remainder = lhs % rhs as u32;
		// Recompute the flags, starting by clearing carry
		self.status &= !M68kStatusBits::Carry;
		// Now do zero
		if quotient == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// As this is a 32-bit LHS, 16-bit RHS division, negative is if bit 15 is set in the quotient
		if (quotient & 0x8000) != 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}
		// And finally, if any of the upper 16 bits of the quotient is set, we overflowed
		if (quotient & 0xffff0000) != 0 {
			self.status |= M68kStatusBits::Overflow;
		} else {
			self.status &= !M68kStatusBits::Overflow;
			// Now, as overflow hasn't occured, write the result back to the target register,
			// packing the remainder in the upper 16 bits and the quotient in the lower
			*self.data_register_mut(insn.rx as usize) =
				((quotient as u16) as u32) | (((remainder as u16) as u32) << 16);
		}

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_eor(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Unpack the operation size to a value in bytes
		let operation_size = insn.unpack_size();
		// Figure out the effective address operand as much as possible so we know where to go poking
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Grab the LHS using the computed address (XOR is commutative, so it doesn't matter this is "backwards")
		let lhs = self.read_value_sized::<u32>(insn.mode, insn.ry, effective_address, operation_size);
		// Grab the data to use for the RHS
		let rhs = self.read_data_register(insn.rx as usize);
		// Apply the exclusive or operation
		let result = lhs ^ rhs;

		// Compute which bit is the sign bit of the result and build a value mask from it
		let sign_bit = 1 << ((8 * operation_size) - 1);
		let mask = sign_bit | (sign_bit - 1);
		// Recompute all the flags, starting with the negative bit
		if (result & sign_bit) != 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}
		// Then the zero bit
		if (result & mask) == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// The overflow and carry bits are always cleared by this instruction
		self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Overflow);

		// Store the result back
		self.write_value_sized(insn.mode, insn.ry, effective_address, operation_size, result);

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_eori(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Deal with the special register forms first
		if insn.ry == 8 || insn.ry == 9 {
			return self.dispatch_eori_special_ccr(insn);
		}
		// Unpack the operation size to a value in bytes
		let operation_size = insn.unpack_size();
		// Extract the immediate that follows this instruction
		let rhs = self.read_immediate_unsigned(operation_size);
		// Figure out the effective address operand as much as possible so we know where to go poking
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Grab the LHS using the computed address
		let lhs = self.read_value_sized::<u32>(insn.mode, insn.ry, effective_address, operation_size);
		// Apply the exclusive or operation
		let result = lhs ^ rhs;

		// Compute which bit is the sign bit of the result
		let sign_bit = 1 << ((8 * operation_size) - 1);
		// Recompute all the flags, starting with the negative bit
		if (result & sign_bit) != 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}
		// Then the zero bit
		if result == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// The overflow and carry bits are always cleared by this instruction
		self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Overflow);

		// Store the result back
		self.write_value_sized(insn.mode, insn.ry, effective_address, operation_size, result);

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_eori_special_ccr(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// If this instruction is for the SR specifically, it is privileged, so check that
		if insn.ry == 9 && !self.status.contains(M68kStatusBits::Supervisor) {
			return StepResult::Trap;
		}
		// Extract the immediate that follows this instruction and widen it to 16-bit
		let rhs = if insn.ry == 9 {
			self.read_immediate_unsigned(2) as u16
		} else {
			self.read_immediate_unsigned(1) as u16
		};
		// Grab the SR
		let lhs = self.status.bits;
		// Apply the exclusive or and write it back
		self.status.bits = lhs ^ rhs;

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_ext(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Grab the s8 or s16 to extend and extend it
		let value = self.read_data_register_signed(insn.rx, insn.operation_size as usize);
		// Recompute status flags, starting by clearing carry and overflow
		self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Overflow);
		// Check if the result is zero
		if value == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// Check if the result is negative
		if value < 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}
		// Write the result back at double the starting width and mark as success and valid
		// (EXT does s8 -> s16, and s16 -> s32, EXTB does s8 -> s32)
		self.write_data_register_sized(insn.rx, insn.operation_size as usize * 2, value as u32);
		StepResult::Valid
	}

	fn dispatch_extb(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Grab the byte from the register to extend (as signed) and extend it
		let value = self.read_data_register_signed(insn.rx, 1);
		// Recompute status flags, starting by clearing carry and overflow
		self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Overflow);
		// Check if the result is zero
		if value == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// Check if the result is negative
		if value < 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}
		// Write the result back and say that this instruction succeeded and was valid
		*self.data_register_mut(insn.rx as usize) = value as u32;
		StepResult::Valid
	}

	fn dispatch_illegal(&mut self) -> StepResult
	{
		// Compute where the TRAP handler is (vector 4)
		let vector_address = 4 << 2;
		// Grab the old status register value
		let status = self.status.bits;
		// Force supervisor mode
		self.status |= M68kStatusBits::Supervisor;
		// Grab the active stack and start stacking up an exception frame
		let mut stack_pointer = *self.active_stack_pointer() - 2;
		// Stack the start of a frame for the selected vector number
		self.peripherals.write_address(stack_pointer, vector_address as u16);
		// Push the current program counter to the stack and set it to value at the requested vector address
		stack_pointer -= 4;
		self.peripherals.write_address(stack_pointer, self.program_counter);
		self.program_counter = self.peripherals.read_address(vector_address);
		// Stack up the previous status register to be restored on RTE
		stack_pointer -= 2;
		self.peripherals.write_address(stack_pointer, status);
		// Write the adjusted stack pointer back
		*self.active_stack_pointer_mut() = stack_pointer;
		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_jmp(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Extract the address to jump to from the effective address for the instruction
		// and then load that into the program counter, competing the jump
		self.program_counter = self.compute_effective_address(insn.mode, insn.ry, 4);
		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_jsr(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Extract the address to jump to from the effective address for the instruction
		let destination = self.compute_effective_address(insn.mode, insn.ry, 4);
		// Now we have the target, push the post-instruction program counter to stack
		let stack_pointer = *self.active_stack_pointer() - 4;
		self.peripherals.write_address(stack_pointer, self.program_counter);
		*self.active_stack_pointer_mut() = stack_pointer;
		// Now update the program counter to the new execution address and get done
		self.program_counter = destination;
		StepResult::Valid
	}

	fn dispatch_lea(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Determine the effective address that would be accessed by this instruction
		// and then write it to the indicated address register from the instruction
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, 0);
		self.write_addr_register(insn.rx as usize, effective_address);
		StepResult::Valid
	}

	fn dispatch_link(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Extract the displacement for this instruction and
		// set the program counter for just after the instruction
		let displacement = self.read_immediate_displacement(insn);
		self.program_counter += insn.trailing_bytes as u32;
		// Grab and adjust the stack pointer to stuff into the address register
		let stack_pointer = self.active_stack_pointer() - 4;
		// Write the address register to the new stack location
		self.peripherals
			.write_address(stack_pointer, *self.addr_register(insn.rx as usize));
		// Now stuff the stack pointer value into the register
		*self.addr_register_mut(insn.rx as usize) = stack_pointer;
		// And finally write the stack pointer back having applied the displacement
		*self.active_stack_pointer_mut() = stack_pointer.wrapping_add_signed(displacement);
		StepResult::Valid
	}

	fn dispatch_lsl(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// LSL has 3 forms, check if this is the effective addressed form
		if insn.flags.contains(OperationFlags::MemoryNotRegister) {
			return self.dispatch_lsl_memory(insn);
		}

		// Figure out the operation width
		let operation_size = insn.unpack_size();
		let operation_bits = operation_size * 8;
		// Compute which bit is the sign bit of the result
		let sign_bit = 1u32 << ((8 * operation_size) - 1);
		// Convert that into a mask to apply to the value
		let mask = sign_bit | (sign_bit - 1);

		// Figure out the shift amount to use
		let shift = if insn.flags.contains(OperationFlags::ImmediateNotRegister) {
			// Unpack the immediate as the shift amount (remapping 0 as 8)
			if insn.rx == 0 {
				8
			} else {
				insn.rx
			}
		} else {
			// Otherwise, extract the data register specified and bound the shift
			(self.data_register(insn.rx as usize) & 0x3f) as u8
		} as usize;

		// Extract the data to shift from the data register, and mask it
		let value = self.data_register(insn.ry as usize) & mask;
		// Extract the value to use as the new carry and extend bits
		let carry = if shift == 0 {
			0
		} else {
			(value >> (operation_bits - shift)) & 1
		} != 0;
		// Now actually do the shift on the value
		let result = (value << shift) & mask;
		// Recompute all the status bits
		self.recompute_status_flags_shift(result, carry, sign_bit, shift == 0);

		// Finally, write the result back and get done
		self.write_data_register_sized(insn.ry, operation_size, result);
		StepResult::Valid
	}

	fn dispatch_lsl_memory(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Figure out the operation width
		let operation_size = insn.unpack_size();
		// Compute which bit is the sign bit of the result
		let sign_bit = 1 << ((8 * operation_size) - 1);
		// Extract the address of the manipulation target
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Extract the data to shift from the EA target
		let value = self.read_value::<u16>(insn.mode, insn.ry, effective_address);
		// Extract the value to use as the new carry and extend bits
		let carry = ((value >> 15) & 1) != 0;
		// Now actually do the shift on the value
		let result = value << 1;
		// Recompute all the status bits
		self.recompute_status_flags_shift(result as u32, carry, sign_bit, false);

		// Finally, write the result back to the EA target and get done
		self.write_value(insn.mode, insn.ry, effective_address, result);
		StepResult::Valid
	}

	fn dispatch_lsr(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// LSL has 3 forms, check if this is the effective addressed form
		if insn.flags.contains(OperationFlags::MemoryNotRegister) {
			return self.dispatch_lsr_memory(insn);
		}

		// Figure out the operation width
		let operation_size = insn.unpack_size();
		// Compute which bit is the sign bit of the result
		let sign_bit = 1u32 << ((8 * operation_size) - 1);
		// Convert that into a mask to apply to the value
		let mask = sign_bit | (sign_bit - 1);

		// Figure out the shift amount to use
		let shift = if insn.flags.contains(OperationFlags::ImmediateNotRegister) {
			// Unpack the immediate as the shift amount (remapping 0 as 8)
			if insn.rx == 0 {
				8
			} else {
				insn.rx
			}
		} else {
			// Otherwise, extract the data register specified and bound the shift
			(self.data_register(insn.rx as usize) & 0x3f) as u8
		} as usize;

		// Extract the data to shift from the data register, and mask it
		let value = self.data_register(insn.ry as usize) & mask;
		// Extract the value to use as the new carry and extend bits
		let carry = if shift == 0 {
			0
		} else {
			(value >> (shift - 1)) & 1
		} != 0;
		// Now actually do the shift on the value
		let result = (value >> shift) & mask;
		// Recompute all the status bits
		self.recompute_status_flags_shift(result, carry, sign_bit, shift == 0);

		// Finally, write the result back and get done
		self.write_data_register_sized(insn.ry, operation_size, result);
		StepResult::Valid
	}

	fn dispatch_lsr_memory(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Figure out the operation width
		let operation_size = insn.unpack_size();
		// Compute which bit is the sign bit of the result
		let sign_bit = 1 << ((8 * operation_size) - 1);
		// Extract the address of the manipulation target
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Extract the data to shift from the EA target
		let value = self.read_value::<u16>(insn.mode, insn.ry, effective_address);
		// Extract the value to use as the new carry and extend bits
		let carry = (value & 1) != 0;
		// Now actually do the shift on the value
		let result = value >> 1;
		// Recompute all the status bits
		self.recompute_status_flags_shift(result as u32, carry, sign_bit, false);

		// Finally, write the result back to the EA target and get done
		self.write_value(insn.mode, insn.ry, effective_address, result);
		StepResult::Valid
	}

	fn dispatch_move(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Detect and handle the special MOVE instructions (USP, CCR, and SR)
		match u8::max(insn.rx, insn.ry) {
			8 => return self.dispatch_move_special_ccr(insn),
			9 => return self.dispatch_move_special_sr(insn),
			10 => return self.dispatch_move_special_usp(insn),
			_ => {},
		};

		// Extract out the mode parts of the effective addresses
		let src_ea_mode = insn.mode & 0x07;
		let dst_ea_mode = (insn.mode & 0x38) >> 3;
		// Read the data to be moved, unsigned so as not to cause problems on write back
		let value = self.read_effective_address::<u32>(src_ea_mode, insn.ry, insn.operation_size);
		// Compute which bit is the sign bit of the result
		let sign_bit = 1 << ((8 * insn.operation_size) - 1);
		// Clear flags that are always cleared
		self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Overflow);
		// Check if the value is zero
		if value == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// Check if the value is negative
		if (value & sign_bit) != 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}

		// Now put the value into the destination location
		self.write_effective_address(dst_ea_mode, insn.rx, insn.operation_size as usize, value);

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_move_special_ccr(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Determine if this is a from (true) or to (false) move
		let direction = insn.rx == 8;
		// Using that, dispatch the move
		if direction {
			// Grab the CCR portion of the SR
			let ccr = self.status.bits as u8;
			// Write it to the target location, 0-extended
			self.write_effective_address(insn.mode, insn.ry, 2, ccr as u32);
		} else {
			// Grab the value from the target location and truncate to just the CCR byte
			let ccr = self.read_effective_address::<u32>(insn.mode, insn.rx, 2) as u8;
			// Get back the status register value and patch
			self.status.bits = (self.status.bits & 0xff00) | (ccr as u16);
		}

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_move_special_sr(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Determine if this is a from (true) or to (false) move
		let direction = insn.rx == 9;
		// Using that, dispatch the move
		if direction {
			// Copy the SR to the target location
			self.write_effective_address(insn.mode, insn.ry, 2, self.status.bits as u32);
		} else {
			// Check that we're in supervisor state, and if not, abort
			if !self.status.contains(M68kStatusBits::Supervisor) {
				return StepResult::Trap;
			}
			// Grab the new SR value and stuff it into the register
			self.status.bits = self.read_effective_address::<u32>(insn.mode, insn.rx, 2) as u16;
		}

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_move_special_usp(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Check that we're in supervisor state, and if not, abort
		if !self.status.contains(M68kStatusBits::Supervisor) {
			return StepResult::Trap;
		}

		// Determine if this is a from (true) or to (false) move
		let direction = insn.rx == 10;
		// Using that, dispatch the move
		if direction {
			// Copy the USP to the target address register
			*self.addr_register_mut(insn.ry as usize) = self.user_stack_pointer;
		} else {
			// Grab the new stack pointer value and stuff it into the register
			self.user_stack_pointer = *self.addr_register(insn.rx as usize);
		}

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_movea(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Read the data to be moved, allowing it to sign extend to fill the whole target address register
		let value = self.read_effective_address::<i32>(insn.mode, insn.ry, insn.operation_size);
		// Store the value into the target address register and report as success of a valid instruction
		*self.addr_register_mut(insn.rx as usize) = value as u32;
		StepResult::Valid
	}

	fn dispatch_movem(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Extract the list of registers to move
		let register_list = self.peripherals.read_address::<u16>(self.program_counter);
		self.program_counter += 2;
		// Determine whether we're in postincrement mode or not
		let is_postincrement = insn.mode == 3;
		// Determine whether we're in predecrement mode or not
		let is_predecrement = insn.mode == 4;
		// Determine whether we're in a complex EA mode (something that has instruction-trailing addressing bytes)
		let complex_mode = !(is_postincrement || is_predecrement);
		// Figure out the base address for where to move the registers to if in a complex EA mode
		let mut address = if complex_mode {
			self.compute_effective_address(insn.mode, insn.ry, insn.operation_size as usize)
		} else {
			0
		};
		// Loop through all 16 possible register slots
		for idx in 0..16 {
			// Check if this register should be moved or not
			if (register_list & (1 << idx)) == 0 {
				continue;
			}
			// For the simple EA modes, figure out to what address we should move this register
			if !complex_mode {
				address = self.compute_effective_address(insn.mode, insn.ry, insn.operation_size as usize);
			}
			// Determine transfer direction (1 = mem -> reg, 0 = reg -> mem)
			if insn.op_mode != 0 {
				// Grab the value to update the register to from memory
				let value = if insn.operation_size == 2 {
					self.peripherals.read_address::<i16>(address) as i32
				} else {
					self.peripherals.read_address::<i32>(address)
				};
				// And update the selected register with that value
				// If it's predecrement, the whole lot is backwards - a7-a0, then d7-d0
				*if is_predecrement {
					if idx < 8 {
						self.addr_register_mut(7 - idx)
					} else {
						self.data_register_mut(7 - (idx - 8))
					}
				}
				// Otherwise, if it's any other mode, it's d0-d7, then a0-a7
				else {
					if idx < 8 {
						self.data_register_mut(idx)
					} else {
						self.addr_register_mut(idx - 8)
					}
				} = value as u32;
			} else {
				// Determine which register to move
				let reg =
					// If it's predecrement, the whole lot is backwards - a7-a0, then d7-d0
					if is_predecrement {
						if idx < 8 {
							*self.addr_register(7 - idx)
						} else {
							*self.data_register(7 - (idx - 8))
						}
					}
					// Otherwise, if it's any other mode, it's d0-d7, then a0-a7
					else {
						if idx < 8 {
							*self.data_register(idx)
						} else {
							*self.addr_register(idx - 8)
						}
					};
				// Put the register's value to memory
				if insn.operation_size == 2 {
					self.peripherals.write_address(address, reg as u16);
				} else {
					self.peripherals.write_address(address, reg);
				}
			}

			// If we're in a complex mode, treat it as postincrement
			if complex_mode {
				address += insn.operation_size as u32;
			}
		}

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_movep(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Extract the displacement for this instruction
		let displacement = self.read_immediate_displacement(insn);
		// Adjust the program counter past the instruction
		self.program_counter += insn.trailing_bytes as u32;
		// Grab the address to be used with memory (and apply the displacement)
		let unaligned_address = self.addr_register(insn.ry as usize).wrapping_add_signed(displacement);
		let address = unaligned_address & 0xfffffffe;
		// Figure out if the address is even or odd so we put the bytes in the right locations in memory
		let u16_shift = if (unaligned_address & 1) == 0 {
			8
		} else {
			0
		};
		// Figure out the starting offset for (un)packing the register
		let start_offset = insn.operation_size - 1;
		// Are we moving reg -> mem or mem -> reg?
		if insn.op_mode != 0 {
			// reg -> mem, okay - grab the data from the register to move into memory
			let data = *self.data_register(insn.rx as usize);
			// Start looping through the bytes to move
			for byte in 0..insn.operation_size {
				// Compute the shift for this byte
				let shift = (start_offset - byte) * 8;
				// Extract the byte and get it in the right location for the destination
				let value = (((data >> shift) as u8) as u16) << u16_shift;
				// Store the extracted data to the target memory address
				self.peripherals.write_address(address + (byte * 2) as u32, value);
			}
		} else {
			// mem -> reg, start looping through the bytes to move
			let mut data = 0;
			for byte in 0..insn.operation_size {
				// Read the value at the target memory address
				let value = (self.peripherals.read_address::<u16>(address + (byte * 2) as u32) >> u16_shift) as u8;
				// Compute the shift for this byte
				let shift = (start_offset - byte) * 8;
				// Shift the value into the right place in the register data
				data |= (value as u32) << shift;
			}
			// Now store the resulting value in the register
			*self.data_register_mut(insn.rx as usize) = data;
		}
		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_moveq(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Make the value signed so when we copy it to the target register, it sign-extends
		// and so that flags generation works propeprly
		let value = insn.ry as i8 as i32;
		// Clear flags that are always cleared
		self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Overflow);
		// Check if the value is zero
		if value == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// Check if the value is negative
		if value < 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}

		// Move the value to the target data register and return
		*self.data_register_mut(insn.rx as usize) = value as u32;
		StepResult::Valid
	}

	fn dispatch_muls(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// This form of MULS is required to be in s16 mode, so grab the target of the EA as the LHS
		let lhs = self.read_effective_address::<i32>(insn.mode, insn.ry, 2) as i16;
		// And then the RHS from the destination register, truncated to a s16
		let rhs = *self.data_register(insn.rx as usize) as i16;
		// Multiply the two together to make a s32 result
		let result = lhs as i32 * rhs as i32;
		// This form can never overflow, so clear that and the carry bits in the flags
		self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Overflow);
		// Check if the result is zero
		if result == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// Check if the result is negative
		if result < 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}

		// Store the result in the target data register and return
		*self.data_register_mut(insn.rx as usize) = result as u32;
		StepResult::Valid
	}

	fn dispatch_mulu(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// This form of MULU is required to be in u16 mode, so grab the target of the EA as the LHS
		let lhs = self.read_effective_address::<u32>(insn.mode, insn.ry, 2) as u16;
		// And then the RHS from the destination register, truncated to a u16
		let rhs = *self.data_register(insn.rx as usize) as u16;
		// Multiply the two together to make a u32 result
		let result = lhs as u32 * rhs as u32;
		// This form can never overflow, so clear that and the carry bits in the flags
		self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Overflow);
		// Check if the result is zero
		if result == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// Check if the result is negative
		if (result & 0x80000000) != 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}

		// Store the result in the target data register and return
		*self.data_register_mut(insn.rx as usize) = result;
		StepResult::Valid
	}

	fn dispatch_neg(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Unpack the operation size to a value in bytes
		let operation_size = insn.unpack_size();
		// Figure out the effective address operand as much as possible so we know where to go poking
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Grab the value to negate and do so
		let rhs = self.read_value_sized::<i32>(insn.mode, insn.ry, effective_address, operation_size);
		let result = -rhs;

		// Compute which bit is the sign bit of the result and build a value mask from it
		let sign_bit = 1 << ((8 * operation_size) - 1);
		let mask = sign_bit | (sign_bit - 1);
		// Convert the result to unsigned for flags recomputation, and mask it
		let value = (result as u32) & mask;
		// Recompute all the flags bits, starting with the zero bit
		if value == 0 {
			self.status |= M68kStatusBits::Zero;
			// Spec says carry and extend are cleared in this case
			self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Extend);
		} else {
			self.status &= !M68kStatusBits::Zero;
			// Spec says carry and extend are set in this case
			self.status |= M68kStatusBits::Carry | M68kStatusBits::Extend;
		}
		// Check if the result is negative
		if (value & sign_bit) != 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}
		// Now check for overflow - negation is a special-case, where the only overflow
		// that can occur is where one tries to negate the smallest negative integer of
		// a given width from itself, so check for that using masking!
		if value == sign_bit {
			self.status |= M68kStatusBits::Overflow;
		} else {
			self.status &= !M68kStatusBits::Overflow;
		}

		// Store the result back and return success for a valid instruction
		self.write_value_sized(insn.mode, insn.ry, effective_address, operation_size, value);
		StepResult::Valid
	}

	fn dispatch_or(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Unpack the operation size to a value in bytes
		let operation_size = insn.unpack_size();
		// Figure out the effective address operand as much as possible so we know where to go poking
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Grab the data register value used as one of the operands (logical or is commutative, so don't
		// care which order we grab them here..)
		let lhs = self.read_data_register(insn.rx as usize);
		// Grab the other operand using the computed address
		let rhs = self.read_value_sized::<u32>(insn.mode, insn.ry, effective_address, operation_size);
		// With the two values retreived, do the logical or
		let result = lhs | rhs;

		// Compute which bit is the sign bit of the result and build a value mask from it
		let sign_bit = 1 << ((8 * operation_size) - 1);
		let mask = sign_bit | (sign_bit - 1);
		// Recompute all the flags, starting with the negative bit
		if (result & sign_bit) != 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}
		// Then the zero bit
		if (result & mask) == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// The overflow and carry bits are always cleared by this instruction
		self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Overflow);

		// Store the result back
		if insn.op_mode == 0 {
			self.write_data_register_sized(insn.rx, operation_size, result);
		} else {
			self.write_value_sized(insn.mode, insn.ry, effective_address, operation_size, result);
		}

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_ori(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Deal with the special register forms first
		if insn.ry == 8 || insn.ry == 9 {
			return self.dispatch_ori_special_ccr(insn);
		}
		// Unpack the operation size to a value in bytes
		let operation_size = insn.unpack_size();
		// Extract the immediate that follows this instruction
		let rhs = self.read_immediate_unsigned(operation_size);
		// Figure out the effective address operand as much as possible so we know where to go poking
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Grab the LHS using the computed address
		let lhs = self.read_value_sized::<u32>(insn.mode, insn.ry, effective_address, operation_size);
		// With the two values retreived, do the logical or
		let result = lhs | rhs;

		// Compute which bit is the sign bit of the result
		let sign_bit = 1 << ((8 * operation_size) - 1);
		// Recompute all the flags, starting with the negative bit
		if (result & sign_bit) != 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}
		// Then the zero bit
		if result == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// The overflow and carry bits are always cleared by this instruction
		self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Overflow);

		// Store the result back
		self.write_value_sized(insn.mode, insn.ry, effective_address, operation_size, result);

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_ori_special_ccr(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// If this instruction is for the SR specifically, it is privileged, so check that
		if insn.ry == 9 && !self.status.contains(M68kStatusBits::Supervisor) {
			return StepResult::Trap;
		}
		// Extract the immediate that follows this instruction and widen it to 16-bit
		let rhs = if insn.ry == 9 {
			self.read_immediate_unsigned(2) as u16
		} else {
			self.read_immediate_unsigned(1) as u16
		};
		// Grab the SR
		let lhs = self.status.bits;
		// Apply the set and write it back
		self.status.bits = lhs | rhs;

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_rte(&mut self) -> StepResult
	{
		// Grab the current stack pointer
		let mut stack_pointer = *self.active_stack_pointer();
		// Unstack the status register and adjust the stack pointer
		let status = self.peripherals.read_address(stack_pointer);
		stack_pointer += 2;
		// Unstack the program counter and adjust the stack pointer
		self.program_counter = self.peripherals.read_address(stack_pointer);
		stack_pointer += 4;
		// Unstack the frame format and offset
		let format = self.peripherals.read_address::<u16>(stack_pointer);
		stack_pointer += 2;
		// Only adjust the status register after writing the adjusted stack pointer back
		*self.active_stack_pointer_mut() = stack_pointer;
		self.status.bits = status;
		let frame_type = format >> 12;
		// For now, explode if this is not a format 0 or 1 frame
		if frame_type != 0 && frame_type != 1 {
			StepResult::Invalid
		} else {
			StepResult::Valid
		}
	}

	fn dispatch_rts(&mut self) -> StepResult
	{
		// Extract the new program counter value from the current stack pointer
		let stack_pointer = *self.active_stack_pointer();
		self.program_counter = self.peripherals.read_address(stack_pointer);
		// Now adjust the stack pointer by the size of an address
		*self.active_stack_pointer_mut() = stack_pointer + 4;
		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_scc(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Figure out what state the condition for this instruction is in
		let state = self.check_condition(insn.op_mode);
		// Turn that into either all-highs (true) or lows (false) and write it to the EA specified
		self.write_effective_address(
			insn.mode,
			insn.ry,
			1,
			if state {
				u8::MAX
			} else {
				0
			} as u32,
		);
		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_stop(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// If we're in supervisor mode, do one thing, otherwise do another
		if self.status.includes(M68kStatusBits::Supervisor) {
			// Extract the immediate that follows this instruction and then shove that into the status register
			let status = self.read_immediate_unsigned(insn.trailing_bytes as usize) as u16;
			self.status.bits = status;

			// Say that this instruction succeeded and was valid but requires us to stop
			StepResult::Stop
		} else {
			// Turn this into a TRAP instruction
			StepResult::Trap
		}
	}

	fn dispatch_sub(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Unpack the operation size to a value in bytes
		let operation_size = insn.unpack_size();
		// Figure out the effective address operand as much as possible so we know where to go poking
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Figure out which direction the operation is going in
		let ea_as_source = insn.op_mode == 0;
		// Grab the LHS operand - if the EA operand is the destination, it is also the LHS operand
		let lhs = if !ea_as_source {
			self.read_value_sized::<i32>(insn.mode, insn.ry, effective_address, operation_size)
		}
		// Otherwise the LHS is the data register
		else {
			self.read_data_register_signed(insn.rx, operation_size)
		} as u32;
		// Grab the RHS operand - if the EA operand is the source, it is then the RHS operand
		let rhs = if ea_as_source {
			self.read_value_sized::<i32>(insn.mode, insn.ry, effective_address, operation_size)
		}
		// Otherwise the RHS is the data register
		else {
			self.read_data_register_signed(insn.rx, operation_size)
		} as u32;
		// With the two values retreived, do the subtraction
		let result = (lhs as u64).wrapping_sub(rhs as u64);

		// Recompute all the flags
		self.recompute_status_flags(lhs, (!rhs).wrapping_add(1), result, operation_size, false, true);

		// Store the result back
		if ea_as_source {
			self.write_data_register_sized(insn.rx, operation_size, result as u32);
		} else {
			self.write_value_sized(insn.mode, insn.ry, effective_address, operation_size, result as u32);
		}

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_suba(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Extract the value to be subtracted from the target address register
		let value = self.read_effective_address::<i32>(insn.mode, insn.ry, insn.operation_size);
		// Now update the target address register
		*self.addr_register_mut(insn.rx as usize) = self.addr_register(insn.rx as usize).wrapping_sub_signed(value);
		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_subi(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Unpack the operation size to a value in bytes
		let operation_size = insn.unpack_size();
		// Extract the immediate that follows this instruction
		let rhs = self.read_immediate_signed(operation_size) as u32;
		// Figure out the effective address operand as much as possible so we know where to go poking
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Grab the LHS using the computed address
		let lhs = self.read_value_sized::<i32>(insn.mode, insn.ry, effective_address, operation_size) as u32;
		// With the two values retreived, do the subtraction
		let result = (lhs as u64).wrapping_sub(rhs as u64);

		// Recompute all the flags
		self.recompute_status_flags(lhs, (!rhs).wrapping_add(1), result, operation_size, false, true);

		// Store the result back and say that this instruction succeeded and was valid
		self.write_value_sized(insn.mode, insn.ry, effective_address, operation_size, result as u32);
		StepResult::Valid
	}

	fn dispatch_subq(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Unpack the operation size to a value in bytes
		let operation_size = insn.unpack_size();
		// Figure out the effective address operand as much as possible so we know where to go poking
		let effective_address = self.compute_effective_address(insn.mode, insn.ry, operation_size);
		// Grab the LHS using the computed address
		let lhs = self.read_value_sized::<i32>(insn.mode, insn.ry, effective_address, operation_size) as u32;
		// Unpack the value to add as the RHS (remapping 0 as 8)
		let rhs = if insn.rx == 0 {
			8
		} else {
			insn.rx
		} as u32;
		// With the two values retreived, do the subtraction
		let result = (lhs as u64).wrapping_sub(rhs as u64);

		// Recompute all the flags if not poking an address register
		if insn.mode != 1 {
			self.recompute_status_flags(lhs, (!rhs).wrapping_add(1), result, operation_size, false, true);
		}

		// Store the result back
		self.write_value_sized(insn.mode, insn.ry, effective_address, operation_size, result as u32);

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_swap(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Extract the data register to swap the contents of and do the swapping
		let value = self.data_register(insn.rx as usize).rotate_left(16);
		// Now recompute the flag bits, starting with negative
		if (value & (1 << 31)) != 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}
		// Now check if the result is zero
		if value == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// Overflow and carry are both always cleared
		self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Overflow);
		// Write the result back and say that this instruction succeeded and was valid
		*self.data_register_mut(insn.rx as usize) = value;
		StepResult::Valid
	}

	fn dispatch_trap(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Compute where the TRAP handler is
		let vector_address = 0x0080 | ((insn.rx as u16) << 2);
		// Grab the old status register value
		let status = self.status.bits;
		// Force supervisor mode
		self.status |= M68kStatusBits::Supervisor;
		// Grab the active stack and start stacking up an exception frame
		let mut stack_pointer = *self.active_stack_pointer() - 2;
		// Stack the start of a frame for the selected vector number
		self.peripherals.write_address(stack_pointer, vector_address);
		// Push the current program counter to the stack and set it to value at the requested vector address
		stack_pointer -= 4;
		self.peripherals.write_address(stack_pointer, self.program_counter);
		self.program_counter = self.peripherals.read_address(vector_address as u32);
		// Stack up the previous status register to be restored on RTE
		stack_pointer -= 2;
		self.peripherals.write_address(stack_pointer, status);
		// Store back the modified stack pointer
		*self.active_stack_pointer_mut() = stack_pointer;
		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_tst(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Unpack the operation size to a value in bytes
		let operation_size = insn.unpack_size();
		// Get the value to test (sign-extended to make negative testing easier)
		let value = self.read_effective_address::<i32>(insn.mode, insn.ry, operation_size as u8);
		// Clear flags that are always cleared
		self.status &= !(M68kStatusBits::Carry | M68kStatusBits::Overflow);
		// Check if the value is zero
		if value == 0 {
			self.status |= M68kStatusBits::Zero;
		} else {
			self.status &= !M68kStatusBits::Zero;
		}
		// Check if the value is negative
		if value < 0 {
			self.status |= M68kStatusBits::Negative;
		} else {
			self.status &= !M68kStatusBits::Negative;
		}

		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}

	fn dispatch_unlk(&mut self, insn: &DecodedOperation) -> StepResult
	{
		// Extract the restored stack pointer from the instruction address register
		let stack_pointer = *self.addr_register(insn.rx as usize);
		// Restore the address register from that stack location
		*self.addr_register_mut(insn.rx as usize) = self.peripherals.read_address(stack_pointer);
		// De-adjust the stack pointer and restore it
		*self.active_stack_pointer_mut() = stack_pointer + 4;
		// Say that this instruction succeeded and was valid
		StepResult::Valid
	}
}

impl M68kStatusBits
{
	pub fn includes(&self, flags: Self) -> bool
	{
		self.and(flags) == flags
	}

	pub fn excludes(&self, flags: Self) -> bool
	{
		self.and(flags) == 0
	}
}

impl Cast<i8> for u32
{
	fn cast_into(self) -> i8
	{
		self as i8
	}

	fn cast_from(value: i8) -> Self
	{
		value as u32
	}
}

impl Cast<i16> for u32
{
	fn cast_into(self) -> i16
	{
		self as i16
	}

	fn cast_from(value: i16) -> Self
	{
		value as u32
	}
}

impl Cast<i32> for u32
{
	fn cast_into(self) -> i32
	{
		self as i32
	}

	fn cast_from(value: i32) -> Self
	{
		value as u32
	}
}

impl Cast<u8> for u32
{
	fn cast_into(self) -> u8
	{
		self as u8
	}

	fn cast_from(value: u8) -> Self
	{
		value as u32
	}
}

impl Cast<u16> for u32
{
	fn cast_into(self) -> u16
	{
		self as u16
	}

	fn cast_from(value: u16) -> Self
	{
		value as u32
	}
}

impl Cast<u32> for u32
{
	fn cast_into(self) -> u32
	{
		self
	}

	fn cast_from(value: u32) -> Self
	{
		value
	}
}

impl UnderlyingStorageFor for i32
{
	type Width16 = i16;
	type Width32 = i32;
	type Width8 = i8;
}

impl UnderlyingStorageFor for u32
{
	type Width16 = u16;
	type Width32 = u32;
	type Width8 = u8;
}

#[cfg(test)]
pub(crate) mod tests
{
	include!("tests/cpu.rs");
}
