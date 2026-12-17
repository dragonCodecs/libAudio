// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use bitmask_enum::bitmask;

use super::{Effect, EffectMod, EffectS3m, ModuleFile, ModuleType, Pattern};
use crate::FileInfo;

pub trait LoopScanner
{
	fn loop_scan_patterns(&mut self, info: &mut FileInfo);
}

struct ScanState<'a>
{
	// Type of the module being scanned (MOD, STM, S3M, IT, etc)
	module_type: ModuleType,
	// Tracking for the states of each pattern
	patterns: Box<[PatternState]>,
	// Tracking for the states of the playback channels
	channels: Box<[ChannelState]>,
	// Slice representing the pattern data to be used
	pattern_data: &'a mut [Option<Pattern>],
	// Slice representing the order list to be used
	orders: &'a [u8],
	// Track how many samples have been produced to this point in the tune - used to calcualte song length
	samples_produced: u64,
	// Current play speed tracking
	speed: u8,
	tempo: u8,
	// Tracking for the mix frequency being used to get accurate samples tracking
	sample_rate: u32,
	samples_per_tick: u32,
	// Tick and delay tracking
	tick_count: u32,
	pattern_delay: u8,
	frame_delay: u8,
	// Pattern and order tracking
	next_order: u16,
	current_order: u16,
	current_pattern: u16,
	// Row tracking
	next_row: u16,
	current_row: u16,
	rows_in_pattern: u16,
}

#[derive(Default)]
struct PatternState
{
	rows: Option<Box<[RowState]>>,
}

#[bitmask(u8)]
enum RowState
{
	Visited = 0x01,
	PatternLooped = 0x02,
	NavJump = 0x04,
}

#[derive(Default)]
struct ChannelState
{
	// Pattern loop tracking
	pattern_loop_count: u8,
	pattern_loop_start: u16,
}

impl LoopScanner for ModuleFile<'_>
{
	fn loop_scan_patterns(&mut self, info: &mut FileInfo)
	{
		// State tracker for the scan
		let mut state = ScanState {
			module_type: self.module_type,
			patterns: Vec::from_iter((0..self.patterns.len()).map(|_| PatternState::default())).into_boxed_slice(),
			channels: Vec::from_iter((0..self.header.channels).map(|_| ChannelState::default())).into_boxed_slice(),
			pattern_data: &mut self.patterns,
			orders: &self.header.orders,
			samples_produced: 0,
			speed: self.header.initial_speed,
			tempo: self.header.initial_tempo,
			sample_rate: info.sample_rate,
			samples_per_tick: 0,
			tick_count: self.header.initial_speed as u32,
			pattern_delay: 0,
			frame_delay: 0,
			next_order: 0,
			current_order: 0,
			current_pattern: 0,
			next_row: 0,
			current_row: 0,
			rows_in_pattern: 0,
		};
		state.update_samples_per_tick();
		state.scan();
		// Extract the final number of samples produced and stuff it into the info, converting to seconds
		let time_seconds = state.samples_produced / info.sample_rate as u64;
		let time_remainder = !state.samples_produced.is_multiple_of(info.sample_rate as u64);
		info.total_time = time_seconds + time_remainder as u64;
	}
}

impl ScanState<'_>
{
	pub fn scan(&mut self)
	{
		// Work our way through the tune, starting at the first pattern specified by the order list
		while self.tick() && self.tempo != 0 {
			// Process any effects the current row causes to fire that we care about
			self.process_effects();
			// Now make sure to update the sampling info
			self.update_samples_per_tick();
			self.samples_produced += self.samples_per_tick as u64;
		}
	}

	fn update_samples_per_tick(&mut self)
	{
		self.samples_per_tick = (self.sample_rate * 640) / ((self.tempo as u32) << 8);
	}

