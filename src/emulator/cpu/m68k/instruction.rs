// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fmt;
use std::fmt::Display;

use bitmask_enum::bitmask;

use crate::console;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DecodedOperation
{
	pub operation: Instruction,
	pub rx: u8,
	pub ry: u8,
	pub flags: OperationFlags,
	pub operation_size: u8,
	pub op_mode: u8,
	pub mode: u8,
	pub trailing_bytes: u8,
}

#[bitmask(u8)]
pub enum OperationFlags
{
	/// Operation is on memory, not a register
	MemoryNotRegister,
	/// Operation uses rx as immediate not register
	ImmediateNotRegister,
	/// Operation is post-increment mode
	Postincrement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Instruction
{
	// Data movement instructions
	Exg,
	#[allow(unused)]
	Fmove,
	#[allow(unused)]
	Fsmove,
	#[allow(unused)]
	Fdmove,
	#[allow(unused)]
	Fmovem,
	Lea,
	Link,
	Move,
	Move16,
	Movea,
	Movem,
	Movep,
	Moveq,
	Pea,
	Unlk,

	// Integer arithmetic instructions
	Add,
	Adda,
	Addi,
	Addq,
	Addx,
	Clr,
	Cmp,
	Cmpa,
	Cmpi,
	Cmpm,
	Divs,
	Divu,
	Ext,
	Extb,
	Muls,
	Mulu,
	Neg,
	Negx,
	Sub,
	Suba,
	Subi,
	Subq,
	Subx,

	// Logical operation instructions
	And,
	Andi,
	Eor,
	Eori,
	Not,
	Or,
	Ori,

	// Shifting and rotation instructions
	Asl,
	Asr,
	Lsl,
	Lsr,
	Rol,
	Ror,
	Roxl,
	Roxr,
	Swap,

	// Bit manipulation instructioons
	Bchg,
	Bclr,
	Bset,
	Btst,

	// Bitfield instructions
	Bfchg,
	Bfclr,
	Bfexts,
	Bfextu,
	Bfffo,
	Bfins,
	Bfset,
	Bftst,

	// BCD instructions
	Abcd,
	Nbcd,
	Pack,
	Sbcd,
	Unpk,

	// Flow control instructions
	Callm,
	Bcc,
	Fbcc,
	Dbcc,
	Fdbcc,
	Scc,
	Fscc,
	Bra,
	Bsr,
	Jmp,
	Jsr,
	Nop,
	#[allow(unused)]
	Fnop,
	Rtd,
	Rtm,
	Rtr,
	Rts,
	Tst,
	#[allow(unused)]
	Ftst,

	// System control instructioons
	Frestore,
	Fsave,
	#[allow(unused)]
	Moveusp,
	Movec,
	Moves,
	Reset,
	Rte,
	Stop,
	Bkpt,
	Chk,
	Illegal,
	Trap,
	Trapcc,
	Ftrapcc,
	Trapv,

	// Cache control instructions
	Cinvl,
	Cinvp,
	Cinva,
	Cpushl,
	Cpushp,
	Cpusha,

	// Multiprocessor instructions
	Cas,
	Cas2,
	Tas,
	#[allow(unused)]
	Cpbcc,
	#[allow(unused)]
	Cpdbcc,
	#[allow(unused)]
	Cpgen,
	#[allow(unused)]
	Cprestore,
	#[allow(unused)]
	Cpsave,
	#[allow(unused)]
	Cpscc,
	#[allow(unused)]
	Cptrapcc,

	// MMU instructions
	Pbcc,
	Pdbcc,
	Pflusha,
	Pflush,
	Pflushn,
	Pflushan,
	#[allow(unused)]
	Pflushs,
	#[allow(unused)]
	Pflushr,
	#[allow(unused)]
	Pload,
	#[allow(unused)]
	Pmove,
	Prestore,
	Psave,
	#[allow(unused)]
	Pscc,
	Ptest,
	Ptrapcc,

	// FPU operation instructions
	#[allow(unused)]
	Fadd,
	#[allow(unused)]
	Fsadd,
	#[allow(unused)]
	Fdadd,
	#[allow(unused)]
	Fcmp,
	#[allow(unused)]
	Fdiv,
	#[allow(unused)]
	Fsdiv,
	#[allow(unused)]
	Fddiv,
	#[allow(unused)]
	Fmod,
	#[allow(unused)]
	Fmul,
	#[allow(unused)]
	Fsmul,
	#[allow(unused)]
	Fdmul,
	#[allow(unused)]
	Frem,
	#[allow(unused)]
	Fscale,
	#[allow(unused)]
	Fsub,
	#[allow(unused)]
	Fssub,
	#[allow(unused)]
	Fdsub,
	#[allow(unused)]
	Fsgldiv,
	#[allow(unused)]
	Fsglmul,
	#[allow(unused)]
	Fabs,
	#[allow(unused)]
	Facos,
	#[allow(unused)]
	Fasin,
	#[allow(unused)]
	Fatan,
	#[allow(unused)]
	Fcos,
	#[allow(unused)]
	Fcosh,
	#[allow(unused)]
	Fetox,
	#[allow(unused)]
	Fetoxm1,
	#[allow(unused)]
	Fgetexp,
	#[allow(unused)]
	Fgetman,
	#[allow(unused)]
	Fint,
	#[allow(unused)]
	Fintrz,
	#[allow(unused)]
	Flogn,
	#[allow(unused)]
	Flognp1,
	#[allow(unused)]
	Flog10,
	#[allow(unused)]
	Flog2,
	#[allow(unused)]
	Fneg,
	#[allow(unused)]
	Fsin,
	#[allow(unused)]
	Fsinh,
	#[allow(unused)]
	Fsqrt,
	#[allow(unused)]
	Ftan,
	#[allow(unused)]
	Ftanh,
	#[allow(unused)]
	Ftentox,
	#[allow(unused)]
	Ftwotox,

	// Instructions determined by a bit in their trailing bytes
	DivslDivul,
	Chk2Cmp2,
	MulsMulu,
	Privileged,
	TblsTblu,
	Fpu,
}

const INSN_MASK_SIMPLE_REGS: u16 = 0xf1f8;
const INSN_MASK_EA: u16 = 0xf1c0;
const INSN_MASK_EA_NO_REG: u16 = 0xffc0;
const INSN_MASK_VECTOR_REG: u16 = 0xfff8;
const INSN_MASK_DISPLACEMENT: u16 = 0xff00;
const INSN_MASK_SIZE_ONLY: u16 = 0xf000;
const REG_X_SHIFT: usize = 9;
const REG_MASK: u16 = 0x0007;
const RM_MASK: u16 = 0x0008;
const IR_MASK: u16 = 0x0020;
const SIZE_MASK: u16 = 0x00c0;
const SIZE_SHIFT: usize = 6;
const CONDITION_MASK: u16 = 0x0f00;
const CONDITION_SHIFT: usize = 8;
const EA_MODE_MASK: u16 = 0x0038;
const EA_MODE_SHIFT: usize = 3;
const VECTOR_MASK: u16 = 0x0007;
const DISPLACEMENT_MASK: u16 = 0x00ff;

impl DecodedOperation
{
	fn new_unsized(operation: Instruction, rx: u8, ry: u8, mode: u8) -> Self
	{
		Self {
			operation,
			rx,
			ry,
			flags: OperationFlags::none(),
			operation_size: 0,
			op_mode: 0,
			mode,
			trailing_bytes: 0,
		}
	}

	fn new_immediate(operation: Instruction, ry: u8, operation_size: u8, mode: u8) -> Self
	{
		Self {
			operation,
			rx: 0,
			ry,
			flags: OperationFlags::none(),
			operation_size,
			op_mode: 0,
			mode,
			trailing_bytes: 0,
		}
	}

	fn new_immediate_trailing(operation: Instruction, ry: u8, mode: u8, trailing_bytes: u8) -> Self
	{
		Self {
			operation,
			rx: 0,
			ry,
			flags: OperationFlags::ImmediateNotRegister,
			operation_size: 0,
			op_mode: 0,
			mode,
			trailing_bytes,
		}
	}

	fn new_unsized_with_trailing(operation: Instruction, ry: u8, mode: u8, trailing_bytes: u8) -> Self
	{
		Self {
			operation,
			rx: 0,
			ry,
			flags: OperationFlags::none(),
			operation_size: 0,
			op_mode: 0,
			mode,
			trailing_bytes,
		}
	}

	fn new_simple(operation: Instruction, rx: u8, ry: u8) -> Self
	{
		Self {
			operation,
			rx,
			ry,
			flags: OperationFlags::none(),
			operation_size: 0,
			op_mode: 0,
			mode: 0,
			trailing_bytes: 0,
		}
	}

	fn new_simple_sized(operation: Instruction, rx: u8, ry: u8, operation_size: u8) -> Self
	{
		Self {
			operation,
			rx,
			ry,
			flags: OperationFlags::none(),
			operation_size,
			op_mode: 0,
			mode: 0,
			trailing_bytes: 0,
		}
	}

	fn new_simple_with_trailing(operation: Instruction, rx: u8, ry: u8, trailing_bytes: u8) -> Self
	{
		Self {
			operation,
			rx,
			ry,
			flags: OperationFlags::none(),
			operation_size: 0,
			op_mode: 0,
			mode: 0,
			trailing_bytes,
		}
	}

	fn new_simple_with_op_mode(operation: Instruction, rx: u8, ry: u8, op_mode: u8) -> Self
	{
		Self {
			operation,
			rx,
			ry,
			flags: OperationFlags::none(),
			operation_size: 0,
			op_mode,
			mode: 0,
			trailing_bytes: 0,
		}
	}

	fn new_simple_flags(operation: Instruction, rx: u8, ry: u8, flags: OperationFlags) -> Self
	{
		Self {
			operation,
			rx,
			ry,
			flags,
			operation_size: 0,
			op_mode: 0,
			mode: 0,
			trailing_bytes: 0,
		}
	}

	fn new_simple_flags_sized(operation: Instruction, rx: u8, ry: u8, flags: OperationFlags, operation_size: u8)
	-> Self
	{
		Self {
			operation,
			rx,
			ry,
			flags,
			operation_size,
			op_mode: 0,
			mode: 0,
			trailing_bytes: 0,
		}
	}

	fn new_simple_flags_with_trailing(
		operation: Instruction,
		rx: u8,
		ry: u8,
		flags: OperationFlags,
		trailing_bytes: u8,
	) -> Self
	{
		Self {
			operation,
			rx,
			ry,
			flags,
			operation_size: 0,
			op_mode: 0,
			mode: 0,
			trailing_bytes,
		}
	}

