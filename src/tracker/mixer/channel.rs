// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use bitmask_enum::bitmask;

#[allow(unused)]
pub struct Channel<'a>
{
	sample_data: Option<&'a [u8]>,
	note: u8,
	ramp_length: u8,
	new_note: u8,
	new_sample: u8,
	loop_start: u32,
	loop_end: u32,
	length: u32,
	raw_volume: u8,
	volume: u8,
	sample_volume_slide: u8,
	fine_sample_volume_slide: u8,
	pub channel_volume: u8,
	channel_volume_slide: u8,
	sample_volume: u8,
	auto_vibrato_depth: u16,
	auto_vibrato_pos: u8,
	// sample
	// instrument
	fine_tune: u8,
	panning_slide: u8,
	pub raw_panning: u16,
	panning: u16, // TODO: panning should be u8?
	row_note: u8,
	row_sample: u8,
	row_volume_effect: u8,
	row_effect: u8,
	row_volume_param: u8,
	row_param: u8,
	flags: ChannelFlags,
	period: u32,
	c4_speed: u32,
	pos: u32,
	pos_low: u32,
	start_tick: u32,
	increment: i32, // 16.16
	portamento_target: u32,
	portamento: u8,
	portamento_slide: u8,
	arpeggio: u8,
	extended_command: u8,
	tremor: u8,
	tremor_count: u8,
	left_volume: u8,
	right_volume: u8,
	new_left_volume: u8,
	new_right_volume: u8,
	left_ramp: i16,
	right_ramp: i16,
	pattern_loop_count: u8,
	pattern_loop_start: u16,
}

#[bitmask(u16)]
enum ChannelFlags
{
	Loop = 1 << 0,
	Tremolo = 1 << 1,
	Arpegggio = 1 << 2,
	Vibrato = 1 << 3,
	VolumeRamp = 1 << 4,
	FastVolumeRamp = 1 << 5,
	Portamento = 1 << 6,
	Glissando = 1 << 7,
	Tremor = 1 << 8,
	Panbrello = 1 << 9,
	NoteOff = 1 << 10,
	NoteFade = 1 << 11,
	LPingPong = 1 << 12,
	FPingPong = 1 << 13,
	Surround = 1 << 14,
	SustainLoop = 1 << 15,
}

impl Channel<'_>
{
	pub fn is_active(&self) -> bool
	{
		self.sample_data.is_some()
	}

	pub fn ramp_length(&self) -> usize
	{
		self.ramp_length as usize
	}

	pub fn calculate_sample_count(&mut self, samples: usize) -> usize
	{
		// If we have no samples requested, the increment speed is 0, or the sample has no length,
		// we have nothing to do here and have to return no samples needed
		if samples == 0 || self.increment == 0 || self.length == 0 {
			return 0;
		}

		// Figure out what the start of any loop in the sample to play might be
		let loop_start = if self.flags.contains(ChannelFlags::Loop) {
			self.loop_start
		} else {
			0
		};
		// And clamp the length of the sample to the end of the loop for the sample
		if self.length > self.loop_end {
			self.length = self.loop_end;
		}
		// If we before the loop start point for the sample
		if self.pos < loop_start {}

		samples
	}

	pub fn update_volume_ramp(&mut self, sample_count: usize)
	{
		// If there is an ongoing volume ramp
		if self.ramp_length != 0 {
			// Update with how much of the ramp was completed
			self.ramp_length -= sample_count as u8;
			// If that resulted in the ramp being completed, update channel state so no more happens
			if self.ramp_length == 0 {
				self.left_volume = self.new_left_volume;
				self.right_volume = self.new_right_volume;
				self.left_ramp = 0;
				self.right_ramp = 0;
				self.flags &= !(ChannelFlags::FastVolumeRamp | ChannelFlags::VolumeRamp);
			}
		}
	}
}

impl Default for Channel<'_>
{
	fn default() -> Self
	{
		Self {
			sample_data: None,
			note: 0,
			ramp_length: 0,
			new_note: 0,
			new_sample: 0,
			loop_start: 0,
			loop_end: 0,
			length: 0,
			raw_volume: 0,
			volume: 0,
			sample_volume_slide: 0,
			fine_sample_volume_slide: 0,
			channel_volume: 64,
			channel_volume_slide: 0,
			sample_volume: 0,
			auto_vibrato_depth: 0,
			auto_vibrato_pos: 0,
			fine_tune: 0,
			panning_slide: 0,
			raw_panning: 0,
			panning: 0,
			row_note: 0,
			row_sample: 0,
			row_volume_effect: 0,
			row_effect: 0,
			row_volume_param: 0,
			row_param: 0,
			flags: ChannelFlags::none(),
			period: 0,
			c4_speed: 0,
			pos: 0,
			pos_low: 0,
			start_tick: 0,
			increment: 0, // 16.16
			portamento_target: 0,
			portamento: 0,
			portamento_slide: 0,
			arpeggio: 0,
			extended_command: 0,
			tremor: 0,
			tremor_count: 0,
			left_volume: 0,
			right_volume: 0,
			new_left_volume: 0,
			new_right_volume: 0,
			left_ramp: 0,
			right_ramp: 0,
			pattern_loop_count: 0,
			pattern_loop_start: 0,
		}
	}
}