	fn tick(&mut self) -> bool
	{
		self.tick_count += 1;
		// If this tick will push us onto the next row
		if self.tick_count >= (self.speed as u32 * (self.pattern_delay as u32 + 1)) + self.frame_delay as u32 {
			// Get ready for the next row's shenanigans, and set up for it
			self.tick_count = 0;
			self.pattern_delay = 0;
			self.frame_delay = 0;
			self.current_row = self.next_row;
			// Check if we need to adjust which pattern we're processing
			loop {
				// If this was the last pattern, we're done
				if self.next_order as usize >= self.orders.len() {
					return false;
				}
				// If the next selected pattern is not the next one from the orders, adjust where we go next
				if self.current_order != self.next_order {
					self.current_order = self.next_order;
				}
				self.current_pattern = self.orders[self.current_order as usize] as u16;
				// If the selected pattern is beyond the last pattern, try the next one in the order list
				if self.current_pattern as usize >= self.patterns.len() {
					self.next_order += 1;
				} else {
					break;
				}
			}
			self.next_order = self.current_order;
			self.rows_in_pattern = match &self.pattern_data[self.current_pattern as usize] {
				// If we hit a sentinel pattern, we're done
				None => return false,
				// Otherwise extract from the pattern how many rows there are
				Some(pattern) => pattern.rows,
			};
			// Having adjusted the pattern we're on appropriately, now see if we need to adjust the row
			if self.current_row >= self.rows_in_pattern {
				self.current_row = 0;
			}
			self.next_row = self.current_row + 1;
			// If at the end of this row, we'd end the current pattern, set up for the next pattern
			if self.next_row >= self.rows_in_pattern {
				self.next_order += 1;
				self.next_row = 0;
			}
			// Initialising the tracking for the pattern if it's not already been
			if self.patterns[self.current_pattern as usize].rows.is_none() {
				self.patterns[self.current_pattern as usize].rows =
					Some(unsafe { Box::new_zeroed_slice(self.rows_in_pattern as usize).assume_init() });
			}
			// Mark this row visited
			unsafe {
				self.patterns[self.current_pattern as usize]
					.rows
					.as_mut()
					.unwrap_unchecked()[self.current_row as usize] |= RowState::Visited
			};
		}
		// Fix speed stalls
		if self.speed == 0 {
			self.speed = 1;
		}
		true
	}

	fn process_effects(&mut self)
	{
		// Set up tracking for jump effects
		let mut position_jump = None;
		let mut break_row = None;
		let mut pattern_loop_row = None;
		// Extract the pattern to process on (safe as have already ensured that is Some in `tick()`)
		let pattern = unsafe {
			self.pattern_data[self.current_pattern as usize]
				.as_ref()
				.unwrap_unchecked()
		};
		// Process the effects for each channel, focusing specificall on speed and position change effects
		for (idx, channel) in self.channels.iter_mut().enumerate() {
			// If this channel is processing pattern loop effects, markt he row visited by pattern loop
			if channel.pattern_loop_count != 0 {
				self.patterns[self.current_pattern as usize].rows.as_mut().unwrap()[self.current_row as usize] |=
					RowState::PatternLooped;
			}
			// Extract the command and specifically the effect data from the row of the pattern
			let command = &pattern.commands[idx][self.current_row as usize];
			let effect = command.effect;
			let param = command.param;
			match effect {
				// If the effect is either a MOD or S3M extended effect
				Effect::ModExtended(_) | Effect::S3MExtended(_) => {
					// Only process extended commands on the first tick of a row
					if self.tick_count == 0 {
						if effect == Effect::ModExtended(EffectMod::Loop) ||
							effect == Effect::S3MExtended(EffectS3m::Loop)
						{
							// Try to handle the pattern loop
							let loop_row = channel.pattern_loop(param, self.current_row);
							if loop_row.is_some() {
								pattern_loop_row = loop_row;
							}
						}
						// Handle pattern delay commands
						else if effect == Effect::ModExtended(EffectMod::DelayPattern) ||
							effect == Effect::S3MExtended(EffectS3m::DelayPattern)
						{
							self.pattern_delay = param;
						}
					}
				},
				// If the effect is a position jump, set up for the jump
				Effect::PositionJump => position_jump = Some(param),
				// If the effect is a pattern break, set up for the break destination
				Effect::PatternBreak => break_row = Some(param),
				// Track speed and tempo changes
				Effect::Speed => {
					// Speed effects can only be processed in the first tick]
					if self.tick_count == 0 {
						// Figure out what the module-specific max is
						let max_speed = if matches!(self.module_type, ModuleType::It | ModuleType::S3m) {
							255
						} else {
							127
						};
						// If it's a reasonable speed setting, then make use of it
						if param != 0 && param <= max_speed {
							self.speed = param;
						}
					}
				},
				// Tempo effects can only be processed in the first tick}
				Effect::Tempo if self.tick_count == 0 => {
					if param < 32 {
						// If the tempo param is less than 32, then it's a tempo slide
						if param >= 16 {
							// If it's more than 16, then it's a slide up
							// Multiply the tempo change by 2 and apply it
							// Make sure we don't go over 255
							self.tempo = self.tempo.saturating_add((param & 0x0f) << 1);
						} else {
							// Otherwise, it's a slide down
							// Multiply the tempo change by 2 and apply it
							self.tempo -= (param & 0x0f) << 1;
							// Make sure we don't go under 32
							if self.tempo < 32 {
								self.tempo = 32;
							}
						}
					} else {
						// Otherwise it's a raw tempo to take
						self.tempo = param;
					}
				},
				_ => {},
			}
		}
		// Now we know where we're going and at what speed, process the nav effects
		self.handle_navigation_effects(pattern_loop_row, break_row, position_jump);
	}

