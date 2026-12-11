// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

#[allow(unused)]
pub struct Channel
{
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
}

impl Default for Channel
{
	fn default() -> Self
	{
		Self {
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
		}
	}
}
