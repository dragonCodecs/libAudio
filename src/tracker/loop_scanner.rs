// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use bitmask_enum::bitmask;

use super::{ModuleFile, ModuleType, Pattern};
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
	pattern_data: &'a [Option<Pattern>],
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
	tick_count: u8,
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
	rows: Box<[RowState]>,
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
			channels: Vec::from_iter((0..self.channels.len()).map(|_| ChannelState::default())).into_boxed_slice(),
			pattern_data: &self.patterns,
			orders: &self.header.orders,
			samples_produced: 0,
			speed: self.music_speed,
			tempo: self.music_tempo,
			sample_rate: info.sample_rate,
			samples_per_tick: 0,
			tick_count: self.music_speed,
			pattern_delay: 0,
			frame_delay: 0,
			next_order: 0,
			current_order: 0,
			current_pattern: 0,
			next_row: 0,
			current_row: 0,
			rows_in_pattern: 0,
		};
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
			self.samples_produced += self.samples_per_tick as u64;
		}
	}

	fn tick(&mut self) -> bool
	{
		// If this tick will push us onto the next row
		self.tick_count += 1;
		if self.tick_count >= (self.speed * (self.pattern_delay + 1)) + self.frame_delay {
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
				self.next_order += 1;
				self.next_row = 0;
			}
			// Initialising the tracking for the pattern if it's not already been
			if self.patterns[self.current_pattern as usize].rows.is_empty() {
				self.patterns[self.current_pattern as usize].rows =
					unsafe { Box::new_zeroed_slice(self.rows_in_pattern as usize).assume_init() };
			}
			// Mark this row visited
			self.patterns[self.current_pattern as usize].rows[self.current_row as usize] |= RowState::Visited;
		}
		if self.speed == 0 {
			self.speed = 1;
		}
		true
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
				} else {
					// If there are no loops left to process, this is a new loop
					self.pattern_loop_count = param;
				}
			}
			Some(self.pattern_loop_start)
		} else {
			// If this was to set where the loop should start, store that
			self.pattern_loop_start = row;
			None
		}
	}
}