	fn handle_navigation_effects(
		&mut self,
		pattern_loop_row: Option<u16>,
		break_row: Option<u8>,
		position_jump: Option<u8>,
	)
	{
		// Only process on the first tick of the row
		if self.tick_count != 0 {
			return;
		}
		// If we have a pattern loop going, process that
		if let Some(loop_row) = pattern_loop_row {
			self.next_order = self.current_order;
			self.next_row = loop_row;
			// Adjust the next row to play by if there is a pattern delay in effect
			if self.pattern_delay != 0 {
				self.next_row += 1;
			}
		}
		// Otherwise, check to see if we need to handle an effect that jumps about
		if break_row.is_some() || position_jump.is_some() {
			// Unpack where to jump to - if there is no valid position jump, it's the next selected pattern
			let mut jump_order = position_jump
				.map(|position| position as usize)
				.unwrap_or(self.current_order as usize + 1);
			// Check to see if this jump position lands us on skip patterns and if so.. skip them..
			while jump_order < self.orders.len() && (self.orders[jump_order] as usize) > self.patterns.len() {
				jump_order += 1;
			}
			// Unpack what row to go to - if there's no valid row, it's the first of the new pattern
			let mut target_row = break_row.unwrap_or(0) as u16;
			// If the place to jump to is outside the song, nothing doing
			if jump_order < self.orders.len() && (self.orders[jump_order] as usize) < self.patterns.len() {
				let pattern = self.orders[jump_order] as usize;
				// If this is a pattern that is valid and we've not yet visited, init for it
				if let Some(pattern_data) = &self.pattern_data[pattern] &&
					self.patterns[pattern].rows.is_none()
				{
					self.patterns[pattern].rows =
						Some(unsafe { Box::new_zeroed_slice(pattern_data.rows as usize).assume_init() });
				}
				// Check to see if we've already visited the jump target
				if let Some(pattern_rows) = self.patterns[pattern].rows.as_ref() {
					// Adjust the target row if it's outside the target pattern
					if target_row as usize >= pattern_rows.len() {
						target_row = 0;
					}
					// If this is a jump forwards, it's awlays fine - otherwise it has to be checked
					if jump_order <= self.current_order as usize {
						// As it has to be checked, see if we've ever jumped to the target row before then
						let visited = pattern_rows[target_row as usize];
						// Already played, or already jumped to by a nav command that's not a pattern loop?
						if visited == RowState::Visited ||
							visited == (RowState::Visited | RowState::NavJump) ||
							visited == (RowState::Visited | RowState::PatternLooped | RowState::NavJump)
						{
							// Don't take the jump, instead disable it
							self.disable_jump_effect();
							return;
						}
					}
				}
			}
			// It's a valid jump if we get here, so do it
			if jump_order != self.current_order as usize || target_row != self.current_row {
				// Clear out any pattern loop state as we do this
				if jump_order != self.current_order as usize {
					for channel in self.channels.iter_mut() {
						channel.pattern_loop_count = 0;
					}
				}
				// And set up to hit the new pattern and row
				self.next_order = jump_order as u16;
				self.next_row = target_row;
				// Mark the reason we got there as because of this jump
				if jump_order < self.orders.len() {
					let pattern = self.orders[jump_order] as usize;
					if pattern < self.patterns.len() &&
						let Some(pattern_rows) = self.patterns[pattern].rows.as_mut()
					{
						pattern_rows[self.next_row as usize] |= RowState::NavJump;
					}
				}
			}
		}
	}

	fn disable_jump_effect(&mut self)
	{
		// Extract the pattern to dsiable a jump effect in
		let pattern = unsafe {
			self.pattern_data[self.current_pattern as usize]
				.as_mut()
				.unwrap_unchecked()
		};
		// Scan through all the channels' command data
		for idx in 0..self.channels.len() {
			// Extract the appropriate command and effect data
			let command = &mut pattern.commands[idx][self.current_row as usize];
			// Disable the command if possible (only touches pattern break and position jump)
			command.disable_effect();
		}
	}
}

impl ChannelState
{
	pub fn pattern_loop(&mut self, param: u8, row: u16) -> Option<u16>
	{
		// Figure out where the pattern loop is to
		if param != 0 {
			// If we're already processing a pattern loop, we just hit the command again,
			// so check to see if there are any loops needed left
			if self.pattern_loop_count != 0 {
				self.pattern_loop_count -= 1;
				// If this is the last loop, do no more
				if self.pattern_loop_count == 0 {
					return None;
				}
			// If there are no loops left to process, this is a new loop
			} else {
				self.pattern_loop_count = param;
			}
			Some(self.pattern_loop_start)
		} else {
			// If this was to set where the loop should start, store that
			self.pattern_loop_start = row;
			None
		}
	}
}

#[cfg(test)]
mod tests
{
	include!("tests/loop_scanner.rs");
}