	fn new_with_displacement(operation: Instruction, displacement: u8, op_mode: u8) -> Self
	{
		Self {
			operation,
			rx: displacement,
			ry: 0,
			flags: OperationFlags::none(),
			operation_size: 0,
			op_mode,
			mode: 0,
			trailing_bytes:
				// There are two special displacement values. A displacement of 0 means a 16-bit one follows
				if displacement == 0 {
					2
				}
				// A displacement value of 255 means a 32-bit one follows
				else if displacement == 0xff {
					4
				}
				// Otherwise nothing follows.
				else {
					0
				},
		}
	}

	fn new_sized_with_trailing(operation: Instruction, rx: u8, ry: u8, operation_size: u8, trailing_bytes: u8) -> Self
	{
		Self {
			operation,
			rx,
			ry,
			flags: OperationFlags::none(),
			operation_size,
			op_mode: 0,
			mode: 0,
			trailing_bytes,
		}
	}

	fn new(operation: Instruction) -> Self
	{
		Self {
			operation,
			rx: 0,
			ry: 0,
			flags: OperationFlags::none(),
			operation_size: 0,
			op_mode: 0,
			mode: 0,
			trailing_bytes: 0,
		}
	}

	pub fn unpack_size(&self) -> usize
	{
		if self.operation_size == 0 {
			// u8 operation size
			1
		} else if self.operation_size == 1 {
			// u16 operation size
			2
		} else {
			// u32 operation size
			4
		}
	}
}

impl Default for DecodedOperation
{
	fn default() -> Self
	{
		Self {
			operation: Instruction::Illegal,
			rx: 0,
			ry: 0,
			flags: OperationFlags::none(),
			operation_size: 0,
			op_mode: 0,
			mode: 0,
			trailing_bytes: 0,
		}
	}
}

impl From<u16> for DecodedOperation
{
	fn from(insn: u16) -> Self
	{
		// Extract out the effective addressing mode
		let ea_mode = ((insn & EA_MODE_MASK) >> EA_MODE_SHIFT) as u8;
		let ea_reg = (insn & REG_MASK) as u8;

		// Decode instructions that use the effective address form
		match insn & INSN_MASK_EA {
			0xd000 | 0xd040 | 0xd080 | 0xd100 | 0xd140 | 0xd180 if
				// If the effective address target is used only as a source operand
				if (insn & 0x0100) == 0 {
					// ADD is allowed all valid modes
					!(ea_mode == 7 && ea_reg > 4)
				}
				// Otherwise if it's a target, the requirements are much stricter
				else {
					// ADD is not allowed with direct register usage
					ea_mode != 0 && ea_mode != 1 &&
					// ADD is not allowed with `#<data>` mode or PC-rel data register
					// usage, only u16 and u32 indirect mode 7
					!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1))
				} => {
					return DecodedOperation {
						operation: Instruction::Add,
						rx: ((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ry: ea_reg,
						flags: OperationFlags::none(),
						operation_size: ((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						// Extract the operation direction information
						op_mode: ((insn & 0x0100) >> 8) as u8,
						mode: ea_mode,
						trailing_bytes: 0,
					};
				},
			0xd0c0 | 0xd1c0 if
				// ADDA is allowed all valid modes
				!(ea_mode == 7 && ea_reg > 4) => {
					return DecodedOperation {
						operation: Instruction::Adda,
						rx: ((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ry: ea_reg,
						flags: OperationFlags::none(),
						// Decode whether 16- or 32-bit operation
						operation_size: if (insn & 0x01c0) == 0x00c0 {
							2
						} else {
							4
						},
						op_mode: 0,
						mode: ea_mode,
						trailing_bytes: 0,
					};
				},
			0x5000 | 0x5040 | 0x5080 if
				// ADDQ is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation {
						operation: Instruction::Addq,
						rx: ((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ry: ea_reg,
						flags: OperationFlags::ImmediateNotRegister,
						operation_size: ((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						op_mode: 0,
						mode: ea_mode,
						trailing_bytes: 0,
					};
				},
			0xc000 | 0xc040 | 0xc080 | 0xc100 | 0xc140 | 0xc180 if
				// If the effective address target is used only as a source operand
				if (insn & 0x0100) == 0 {
					// AND is not allowed with address registers
					ea_mode != 1 &&
					// AND is allowed all valid mode 7 modes
					!(ea_mode == 7 && ea_reg > 4)
				}
				// Otherwise if it's a target, the requirements are much stricter
				else {
					// AND is not allowed with direct register usage
					ea_mode != 0 && ea_mode != 1 &&
					// AND is not allowed with `#<data>` mode or PC-rel data register
					// usage, only u16 and u32 indirect mode 7
					!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1))
				} => {
					return DecodedOperation {
						operation: Instruction::And,
						rx: ((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ry: ea_reg,
						flags: OperationFlags::none(),
						operation_size: ((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						// Extract the operation direction information
						op_mode: ((insn & 0x0100) >> 8) as u8,
						mode: ea_mode,
						trailing_bytes: 0,
					};
				},
			0x0140 if
				// BCHG is not allowed with address registers
				ea_mode != 1 &&
				// BCHG uses only the u16 and u32 indirect modes for mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized(
						Instruction::Bchg,
						((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ea_reg,
						ea_mode,
					);
				},
			0x0180 if
				// BCLR is not allowed with address registers
				ea_mode != 1 &&
				// BCLR uses only the u16 and u32 indirect modes for mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized(
						Instruction::Bclr,
						((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ea_reg,
						ea_mode,
					);
				},
			0x01c0 if
				// BSET is not allowed with address registers
				ea_mode != 1 &&
				// BSET uses only the u16 and u32 indirect modes for mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized(
						Instruction::Bset,
						((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ea_reg,
						ea_mode,
					);
				},
			0x0100 if
				// BTST is not allowed with address registers
				ea_mode != 1 &&
				// BTST doesn't use a couple of the mode 7 modes
				!(ea_mode == 7 && (ea_reg == 5 || ea_reg == 6 || ea_reg == 7)) => {
					return DecodedOperation::new_unsized(
						Instruction::Btst,
						((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ea_reg,
						ea_mode,
					);
				},
			0x4100 | 0x4180 if
				// CHK is not allowed with address registers
				ea_mode != 1 &&
				// CHK is allowed all valid mode 7 modes
				!(ea_mode == 7 && ea_reg > 4) => {
					return DecodedOperation {
						operation: Instruction::Chk,
						rx: ((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ry: ea_reg,
						flags: OperationFlags::none(),
						// Decode whether 16- or 32-bit operation
						operation_size: if (insn & 0x0080) != 0 {
							2
						} else {
							4
						},
						op_mode: 0,
						mode: ea_mode,
						trailing_bytes: 0,
					};
				},
			0xb000 | 0xb040 | 0xb080 if
				// CMP is allowed all valid mode 7 modes
				!(ea_mode == 7 && ea_reg > 4) => {
					return DecodedOperation {
						operation: Instruction::Cmp,
						rx: ((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ry: ea_reg,
						flags: OperationFlags::none(),
						operation_size: ((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						op_mode: 0,
						mode: ea_mode,
						trailing_bytes: 0,
					};
				}
			0xb0c0 | 0xb1c0  if
				// CMPA is allowed all valid mode 7 modes
				!(ea_mode == 7 && ea_reg > 4) => {
					return DecodedOperation {
						operation: Instruction::Cmpa,
						rx: ((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ry: ea_reg,
						flags: OperationFlags::none(),
						// Decode whether 16- or 32-bit operation
						operation_size: if (insn & 0x01c0) == 0x00c0 {
							2
						} else {
							4
						},
						op_mode: 0,
						mode: ea_mode,
						trailing_bytes: 0,
					};
				},
			0x81c0 if
				// DIVS is not allowed with address registers
				ea_mode != 1 &&
				// DIVS is allowed all valid mode 7 modes
				!(ea_mode == 7 && ea_reg > 4) => {
					return DecodedOperation::new_unsized(
						Instruction::Divs,
						((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ea_reg,
						ea_mode,
					);
				},
			0x80c0 if
				// DIVU is not allowed with address registers
				ea_mode != 1 &&
				// DIVU is allowed all valid mode 7 modes
				!(ea_mode == 7 && ea_reg > 4) => {
					return DecodedOperation::new_unsized(
						Instruction::Divu,
						((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ea_reg,
						ea_mode,
					);
				},
			0xb100 | 0xb140 | 0xb180 if
				// EOR is not allowed with address registers
				ea_mode != 1 &&
				// EOR is not allowed with `#<data>` mode or PC-rel data register usage,
				// only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1))
				=> {
					return DecodedOperation {
						operation: Instruction::Eor,
						rx: ((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ry: ea_reg,
						flags: OperationFlags::none(),
						operation_size: ((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						op_mode: 0,
						mode: ea_mode,
						trailing_bytes: 0,
					};
				},
			0x41c0 if
				// LEA is not allowed with direct register usage, or with register modification
				ea_mode != 0 && ea_mode != 1 && ea_mode != 3 && ea_mode != 4 &&
				// LEA is not allowed with `#<data>` mode 7
				!(ea_mode == 7 && (ea_reg & 0x04) != 0) => {
					return DecodedOperation::new_unsized(
						Instruction::Lea,
						((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ea_reg,
						ea_mode,
					);
				}
			0x2040 | 0x3040 if
				// MOVEA is allowed all valid modes
				!(ea_mode == 7 && ea_reg > 4) => {
					return DecodedOperation {
						operation: Instruction::Movea,
						rx: ((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ry: ea_reg,
						flags: OperationFlags::none(),
						// Extract whether this is a u16 or u32 operation
						operation_size: if (insn & 0x1000) != 0 {
							2
						} else {
							4
						},
						op_mode: 0,
						mode: ea_mode,
						trailing_bytes: 0,
					};
				},
			0xc1c0 if
				// MULS is not allowed with address registers
				ea_mode != 1 &&
				// MULS is allowed all valid mode 7 modes
				!(ea_mode == 7 && ea_reg > 4) => {
					return DecodedOperation::new_unsized(
						Instruction::Muls,
						((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ea_reg,
						ea_mode,
					);
				},
			0xc0c0 if
				// MULU is not allowed with address registers
				ea_mode != 1 &&
				// MULU is allowed all valid mode 7 modes
				!(ea_mode == 7 && ea_reg > 4) => {
					return DecodedOperation::new_unsized(
						Instruction::Mulu,
						((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ea_reg,
						ea_mode,
					);
				},
			0x8000 | 0x8040 | 0x8080 | 0x8100 | 0x8140 | 0x8180 if
				// If the effective address target is used only as a source operand
				if (insn & 0x0100) == 0 {
					// OR is not allowed with address registers
					ea_mode != 1 &&
					// OR is allowed all valid modes
					!(ea_mode == 7 && ea_reg > 4)
				}
				// Otherwise if it's a target, the requirements are much stricter
				else {
					// OR is not allowed with direct register usage
					ea_mode != 0 && ea_mode != 1 &&
					// OR is not allowed with `#<data>` mode or PC-rel data register
					// usage, only u16 and u32 indirect mode 7
					!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1))
				} => {
					return DecodedOperation {
						operation: Instruction::Or,
						rx: ((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ry: ea_reg,
						flags: OperationFlags::none(),
						operation_size: ((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						// Extract the operation direction information
						op_mode: ((insn & 0x0100) >> 8) as u8,
						mode: ea_mode,
						trailing_bytes: 0,
					};
				},
			0x50c0 | 0x51c0 if
				// Scc is not allowed with address registers
				ea_mode != 1 &&
				// Scc is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation {
						operation: Instruction::Scc,
						rx: 0,
						ry: ea_reg,
						flags: OperationFlags::none(),
						operation_size: 0,
						op_mode: ((insn & CONDITION_MASK) >> CONDITION_SHIFT) as u8,
						mode: ea_mode,
						trailing_bytes: 0,
					};
				},
			0x9000 | 0x9040 | 0x9080 | 0x9100 | 0x9140 | 0x9180 if
				// If the effective address target is used only as a source operand
				if (insn & 0x0100) == 0 {
					// SUB is allowed all valid modes
					!(ea_mode == 7 && ea_reg > 4)
				}
				// Otherwise if it's a target, the requirements are much stricter
				else {
					// SUB is not allowed with direct register usage
					ea_mode != 0 && ea_mode != 1 &&
					// SUB is not allowed with `#<data>` mode or PC-rel data register
					// usage, only u16 and u32 indirect mode 7
					!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1))
				} => {
					return DecodedOperation {
						operation: Instruction::Sub,
						rx: ((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ry: ea_reg,
						flags: OperationFlags::none(),
						operation_size: ((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						// Extract the operation direction information
						op_mode: ((insn & 0x0100) >> 8) as u8,
						mode: ea_mode,
						trailing_bytes: 0,
					};
				},
			0x90c0 | 0x91c0 if
				// SUBA is allowed all valid modes
				!(ea_mode == 7 && ea_reg > 4) => {
					return DecodedOperation {
						operation: Instruction::Suba,
						rx: ((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ry: ea_reg,
						flags: OperationFlags::none(),
						// Decode whether 16- or 32-bit operation
						operation_size: if (insn & 0x01c0) == 0x00c0 {
							2
						} else {
							4
						},
						op_mode: 0,
						mode: ea_mode,
						trailing_bytes: 0,
					};
				},
			0x5100 | 0x5140 | 0x5180 if
				// SUBQ is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation {
						operation: Instruction::Subq,
						rx: ((insn >> REG_X_SHIFT) & REG_MASK) as u8,
						ry: ea_reg,
						flags: OperationFlags::ImmediateNotRegister,
						operation_size: ((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						op_mode: 0,
						mode: ea_mode,
						trailing_bytes: 0,
					};
				},
			_ => {},
		};

		// Decode instructions that use the effective address form without an Rx register
		match insn & INSN_MASK_EA_NO_REG {
			0x0600 | 0x0640 | 0x0680 if
				// ADDI is not allowed with address registers
				ea_mode != 1 &&
				// ADDI is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_immediate(
						Instruction::Addi,
						ea_reg,
						((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						ea_mode,
					);
				},
			0x0200 | 0x0240 | 0x0280 if
				// ANDI is not allowed with address registers
				ea_mode != 1 &&
				// ANDI is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_immediate(
						Instruction::Andi,
						ea_reg,
						((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						ea_mode,
					);
				},
			0xe0c0 if
				// ASR is not allowed with direct register usage
				ea_mode != 0 && ea_mode != 1 &&
				// ASR is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation {
						operation: Instruction::Asr,
						rx: 0,
						ry: ea_reg,
						flags: OperationFlags::MemoryNotRegister,
						operation_size: 1,
						op_mode: 0,
						mode: ea_mode,
						trailing_bytes: 0
					};
				},
			0xe1c0 if
				// ASL is not allowed with direct register usage
				ea_mode != 0 && ea_mode != 1 &&
				// ASL is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation {
						operation: Instruction::Asl,
						rx: 0,
						ry: ea_reg,
						flags: OperationFlags::MemoryNotRegister,
						operation_size: 1,
						op_mode: 0,
						mode: ea_mode,
						trailing_bytes: 0
					};
				},
			0x0840 if
				// BCHG is not allowed with address registers
				ea_mode != 1 &&
				// BCHG is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_immediate_trailing(
						Instruction::Bchg,
						ea_reg,
						ea_mode,
						2, // 16-bit bit number follows (8 bits used)
					);
				},
			0x0880 if
				// BCLR is not allowed with address registers
				ea_mode != 1 &&
				// BCLR is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_immediate_trailing(
						Instruction::Bclr,
						ea_reg,
						ea_mode,
						2, // 16-bit bit number follows (8 bits used)
					);
				},
			0xeac0 if
				// BFCHG is not allowed with address registers, or with register modification
				ea_mode != 1 && ea_mode != 3 && ea_mode != 4 &&
				// BFCHG is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_immediate_trailing(
						Instruction::Bfchg,
						ea_reg,
						ea_mode,
						2, // 16-bit {offset:width} follows
					);
				},
			0xecc0 if
				// BFCLR is not allowed with address registers, or with register modification
				ea_mode != 1 && ea_mode != 3 && ea_mode != 4 &&
				// BFCLR is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_immediate_trailing(
						Instruction::Bfclr,
						ea_reg,
						ea_mode,
						2, // 16-bit {offset:width} follows
					);
				},
			0xebc0 if
				// BFEXTS is not allowed with address registers, or with register modification
				ea_mode != 1 && ea_mode != 3 && ea_mode != 4 &&
				// BFEXTS is not allowed with `#<data>` mode 7
				!(ea_mode == 7 && (ea_reg & 0x04) != 0) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Bfexts,
						ea_reg,
						ea_mode,
						2, // 16-bit {offset:width}, Dn follows
					);
				},
			0xe9c0 if
				// BFEXTU is not allowed with address registers, or with register modification
				ea_mode != 1 && ea_mode != 3 && ea_mode != 4 &&
				// BFEXTU is not allowed with `#<data>` mode 7
				!(ea_mode == 7 && (ea_reg & 0x04) != 0) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Bfextu,
						ea_reg,
						ea_mode,
						2, // 16-bit {offset:width}, Dn follows
					);
				},
			0xedc0 if
				// BFFFO is not allowed with address registers, or with register modification
				ea_mode != 1 && ea_mode != 3 && ea_mode != 4 &&
				// BFFFO is not allowed with `#<data>` mode 7
				!(ea_mode == 7 && (ea_reg & 0x04) != 0) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Bfffo,
						ea_reg,
						ea_mode,
						2, // 16-bit {offset:width}, Dn follows
					);
				},
			0xefc0 if
				// BFINS is not allowed with address registers, or with register modification
				ea_mode != 1 && ea_mode != 3 && ea_mode != 4 &&
				// BFINS is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Bfins,
						ea_reg,
						ea_mode,
						2, // 16-bit {offset:width}, Dn follows
					);
				},
			0xeec0 if
				// BFSET is not allowed with address registers, or with register modification
				ea_mode != 1 && ea_mode != 3 && ea_mode != 4 &&
				// BFSET is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Bfset,
						ea_reg,
						ea_mode,
						2, // 16-bit {offset:width}, Dn follows
					);
				},
			0xe8c0 if
				// BFTST is not allowed with address registers, or with register modification
				ea_mode != 1 && ea_mode != 3 && ea_mode != 4 &&
				// BFTST is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Bftst,
						ea_reg,
						ea_mode,
						2, // 16-bit {offset:width}, Dn follows
					);
				},
			0x08c0 if
				// BSET is not allowed with address registers
				ea_mode != 1 &&
				// BSET is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_immediate_trailing(
						Instruction::Bset,
						ea_reg,
						ea_mode,
						2, // 16-bit number follows (8 bits used)
					);
				},
			0x0800 if
				// BTST is not allowed with address registers
				ea_mode != 1 &&
				// BTST is not allowed with `#<data>` mode 7
				!(ea_mode == 7 && (ea_reg & 0x04) != 0) => {
					return DecodedOperation::new_immediate_trailing(
						Instruction::Btst,
						ea_reg,
						ea_mode,
						2, // 16-bit number follows (8 bits used)
					);
				},
			0x06c0 if
				// CALLM is not allowed with direct register usage, or with register modification
				ea_mode != 0 && ea_mode != 1 && ea_mode != 3 && ea_mode != 4 &&
				// CALLM is not allowed with `#<data>` mode 7
				!(ea_mode == 7 && (ea_reg & 0x04) != 0) => {
					return DecodedOperation::new_immediate_trailing(
						Instruction::Callm,
						ea_reg,
						ea_mode,
						2, // 16-bit argument count follows (8 bits used)
					);
				},
			0x0ac0 | 0x0cc0 | 0x0ec0 if
				// CAS is not allowed with direct register usage
				ea_mode != 0 && ea_mode != 1 &&
				// CAS is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation {
						operation: Instruction::Cas,
						rx: 0,
						ry: ea_reg,
						flags: OperationFlags::ImmediateNotRegister,
						operation_size: ((insn & 0x0600) >> 9) as u8,
						op_mode: 0,
						mode: ea_mode,
						trailing_bytes: 2, // 16-bit Dc, Du follows
					};
				},
			0x00c0 | 0x02c0 | 0x04c0 if
				// Only non-altering indirection modes are allowed for CHK2/CMP2
				ea_mode != 0 && ea_mode != 1 && ea_mode != 3 && ea_mode != 4 &&
				// CHK2/CMP2 is not allowed with `#<data>` mode 7
				!(ea_mode == 7 && (ea_reg & 0x04) != 0) => {
					return DecodedOperation {
						operation: Instruction::Chk2Cmp2,
						rx: 0,
						ry: ea_reg,
						flags: OperationFlags::ImmediateNotRegister,
						operation_size: ((insn & 0x0600) >> 9) as u8,
						op_mode: 0,
						mode: ea_mode,
						trailing_bytes: 2, // 16-bit Rn follows, bit 11 determines if chk2 (1) or cmp2 (0)
					};
				},
			0x4200 | 0x4240 | 0x4280 if
				// CLR is not allowed with address registers
				ea_mode != 1 &&
				// CLR is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_immediate(
						Instruction::Clr,
						ea_reg,
						((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						ea_mode,
					);
				},
			0x0c00 | 0x0c40 | 0x0c80 if
				// CMPI is not allowed with address registers
				ea_mode != 1 &&
				// CMPI is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_immediate(
						Instruction::Cmpi,
						ea_reg,
						((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						ea_mode,
					);
				},
			0x4c40 if
				// DIVSL/DIVUL is not allowed with address registers
				ea_mode != 1 &&
				// DIVSL/DIVUL is allowed all valid mode 7 modes
				!(ea_mode == 7 && ea_reg > 4) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::DivslDivul,
						ea_reg,
						ea_mode,
						2, // 16-bit Dr:Dq follows, bit 11 determines if DIVSL (1) or DIVUL (0)
					);
				}
			0x0a00 | 0x0a40 | 0x0a80 if
				// EORI is not allowed with address registers
				ea_mode != 1 &&
				// EORI is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_immediate(
						Instruction::Eori,
						ea_reg,
						((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						ea_mode,
					);
				},
			0xf280 | 0xf2c0 if
				// Only condition codes up to (and including) 0x1f are valid
				(ea_mode & 0x04) != 0 => {
					return DecodedOperation {
						operation: Instruction::Fbcc,
						rx: 0,
						ry: 0,
						flags: OperationFlags::none(),
						operation_size: 0,
						op_mode: (ea_mode << 3) | ea_reg, // Rebuild the condition code
						mode: 0,
						trailing_bytes: if (insn & 0x0040) == 0 {
							2
						} else {
							4
						}, // 16- or 32-bit of displacement follows
					};
				},
			0xf200 if
				// F* instructions are not allowed with address registers
				ea_mode != 1 &&
				// F* instructions are allowed all valid mode 7 modes
				!(ea_mode == 7 && ea_reg > 4) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Fpu,
						ea_reg,
						ea_mode,
						2, // 16-bit instruction continuation follows
					);
				},
			0xf340 if
				// FRESTORE is not allowed with direct register usage, or with pre-dec register modification
				ea_mode != 0 && ea_mode != 1 && ea_mode != 4 &&
				// FRESTORE is not allowed with `#<data>` mode 7
				!(ea_mode == 7 && (ea_reg & 0x04) != 0) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Frestore,
						ea_reg,
						ea_mode,
						0,
					);
				},
			0xf300 if
				// FSAVE is not allowed with direct register usage, or with pre-dec register modification
				ea_mode != 0 && ea_mode != 1 && ea_mode != 4 &&
				// FSAVE is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Fsave,
						ea_reg,
						ea_mode,
						0,
					);
				},
			0xf240 if
				// FScc instruction is not allowed with address registers
				ea_mode != 1 &&
				// FScc is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Fscc,
						ea_reg,
						ea_mode,
						2, // 16-bits follow (5 bits used) for conditional predicate
					);
				},
			0x4ec0 if
				// Only non-altering indirection modes are allowed for JMP
				ea_mode != 0 && ea_mode != 1 && ea_mode != 3 && ea_mode != 4 &&
				// JMP is not allowed with `#<data>` mode 7
				!(ea_mode == 7 && (ea_reg & 0x04) != 0) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Jmp,
						ea_reg,
						ea_mode,
						0,
					);
				},
			0x4e80 if
				// Only non-altering indirection modes are allowed for JSR
				ea_mode != 0 && ea_mode != 1 && ea_mode != 3 && ea_mode != 4 &&
				// JSR is not allowed with `#<data>` mode 7
				!(ea_mode == 7 && (ea_reg & 0x04) != 0) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Jsr,
						ea_reg,
						ea_mode,
						0,
					);
				},
			0xe2c0 if
				// LSR is not allowed with direct register usage
				ea_mode != 0 && ea_mode != 1 &&
				// LSR is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation {
						operation: Instruction::Lsr,
						rx: 0,
						ry: ea_reg,
						flags: OperationFlags::MemoryNotRegister,
						operation_size: 1,
						op_mode: 0,
						mode: ea_mode,
						trailing_bytes: 0
					};
				},
			0xe3c0 if
				// LSL is not allowed with direct register usage
				ea_mode != 0 && ea_mode != 1 &&
				// LSL is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation {
						operation: Instruction::Lsl,
						rx: 0,
						ry: ea_reg,
						flags: OperationFlags::MemoryNotRegister,
						operation_size: 1,
						op_mode: 0,
						mode: ea_mode,
						trailing_bytes: 0
					};
				},
			0x42c0 if
				// MOVE from CCR is not allowed with address registers
				ea_mode != 1 &&
				// MOVE from CCR is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized(
						Instruction::Move,
						8, // 8 is a special register number (not otherwise valid) indicating CCR.
						ea_reg,
						ea_mode,
					);
				},
			0x44c0 if
				// MOVE to CCR is not allowed with address registers
				ea_mode != 1 &&
				// MOVE to CCR is allowed all valid mode 7 modes
				!(ea_mode == 7 && ea_reg > 4) => {
					return DecodedOperation::new_unsized(
						Instruction::Move,
						ea_reg,
						8, // 8 is a special register number (not otherwise valid) indicating CCR.
						ea_mode,
					);
				},
			0x40c0 if
				// MOVE from SR is not allowed with address registers
				ea_mode != 1 &&
				// MOVE from SR is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized(
						Instruction::Move,
						9, // 9 is a special register number (not otherwise valid) indicating SR.
						ea_reg,
						ea_mode,
					);
				},
			0x46c0 if
				// MOVE to SR is not allowed with address registers
				ea_mode != 1 &&
				// MOVE to SR is allowed all valid mode 7 modes
				!(ea_mode == 7 && ea_reg > 4) => {
					return DecodedOperation::new_unsized(
						Instruction::Move,
						ea_reg,
						9, // 9 is a special register number (not otherwise valid) indicating SR.
						ea_mode,
					);
				},
			0x4880 | 0x48c0 | 0x4c80 | 0x4cc0 if
				// MOVEM is not allowed with direct register usage
				ea_mode != 0 && ea_mode != 1 &&
				// If this is a reg -> mem MOVEM
				if (insn & 0x0400) == 0 {
					// MOVEM is not allowed with postincrement mode
					ea_mode != 3 &&
					// MOVEM is not allowed with `#<data>` mode or PC-rel data register
					// usage, only u16 and u32 indirect mode 7
					!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1))
				}
				// Otherwise if this is a mem -> reg MOVEM
				else {
					// MOVEM is not allowed with predecrement mode
					ea_mode != 4 &&
					// MOVEM is not allowed with `#<data>` mode 7
					!(ea_mode == 7 && (ea_reg & 0x04) != 0)
				} => {
					return DecodedOperation {
						operation: Instruction::Movem,
						rx: 0,
						ry: ea_reg,
						flags: OperationFlags::none(),
						// Extract whether the registers should be moved as u16's or u32's
						operation_size: if (insn & 0x0040) == 0 {
							2
						} else {
							4
						},
						// Extract out the transfer direction
						op_mode: ((insn & 0x0400) >> 10) as u8,
						mode: ea_mode,
						trailing_bytes: 2, // 16-bit register list mask follows
					};
				},
			0x0e00 | 0x0e40 | 0x0e80 if
				// MOVES is not allowed with direct register usage
				ea_mode != 0 && ea_mode != 1 &&
				// MOVES is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_immediate(
						Instruction::Moves,
						ea_reg,
						((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						ea_mode,
					);
				},
			0x4c00 if
				// MULS/MULU is not allowed with address registers
				ea_mode != 1 &&
				// MULS/MULU is allowed all valid mode 7 modes
				!(ea_mode == 7 && ea_reg > 4) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::MulsMulu,
						ea_reg,
						ea_mode,
						2, // 16-bit Dh - Dl follows, bit 11 determines of MULS (1) or MULU (0)
					);
				},
			0x4800 if
				// NBCD is not allowed with address registers
				ea_mode != 1 &&
				// NBCD is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Nbcd,
						ea_reg,
						ea_mode,
						0,
					);
				},
			0x4400 | 0x4440 | 0x4480 if
				// NEG is not allowed with address registers
				ea_mode != 1 &&
				// NEG is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_immediate(
						Instruction::Neg,
						ea_reg,
						((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						ea_mode,
					);
				},
			0x4000 | 0x4040 | 0x4080 if
				// NEGX is not allowed with address registers
				ea_mode != 1 &&
				// NEGX is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_immediate(
						Instruction::Negx,
						ea_reg,
						((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						ea_mode,
					);
				},
			0x4600 | 0x4640 | 0x4680 if
				// NOT is not allowed with address registers
				ea_mode != 1 &&
				// NOT is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_immediate(
						Instruction::Not,
						ea_reg,
						((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						ea_mode,
					);
				},
			0x0000 | 0x0040 | 0x0080 if
				// ORI is not allowed with address registers
				ea_mode != 1 &&
				// ORI is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_immediate(
						Instruction::Ori,
						ea_reg,
						((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						ea_mode,
					);
				},
			0x4840 if
				// PEA is not allowed with direct register usage, or with register modification
				ea_mode != 0 && ea_mode != 1 && ea_mode != 3 && ea_mode != 4 &&
				// PEA is not allowed with `#<data>` mode 7
				!(ea_mode == 7 && (ea_reg & 0x04) != 0) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Pea,
						ea_reg,
						ea_mode,
						0,
					);
				},
			0xf080 if
				// Only condition codes up to (and including) 0x0f are valid
				ea_mode == 0 || ea_mode == 1 => {
					return DecodedOperation {
						operation: Instruction::Pbcc,
						rx: 0,
						ry: 0,
						flags: OperationFlags::none(),
						operation_size: 0,
						op_mode: (ea_mode << 3) | ea_reg, // Rebuild the condition code
						mode: 0,
						trailing_bytes: if (insn & 0x0040) == 0 {
							2
						} else {
							4
						}, // 16- or 32-bit of displacement follows
					};
				},
			0xf140 if
				// PRESTORE is not allowed with direct register usage, or with pre-dec register modification
				ea_mode != 0 && ea_mode != 1 && ea_mode != 4 &&
				// PRESTORE is not allowed with `#<data>` mode 7
				!(ea_mode == 7 && (ea_reg & 0x04) != 0) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Prestore,
						ea_reg,
						ea_mode,
						0,
					);
				},
			0xf000 | 0xf040 if
				// P* instruction is allowed all valid mode 7 modes
				!(ea_mode == 7 && ea_reg > 4) &&
				// Filter out PDBcc
				!((insn & 0x00c0) == 0x0040 && ea_mode == 1) &&
				// filter out PTRAPcc
				!((insn & 0x00c0) == 0x0040 && ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation {
						operation: Instruction::Privileged,
						rx: 0,
						ry: ea_reg,
						flags: OperationFlags::none(),
						operation_size: 0,
						// Extract which block of privileged instructions this one belongs to
						op_mode: ((insn & 0x00c0) >> 6) as u8,
						mode: ea_mode,
						trailing_bytes: 2, // 16-bit instruction continuation follows
					};
				},
			0xf100 if
				// PSAVE is not allowed with direct register usage, or with pre-dec register modification
				ea_mode != 0 && ea_mode != 1 && ea_mode != 4 &&
				// PSAVE is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Psave,
						ea_reg,
						ea_mode,
						0,
					);
				},
			0xe6c0 if
				// ROR is not allowed with direct register usage
				ea_mode != 0 && ea_mode != 1 &&
				// ROR is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Ror,
						ea_reg,
						ea_mode,
						0,
					);
				},
			0xe7c0 if
				// ROL is not allowed with direct register usage
				ea_mode != 0 && ea_mode != 1 &&
				// ROL is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Rol,
						ea_reg,
						ea_mode,
						0,
					);
				},
			0xe4c0 if
				// ROXR is not allowed with direct register usage
				ea_mode != 0 && ea_mode != 1 &&
				// ROXR is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Roxr,
						ea_reg,
						ea_mode,
						0,
					);
				},
			0xe5c0 if
				// ROXL is not allowed with direct register usage
				ea_mode != 0 && ea_mode != 1 &&
				// ROXL is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Roxl,
						ea_reg,
						ea_mode,
						0,
					);
				},

			0x0400 | 0x0440 | 0x0480 if
				// SUBI is not allowed with address registers
				ea_mode != 1 &&
				// SUBI is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_immediate(
						Instruction::Subi,
						ea_reg,
						((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						ea_mode,
					);
				},
			0x4ac0 if
				// TAS is not allowed with address registers
				ea_mode != 1 &&
				// TAS is not allowed with `#<data>` mode or PC-rel data register
				// usage, only u16 and u32 indirect mode 7
				!(ea_mode == 7 && !(ea_reg == 0 || ea_reg == 1)) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::Tas,
						ea_reg,
						ea_mode,
						0,
					);
				},
			0xf800 if
				// TBLU/TBLS is not allowed with address registers, or with post-inc register modification
				ea_mode != 1 && ea_mode != 3 &&
				// TBLU/TBLS is not allowed with `#<data>` mode 7
				!(ea_mode == 7 && (ea_reg & 0x04) != 0) => {
					return DecodedOperation::new_unsized_with_trailing(
						Instruction::TblsTblu,
						ea_reg,
						ea_mode,
						2, // 16-bit instruction continuation follows, containing Dx, Dyn, size.
						// Bit 8 determines DReg (0) vs TLB (1), bit 11 determines TLBS (1) vs TBLU (0)
					);
				},
			0x4a00 | 0x4a40 | 0x4a80 if
				// TST is allowed all valid mode 7 modes
				!(ea_mode == 7 && ea_reg > 4) => {
					return DecodedOperation::new_immediate(
						Instruction::Tst,
						ea_reg,
						((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
						ea_mode,
					);
				},
			_ => {},
		};

		// Decode instructions that specify only a vector or register field
		match insn & INSN_MASK_VECTOR_REG {
			0x4848 => return DecodedOperation::new_simple(Instruction::Bkpt, (insn & VECTOR_MASK) as u8, 0),
			0xf408 | 0xf448 | 0xf488 | 0xf4c8 => {
				return DecodedOperation::new_simple(
					Instruction::Cinvl,
					(insn & REG_MASK) as u8,
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0xf410 | 0xf450 | 0xf490 | 0xf4d0 => {
				return DecodedOperation::new_simple(
					Instruction::Cinvp,
					(insn & REG_MASK) as u8,
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0xf418 | 0xf458 | 0xf498 | 0xf4d8 => {
				return DecodedOperation::new_simple(
					Instruction::Cinva,
					(insn & REG_MASK) as u8,
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0xf428 | 0xf468 | 0xf4a8 | 0xf4e8 => {
				return DecodedOperation::new_simple(
					Instruction::Cpushl,
					(insn & REG_MASK) as u8,
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0xf430 | 0xf470 | 0xf4b0 | 0xf4f0 => {
				return DecodedOperation::new_simple(
					Instruction::Cpushp,
					(insn & REG_MASK) as u8,
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0xf438 | 0xf478 | 0xf4b8 | 0xf4f8 => {
				return DecodedOperation::new_simple(
					Instruction::Cpusha,
					(insn & REG_MASK) as u8,
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0x4880 | 0x48c0 => {
				return DecodedOperation::new_simple_sized(
					Instruction::Ext,
					(insn & REG_MASK) as u8,
					0,
					// Decode whether this is a i8 or i16 we're sign extending (to i16 and i32 respectively)
					if (insn & 0x0040) == 0 {
						1
					} else {
						2
					},
				);
			},
			0x49c0 => return DecodedOperation::new_simple(Instruction::Extb, (insn & REG_MASK) as u8, 0),
			0xf248 => {
				return DecodedOperation::new_simple_with_trailing(
					Instruction::Fdbcc,
					0,
					(insn & REG_MASK) as u8,
					4, // 16-bit instruction continuation + 16-bit displacement follows
				);
			},
			0xf278 => {
				let op_mode = (insn & REG_MASK) as u8;
				if op_mode == 2 || op_mode == 3 || op_mode == 4 {
					return DecodedOperation {
						operation: Instruction::Ftrapcc,
						rx: 0,
						ry: 0,
						flags: OperationFlags::none(),
						operation_size: 0,
						op_mode,
						mode: 0,
						trailing_bytes: if op_mode == 2 {
							2 // Instruction followed by 1 operand u16
						} else if op_mode == 3 {
							4 // Instruction followed by 2 operand u16's
						} else {
							0 // Instruction followed by no operand u16's
						} + 2, // 16-bit conditionial predicate (5 bits used) follows
					};
				}
			},
			0x4e50 => {
				return DecodedOperation::new_simple_with_trailing(
					Instruction::Link,
					(insn & REG_MASK) as u8,
					0,
					2, // 16-bit displayment follows
				);
			},
			0x4808 => {
				return DecodedOperation::new_simple_with_trailing(
					Instruction::Link,
					(insn & REG_MASK) as u8,
					0,
					4, // 32-bit displayment follows
				);
			},
			0xf620 => {
				return DecodedOperation {
					operation: Instruction::Move16,
					rx: (insn & REG_MASK) as u8,
					ry: 0,
					flags: OperationFlags::Postincrement,
					operation_size: 0,
					op_mode: 0,
					mode: 0,
					trailing_bytes: 2, // 16-bit instruction continuation follows, containing Ay
				};
			},
			0xf600 | 0xf608 | 0xf610 | 0xf618 => {
				return DecodedOperation {
					operation: Instruction::Move16,
					rx: 0,
					ry: (insn & REG_MASK) as u8,
					flags: OperationFlags::none(),
					operation_size: 0,
					// Extract out the operation mode
					op_mode: ((insn & 0x0018) >> 3) as u8,
					mode: 0,
					trailing_bytes: 4, // 32-bit absolute address follows
				};
			},
			0x4e60 => {
				// MOVE to USP
				return DecodedOperation::new_simple(
					Instruction::Move,
					(insn & REG_MASK) as u8,
					10, // 10 is a special register number (not otherwise valid) indicating USP
				);
			},
			0x4e68 => {
				// MOVE from USP
				return DecodedOperation::new_simple(
					Instruction::Move,
					10, // 10 is a special register number (not otherwise valid) indicating USP
					(insn & REG_MASK) as u8,
				);
			},
			0xf048 => {
				return DecodedOperation::new_simple_with_trailing(
					Instruction::Pdbcc,
					0,
					(insn & REG_MASK) as u8,
					4, // 16-bit instruction continuation + 16-bit displacement follows
				);
			},
			0xf500 => return DecodedOperation::new_simple(Instruction::Pflushn, (insn & REG_MASK) as u8, 0),
			0xf508 => return DecodedOperation::new_simple(Instruction::Pflush, (insn & REG_MASK) as u8, 0),
			0xf510 => return DecodedOperation::new_simple(Instruction::Pflushan, (insn & REG_MASK) as u8, 0),
			0xf518 => return DecodedOperation::new_simple(Instruction::Pflusha, (insn & REG_MASK) as u8, 0),
			0xf548 | 0xf568 => {
				return DecodedOperation::new_simple_with_op_mode(
					Instruction::Ptest,
					(insn & REG_MASK) as u8,
					0,
					((insn & 0x0020) >> 5) as u8, // Extract read vs write
				);
			},
			0xf078 => {
				let op_mode = (insn & REG_MASK) as u8;
				if op_mode == 2 || op_mode == 3 || op_mode == 4 {
					return DecodedOperation {
						operation: Instruction::Ptrapcc,
						rx: 0,
						ry: 0,
						flags: OperationFlags::none(),
						operation_size: 0,
						op_mode,
						mode: 0,
						trailing_bytes: if op_mode == 2 {
							2 // Instruction followed by 1 operand u16
						} else if op_mode == 3 {
							4 // Instruction followed by 2 operand u16's
						} else {
							0 // Instruction followed by no operand u16's
						} + 2, // 16-bit coprocessor condition follows
					};
				}
			},
			0x06c0 | 0x06c8 => {
				return DecodedOperation::new_simple_with_op_mode(
					Instruction::Rtm,
					0,
					(insn & REG_MASK) as u8,
					// Extract the data-or-address bit for what flavour the register in ry is
					((insn & 0x0008) >> 3) as u8,
				);
			},
			0x4840 => return DecodedOperation::new_simple(Instruction::Swap, (insn & REG_MASK) as u8, 0),
			0x4e40 | 0x4e48 => return DecodedOperation::new_simple(Instruction::Trap, (insn & 0x000f) as u8, 0),
			0x4e58 => return DecodedOperation::new_simple(Instruction::Unlk, (insn & REG_MASK) as u8, 0),
			_ => {},
		};

		// Decode instructions that specify an 8-bit displacement
		match insn & INSN_MASK_DISPLACEMENT {
			0x6200 | 0x6300 | 0x6400 | 0x6500 | 0x6600 | 0x6700 | 0x6800 | 0x6900 | 0x6a00 | 0x6b00 | 0x6c00 |
			0x6d00 | 0x6e00 | 0x6f00 => {
				return DecodedOperation::new_with_displacement(
					Instruction::Bcc,
					(insn & DISPLACEMENT_MASK) as u8,
					((insn & CONDITION_MASK) >> CONDITION_SHIFT) as u8,
				);
			},
			0x6000 => {
				return DecodedOperation::new_with_displacement(Instruction::Bra, (insn & DISPLACEMENT_MASK) as u8, 0);
			},
			0x6100 => {
				return DecodedOperation::new_with_displacement(Instruction::Bsr, (insn & DISPLACEMENT_MASK) as u8, 0);
			},
			_ => {},
		};

		// Decode move - special case
		match insn & INSN_MASK_SIZE_ONLY {
			0x1000 | 0x2000 | 0x3000 => {
				// Extract out the effective addressing mode for the source
				let src_ea_mode = ((insn & EA_MODE_MASK) >> EA_MODE_SHIFT) as u8;
				let src_ea_reg = (insn & REG_MASK) as u8;
				// Extract out the effective addressing mode for the destination
				let dst_ea_mode = ((insn & 0x01c0) >> 6) as u8;
				let dst_ea_reg = ((insn >> REG_X_SHIFT) & REG_MASK) as u8;

				if
				// MOVE is allowed all valid modes for the source
				!(src_ea_mode == 7 && src_ea_reg > 4) &&
					// MOVE is not allowed with a destination address register
					dst_ea_mode != 1 &&
					// MOVE is not allowed with `#<data>` mode or PC-rel destination data register usage,
					// only u16 and u32 indirect mode 7
					!(dst_ea_mode == 7 && !(dst_ea_reg == 0 || dst_ea_reg == 1))
				{
					return DecodedOperation {
						operation: Instruction::Move,
						rx: dst_ea_reg,
						ry: src_ea_reg,
						flags: OperationFlags::none(),
						// Extract out whether we're to do a u8, u16 or u32 move
						operation_size: {
							let size = (insn & 0x3000) >> 12;
							if size == 1 {
								1 // u8 move
							} else if size == 3 {
								2 // u16 move
							} else {
								4 // u32 move
							}
						},
						op_mode: 0,
						// Extract out both destination and source mode bits
						mode: ((insn & 0x01f8) >> 3) as u8,
						trailing_bytes: 0,
					};
				}
			},
			_ => {},
		}

		// Decode moveq - special case
		if (insn & 0xf100) == 0x7000 {
			return DecodedOperation::new_simple(
				Instruction::Moveq,
				((insn >> REG_X_SHIFT) & REG_MASK) as u8,
				(insn & DISPLACEMENT_MASK) as u8,
			);
		}

		// Decode instructions that use the `insn Ry, Rx` basic form
		match insn & INSN_MASK_SIMPLE_REGS {
			0xc100 | 0xc108 => {
				return DecodedOperation::new_simple_flags(
					Instruction::Abcd,
					((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					(insn & REG_MASK) as u8,
					if (insn & RM_MASK) != 0 {
						OperationFlags::MemoryNotRegister
					} else {
						OperationFlags::none()
					},
				);
			},
			0xd100 | 0xd108 | 0xd140 | 0xd148 | 0xd180 | 0xd188 => {
				return DecodedOperation::new_simple_flags_sized(
					Instruction::Addx,
					((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					(insn & REG_MASK) as u8,
					if (insn & RM_MASK) != 0 {
						OperationFlags::MemoryNotRegister
					} else {
						OperationFlags::none()
					},
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0xe000 | 0xe020 | 0xe040 | 0xe060 | 0xe080 | 0xe0a0 => {
				return DecodedOperation::new_simple_flags_sized(
					Instruction::Asr,
					((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					(insn & REG_MASK) as u8,
					if (insn & IR_MASK) == 0 {
						OperationFlags::ImmediateNotRegister
					} else {
						OperationFlags::none()
					},
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0xe100 | 0xe120 | 0xe140 | 0xe160 | 0xe180 | 0xe1a0 => {
				return DecodedOperation::new_simple_flags_sized(
					Instruction::Asl,
					((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					(insn & REG_MASK) as u8,
					if (insn & IR_MASK) == 0 {
						OperationFlags::ImmediateNotRegister
					} else {
						OperationFlags::none()
					},
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0xb108 | 0xb148 | 0xb188 => {
				return DecodedOperation::new_simple_sized(
					Instruction::Cmpm,
					((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					(insn & REG_MASK) as u8,
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0x50c8 | 0x51c8 => {
				return DecodedOperation {
					operation: Instruction::Dbcc,
					rx: 0,
					ry: (insn & REG_MASK) as u8,
					flags: OperationFlags::none(),
					operation_size: 0,
					op_mode: ((insn & CONDITION_MASK) >> CONDITION_SHIFT) as u8,
					mode: 0,
					trailing_bytes: 2, // 16-bit displacement follows
				};
			},
			0xc140 | 0xc148 | 0xc188 => {
				return DecodedOperation::new_simple_with_op_mode(
					Instruction::Exg,
					((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					(insn & REG_MASK) as u8,
					// Extract out the operating mode
					((insn & 0x00f8) >> 3) as u8,
				);
			},
			0xe008 | 0xe028 | 0xe048 | 0xe068 | 0xe088 | 0xe0a8 => {
				return DecodedOperation::new_simple_flags_sized(
					Instruction::Lsr,
					((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					(insn & REG_MASK) as u8,
					if (insn & IR_MASK) == 0 {
						OperationFlags::ImmediateNotRegister
					} else {
						OperationFlags::none()
					},
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0xe108 | 0xe128 | 0xe148 | 0xe168 | 0xe188 | 0xe1a8 => {
				return DecodedOperation::new_simple_flags_sized(
					Instruction::Lsl,
					((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					(insn & REG_MASK) as u8,
					if (insn & IR_MASK) == 0 {
						OperationFlags::ImmediateNotRegister
					} else {
						OperationFlags::none()
					},
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0x0108 | 0x0148 | 0x0188 | 0x01c8 => {
				return DecodedOperation {
					operation: Instruction::Movep,
					rx: ((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					ry: (insn & REG_MASK) as u8,
					flags: OperationFlags::MemoryNotRegister,
					// Extract whether we're working with a u16 or a u32
					operation_size: if (insn & 0x0040) == 0 {
						2
					} else {
						4
					},
					// Extract the operation direction information
					op_mode: ((insn & 0x0080) >> 7) as u8,
					mode: 0,
					trailing_bytes: 2, // 16-bit displacement follows
				};
			},
			0x8140 | 0x8148 => {
				return DecodedOperation::new_simple_flags_with_trailing(
					Instruction::Pack,
					((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					(insn & REG_MASK) as u8,
					if (insn & RM_MASK) != 0 {
						OperationFlags::MemoryNotRegister
					} else {
						OperationFlags::none()
					},
					2, // 16-bit adjustment extension follows
				);
			},
			0xe018 | 0xe038 | 0xe058 | 0xe078 | 0xe098 | 0xe0b8 => {
				return DecodedOperation::new_simple_flags_sized(
					Instruction::Ror,
					((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					(insn & REG_MASK) as u8,
					if (insn & IR_MASK) == 0 {
						OperationFlags::ImmediateNotRegister
					} else {
						OperationFlags::none()
					},
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0xe118 | 0xe138 | 0xe158 | 0xe178 | 0xe198 | 0xe1b8 => {
				return DecodedOperation::new_simple_flags_sized(
					Instruction::Rol,
					((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					(insn & REG_MASK) as u8,
					if (insn & IR_MASK) == 0 {
						OperationFlags::ImmediateNotRegister
					} else {
						OperationFlags::none()
					},
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0xe010 | 0xe030 | 0xe050 | 0xe070 | 0xe090 | 0xe0b0 => {
				return DecodedOperation::new_simple_flags_sized(
					Instruction::Roxr,
					((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					(insn & REG_MASK) as u8,
					if (insn & IR_MASK) == 0 {
						OperationFlags::ImmediateNotRegister
					} else {
						OperationFlags::none()
					},
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0xe110 | 0xe130 | 0xe150 | 0xe170 | 0xe190 | 0xe1b0 => {
				return DecodedOperation::new_simple_flags_sized(
					Instruction::Roxl,
					((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					(insn & REG_MASK) as u8,
					if (insn & IR_MASK) == 0 {
						OperationFlags::ImmediateNotRegister
					} else {
						OperationFlags::none()
					},
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0x8100 | 0x8108 => {
				return DecodedOperation::new_simple_flags(
					Instruction::Sbcd,
					((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					(insn & REG_MASK) as u8,
					if (insn & RM_MASK) != 0 {
						OperationFlags::MemoryNotRegister
					} else {
						OperationFlags::none()
					},
				);
			},
			0x9100 | 0x9108 | 0x9140 | 0x9148 | 0x9180 | 0x9188 => {
				return DecodedOperation::new_simple_flags_sized(
					Instruction::Subx,
					((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					(insn & REG_MASK) as u8,
					if (insn & RM_MASK) != 0 {
						OperationFlags::MemoryNotRegister
					} else {
						OperationFlags::none()
					},
					((insn & SIZE_MASK) >> SIZE_SHIFT) as u8,
				);
			},
			0x50f8 | 0x51f8 => {
				let op_mode = (insn & REG_MASK) as u8;
				// Only 3 of the opmode combinations are valid for this instruction
				if op_mode == 2 || op_mode == 3 || op_mode == 4 {
					return DecodedOperation {
						operation: Instruction::Trapcc,
						rx: 0,
						ry: 0,
						flags: OperationFlags::none(),
						operation_size: 0,
						// Extract the operation condition code
						op_mode: ((insn & 0x0f00) >> 8) as u8,
						mode: 0,
						trailing_bytes: if op_mode == 2 {
							2 // u16 operand follows
						} else if op_mode == 3 {
							4 // u32 operand follows
						} else {
							0 // No operand follows
						},
					};
				}
			},
			0x8180 | 0x8188 => {
				return DecodedOperation::new_simple_flags_with_trailing(
					Instruction::Unpk,
					((insn >> REG_X_SHIFT) & REG_MASK) as u8,
					(insn & REG_MASK) as u8,
					if (insn & RM_MASK) != 0 {
						OperationFlags::MemoryNotRegister
					} else {
						OperationFlags::none()
					},
					2, // 16-bit adjustment extension follows
				);
			},
			_ => {},
		};

		// Decode instructions that have exact matches
		match insn {
			0x023c => {
				return DecodedOperation::new_sized_with_trailing(
					Instruction::Andi,
					0,
					8, // 8 is a special register number (not otherwise valid) indicating CCR.
					1,
					2, // 16-bit immediate follows (8 bits used)
				);
			},
			0x027c => {
				return DecodedOperation::new_sized_with_trailing(
					Instruction::Andi,
					0,
					9, // 9 is a special register number (not otherwise valid) indicating SR.
					1,
					2, // 16-bit immediate follows
				);
			},
			0x0cfc | 0x0efc => {
				return DecodedOperation::new_sized_with_trailing(
					Instruction::Cas2,
					0,
					0,
					if (insn & 0x0200) == 0 {
						2
					} else {
						4
					},
					4, // 32-bit Dc1:Dc2, Du1:Du2, (Rn1):(Rn2) follows
				);
			},
			0x0a3c => {
				return DecodedOperation::new_sized_with_trailing(
					Instruction::Eori,
					0,
					8, // 8 is a special register number (not otherwise valid) indicating CCR.
					1,
					2, // 16-bit immediate follows (8 bits used)
				);
			},
			0x0a7c => {
				return DecodedOperation::new_sized_with_trailing(
					Instruction::Eori,
					0,
					9, // 9 is a special register number (not otherwise valid) indicating SR.
					1,
					2, // 16-bit immediate follows
				);
			},
			0x4afc => return DecodedOperation::new(Instruction::Illegal),
			0x4e7a | 0x4e7b => {
				return DecodedOperation::new_simple_with_op_mode(
					Instruction::Movec,
					0,
					0,
					// Extract out the transfer direction
					(insn & 0x0001) as u8,
				);
			},
			0x4e71 => return DecodedOperation::new(Instruction::Nop),
			0x003c => {
				return DecodedOperation::new_sized_with_trailing(
					Instruction::Ori,
					0,
					8, // 8 is a special register number (not otherwise valid) indicating CCR.
					1,
					2, // 16-bit immediate follows (8 bits used)
				);
			},
			0x007c => {
				return DecodedOperation::new_sized_with_trailing(
					Instruction::Ori,
					0,
					9, // 9 is a special register number (not otherwise valid) indicating SR.
					1,
					2, // 16-bit immediate follows
				);
			},
			0x4e70 => return DecodedOperation::new(Instruction::Reset),
			0x4e74 => {
				return DecodedOperation::new_simple_with_trailing(
					Instruction::Rtd,
					0,
					0,
					2, // 16-bit displacement follows
				);
			},
			0x4e73 => return DecodedOperation::new(Instruction::Rte),
			0x4e77 => return DecodedOperation::new(Instruction::Rtr),
			0x4e75 => return DecodedOperation::new(Instruction::Rts),
			0x4e72 => {
				return DecodedOperation::new_simple_with_trailing(
					Instruction::Stop,
					0,
					0,
					2, // 16-bit SR value follows
				);
			},
			0x4e76 => return DecodedOperation::new(Instruction::Trapv),
			_ => {},
		};
		DecodedOperation::default()
	}
}

impl DecodedOperation
{
	pub fn display_at(&self, program_counter: u32)
	{
		console::debug!("{program_counter:06x}: {self}");
	}
}

impl Display for DecodedOperation
{
	fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result
	{
		match self.operation {
			Instruction::Add => {
				write!(fmt, "add.{} ", operand_size(self.unpack_size()))?;
				if self.op_mode != 0 {
					write!(fmt, "d{}, ", self.rx)?;
					display_ea(fmt, self.mode, self.ry)?;
				} else {
					display_ea(fmt, self.mode, self.ry)?;
					write!(fmt, ", d{}", self.rx)?;
				}
			},
			Instruction::Adda => {
				write!(fmt, "adda.{} ", operand_size(self.operation_size as usize))?;
				display_ea(fmt, self.mode, self.ry)?;
				write!(fmt, ", a{}", self.rx)?;
			},
			Instruction::Addi => {
				write!(fmt, "addi.{} #<val>, ", operand_size(self.operation_size as usize))?;
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Addq => {
				write!(
					fmt,
					"addq.{} #{}, ",
					operand_size(self.operation_size as usize),
					unpack_quick(self.rx)
				)?;
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Addx => {
				let mode = decode_mem_not_reg(self.flags);
				write!(fmt, "addx.{} ", operand_size(self.unpack_size()))?;
				display_ea(fmt, mode, self.ry)?;
				write!(fmt, ", ")?;
				display_ea(fmt, mode, self.rx)?;
			},
			Instruction::Andi => {
				if self.ry == 8 {
					write!(fmt, "andi #<val>, ccr")?;
				} else if self.ry == 9 {
					write!(fmt, "andi #<val>, sr")?;
				} else {
					write!(fmt, "andi.{} #<val>, ", operand_size(self.operation_size as usize))?;
					display_ea(fmt, self.mode, self.ry)?;
				}
			},
			Instruction::Asl => {
				write!(fmt, "asl.{} ", operand_size(self.unpack_size()))?;
				if self.flags.contains(OperationFlags::ImmediateNotRegister) {
					write!(fmt, "#{}, d{}", unpack_quick(self.rx), self.ry)?;
				} else if self.flags.contains(OperationFlags::MemoryNotRegister) {
					display_ea(fmt, self.mode, self.ry)?;
				} else {
					write!(fmt, "d{}, d{}", self.rx, self.ry)?;
				}
			},
			Instruction::Asr => {
				write!(fmt, "asr.{} ", operand_size(self.unpack_size()))?;
				if self.flags.contains(OperationFlags::ImmediateNotRegister) {
					write!(fmt, "#{}, d{}", unpack_quick(self.rx), self.ry)?;
				} else if self.flags.contains(OperationFlags::MemoryNotRegister) {
					display_ea(fmt, self.mode, self.ry)?;
				} else {
					write!(fmt, "d{}, d{}", self.rx, self.ry)?;
				}
			},
			Instruction::Bcc => {
				write!(fmt, "b{} ", condition(self.op_mode))?;
				display_displacement(fmt, self.rx)?;
			},
			Instruction::Bclr => {
				write!(fmt, "bclr ")?;
				if self.flags.contains(OperationFlags::ImmediateNotRegister) {
					write!(fmt, "#<val>, ")?;
				} else {
					write!(fmt, "d{}, ", self.rx)?;
				}
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Bra => {
				write!(fmt, "bra ")?;
				display_displacement(fmt, self.rx)?;
			},
			Instruction::Bset => {
				write!(fmt, "bset ")?;
				if self.flags.contains(OperationFlags::ImmediateNotRegister) {
					write!(fmt, "#<val>, ")?;
				} else {
					write!(fmt, "d{}, ", self.rx)?;
				}
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Bsr => {
				write!(fmt, "bsr ")?;
				display_displacement(fmt, self.rx)?;
			},
			Instruction::Btst => {
				write!(fmt, "btst ")?;
				if self.flags.contains(OperationFlags::ImmediateNotRegister) {
					write!(fmt, "#<val>, ")?;
				} else {
					write!(fmt, "d{}, ", self.rx)?;
				}
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Cinva => write!(fmt, "cinva {}", cache_name(self.ry))?,
			Instruction::Cinvl => {
				write!(fmt, "cinvl {}, ", cache_name(self.ry))?;
				display_ea(fmt, 2, self.rx)?;
			},
			Instruction::Cinvp => {
				write!(fmt, "cinvp {}, ", cache_name(self.ry))?;
				display_ea(fmt, 2, self.rx)?;
			},
			Instruction::Clr => {
				write!(fmt, "clr.{} ", operand_size(self.unpack_size()))?;
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Cmp => {
				write!(fmt, "cmp.{} ", operand_size(self.unpack_size()))?;
				display_ea(fmt, self.mode, self.ry)?;
				write!(fmt, ", d{}", self.rx)?;
			},
			Instruction::Cmpa => {
				write!(fmt, "cmpa.{} ", operand_size(self.unpack_size()))?;
				display_ea(fmt, self.mode, self.ry)?;
				write!(fmt, ", ")?;
				display_ea(fmt, 1, self.rx)?;
			},
			Instruction::Cmpi => {
				write!(fmt, "cmpi.{} #<val>, ", operand_size(self.unpack_size()))?;
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Cpusha => write!(fmt, "cpusha {}", cache_name(self.ry))?,
			Instruction::Cpushl => {
				write!(fmt, "cpushl {}, ", cache_name(self.ry))?;
				display_ea(fmt, 2, self.rx)?;
			},
			Instruction::Cpushp => {
				write!(fmt, "cpushp {}, ", cache_name(self.ry))?;
				display_ea(fmt, 2, self.rx)?;
			},
			Instruction::Dbcc => write!(fmt, "db{} d{}, disp16", condition(self.op_mode), self.ry)?,
			Instruction::Divs => {
				write!(fmt, "divs.w ")?;
				display_ea(fmt, self.mode, self.ry)?;
				write!(fmt, ", d{}", self.rx)?;
			},
			Instruction::Divu => {
				write!(fmt, "divu.w ")?;
				display_ea(fmt, self.mode, self.ry)?;
				write!(fmt, ", d{}", self.rx)?;
			},
			Instruction::Eor => {
				write!(fmt, "eor.{} d{}, ", operand_size(self.unpack_size()), self.rx)?;
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Eori => {
				write!(fmt, "eori.{} #<val>, ", operand_size(self.unpack_size()))?;
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Ext => write!(fmt, "ext.{} d{}", operand_size(self.operation_size as usize * 2), self.rx)?,
			Instruction::Extb => write!(fmt, "extb.l d{}", self.rx)?,
			Instruction::Illegal => write!(fmt, "illegal")?,
			Instruction::Jmp => {
				write!(fmt, "jmp ")?;
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Jsr => {
				write!(fmt, "jsr ")?;
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Lea => {
				write!(fmt, "lea.l ")?;
				display_ea(fmt, self.mode, self.ry)?;
				write!(fmt, ", ")?;
				display_ea(fmt, 1, self.rx)?;
			},
			Instruction::Link => {
				write!(fmt, "link.{} ", operand_size(self.trailing_bytes as usize))?;
				display_ea(fmt, 1, self.rx)?;
				write!(fmt, ", #<disp{}>", self.trailing_bytes * 8)?;
			},
			Instruction::Lsl => {
				write!(fmt, "lsl.{} ", operand_size(self.unpack_size()))?;
				if self.flags.contains(OperationFlags::ImmediateNotRegister) {
					write!(fmt, "#{}, d{}", unpack_quick(self.rx), self.ry)?;
				} else if self.flags.contains(OperationFlags::MemoryNotRegister) {
					display_ea(fmt, self.mode, self.ry)?;
				} else {
					write!(fmt, "d{}, d{}", self.rx, self.ry)?;
				}
			},
			Instruction::Lsr => {
				write!(fmt, "lsr.{} ", operand_size(self.unpack_size()))?;
				if self.flags.contains(OperationFlags::ImmediateNotRegister) {
					write!(fmt, "#{}, d{}", unpack_quick(self.rx), self.ry)?;
				} else if self.flags.contains(OperationFlags::MemoryNotRegister) {
					display_ea(fmt, self.mode, self.ry)?;
				} else {
					write!(fmt, "d{}, d{}", self.rx, self.ry)?;
				}
			},
			Instruction::Move => display_move(fmt, self)?,
			Instruction::Movea => {
				write!(fmt, "movea.{} ", operand_size(self.operation_size as usize))?;
				display_ea(fmt, self.mode, self.ry)?;
				write!(fmt, ", ")?;
				display_ea(fmt, 1, self.rx)?;
			},
			Instruction::Movem => {
				write!(fmt, "movem.{} ", operand_size(self.operation_size as usize))?;
				if self.op_mode != 0 {
					display_ea(fmt, self.mode, self.ry)?;
					write!(fmt, ", regs")?;
				} else {
					write!(fmt, "regs, ")?;
					display_ea(fmt, self.mode, self.ry)?;
				}
			},
			Instruction::Movep => {
				write!(fmt, "movep.{} ", operand_size(self.operation_size as usize))?;
				if self.op_mode != 0 {
					write!(fmt, "d{}, ", self.rx)?;
					display_ea(fmt, 5, self.ry)?;
				} else {
					display_ea(fmt, 5, self.ry)?;
					write!(fmt, ", d{}", self.rx)?;
				}
			},
			Instruction::Moveq => write!(fmt, "moveq #{}, d{}", self.ry, self.rx)?,
			Instruction::Muls => {
				write!(fmt, "muls.w ")?;
				display_ea(fmt, self.mode, self.ry)?;
				write!(fmt, ", d{}", self.rx)?;
			},
			Instruction::Mulu => {
				write!(fmt, "mulu.w ")?;
				display_ea(fmt, self.mode, self.ry)?;
				write!(fmt, ", d{}", self.rx)?;
			},
			Instruction::Neg => {
				write!(fmt, "neg.{} ", operand_size(self.unpack_size()))?;
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Nop => write!(fmt, "nop")?,
			Instruction::Or => {
				write!(fmt, "or.{} ", operand_size(self.unpack_size()))?;
				if self.op_mode != 0 {
					write!(fmt, "d{}, ", self.rx)?;
					display_ea(fmt, self.mode, self.ry)?;
				} else {
					display_ea(fmt, self.mode, self.ry)?;
					write!(fmt, ", d{}", self.rx)?;
				}
			},
			Instruction::Ori => {
				write!(fmt, "ori.{} #<val>, ", operand_size(self.unpack_size()))?;
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Rte => write!(fmt, "rte")?,
			Instruction::Rts => write!(fmt, "rts")?,
			Instruction::Scc => {
				write!(fmt, "s{} ", condition(self.op_mode))?;
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Sub => {
				write!(fmt, "sub.{} ", operand_size(self.unpack_size()))?;
				if self.op_mode != 0 {
					write!(fmt, "d{}, ", self.rx)?;
					display_ea(fmt, self.mode, self.ry)?;
				} else {
					display_ea(fmt, self.mode, self.ry)?;
					write!(fmt, ", d{}", self.rx)?;
				}
			},
			Instruction::Suba => {
				write!(fmt, "suba.{} ", operand_size(self.operation_size as usize))?;
				display_ea(fmt, self.mode, self.ry)?;
				write!(fmt, ", ")?;
				display_ea(fmt, 1, self.rx)?;
			},
			Instruction::Subi => {
				write!(fmt, "subi.{} #<val>, ", operand_size(self.unpack_size()))?;
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Subq => {
				write!(fmt, "subq.{} #{}, ", operand_size(self.unpack_size()), unpack_quick(self.rx))?;
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Swap => write!(fmt, "swap d{}", self.rx)?,
			Instruction::Trap => write!(fmt, "trap #{}", self.rx)?,
			Instruction::Tst => {
				write!(fmt, "tst.{} ", operand_size(self.unpack_size()))?;
				display_ea(fmt, self.mode, self.ry)?;
			},
			Instruction::Unlk => {
				write!(fmt, "unlk ")?;
				display_ea(fmt, 1, self.rx)?;
			},
			_ => write!(fmt, "XXX: fixme {:?}", self.operation)?,
		}
		Ok(())
	}
}

fn display_ea(fmt: &mut fmt::Formatter<'_>, mode: u8, reg: u8) -> fmt::Result
{
	let addr_reg = |fmt: &mut fmt::Formatter<'_>| {
		if reg == 7 {
			write!(fmt, "sp")
		} else {
			write!(fmt, "a{reg}")
		}
	};

	match mode {
		0 => write!(fmt, "d{reg}"),
		1 => addr_reg(fmt),
		2 => {
			write!(fmt, "(")?;
			addr_reg(fmt)?;
			write!(fmt, ")")
		},
		3 => {
			write!(fmt, "(")?;
			addr_reg(fmt)?;
			write!(fmt, ")+")
		},
		4 => {
			write!(fmt, "-(")?;
			addr_reg(fmt)?;
			write!(fmt, ")")
		},
		5 => {
			write!(fmt, "disp16(")?;
			addr_reg(fmt)?;
			write!(fmt, ")")
		},
		6 => {
			write!(fmt, "disp8(")?;
			addr_reg(fmt)?;
			write!(fmt, ", idx)")
		},
		7 => match reg {
			0 => write!(fmt, "(addr16).w"),
			1 => write!(fmt, "(addr32).l"),
			2 => write!(fmt, "disp16(pc)"),
			3 => write!(fmt, "disp8(pc, idx).w"),
			4 => write!(fmt, "#<val>"),
			_ => unreachable!(),
		},
		_ => unreachable!(),
	}
}

fn cache_name(cache: u8) -> &'static str
{
	match cache {
		1 => "dc",
		2 => "ic",
		3 => "bc",
		_ => "nc",
	}
}

fn condition(condition: u8) -> &'static str
{
	match condition {
		0x0 => "t",
		0x1 => "f",
		0x2 => "hi",
		0x3 => "ls",
		0x4 => "cc",
		0x5 => "cs",
		0x6 => "ne",
		0x7 => "eq",
		0x8 => "vc",
		0x9 => "vs",
		0xa => "pl",
		0xb => "mi",
		0xc => "ge",
		0xd => "lt",
		0xe => "gt",
		0xf => "le",
		_ => unreachable!(),
	}
}

fn display_displacement(fmt: &mut fmt::Formatter<'_>, displacement: u8) -> fmt::Result
{
	if displacement == 0x00 {
		write!(fmt, "disp16")
	} else if displacement == 0xff {
		write!(fmt, "disp32")
	} else {
		write!(fmt, "${}", displacement as i8)
	}
}

fn operand_size(size: usize) -> char
{
	if size == 1 {
		'b'
	} else if size == 2 {
		'w'
	} else {
		'l'
	}
}

fn unpack_quick(value: u8) -> u8
{
	if value == 0 {
		8
	} else {
		value
	}
}

fn decode_mem_not_reg(flags: OperationFlags) -> u8
{
	if flags.contains(OperationFlags::MemoryNotRegister) {
		4
	} else {
		0
	}
}

fn display_move_special_ccr(fmt: &mut fmt::Formatter<'_>, insn: &DecodedOperation) -> fmt::Result
{
	if insn.rx == 8 {
		write!(fmt, "move ccr, ")?;
		display_ea(fmt, insn.mode, insn.ry)
	} else {
		write!(fmt, "move ")?;
		display_ea(fmt, insn.mode, insn.rx)?;
		write!(fmt, ", ccr")
	}
}

fn display_move_special_sr(fmt: &mut fmt::Formatter<'_>, insn: &DecodedOperation) -> fmt::Result
{
	if insn.rx == 9 {
		write!(fmt, "move sr, ")?;
		display_ea(fmt, insn.mode, insn.ry)
	} else {
		write!(fmt, "move ")?;
		display_ea(fmt, insn.mode, insn.rx)?;
		write!(fmt, ", sr")
	}
}

fn display_move_special_usp(fmt: &mut fmt::Formatter<'_>, insn: &DecodedOperation) -> fmt::Result
{
	if insn.rx == 10 {
		write!(fmt, "move usp, ")?;
		display_ea(fmt, insn.mode, insn.ry)
	} else {
		write!(fmt, "move ")?;
		display_ea(fmt, insn.mode, insn.rx)?;
		write!(fmt, ", usp")
	}
}

fn display_move(fmt: &mut fmt::Formatter<'_>, insn: &DecodedOperation) -> fmt::Result
{
	match u8::max(insn.rx, insn.ry) {
		8 => display_move_special_ccr(fmt, insn),
		9 => display_move_special_sr(fmt, insn),
		10 => display_move_special_usp(fmt, insn),
		_ => {
			write!(fmt, "move.{} ", operand_size(insn.operation_size as usize))?;
			display_ea(fmt, insn.mode & 0x07, insn.ry)?;
			write!(fmt, ", ")?;
			display_ea(fmt, (insn.mode & 0x38) >> 3, insn.rx)
		},
	}
}
