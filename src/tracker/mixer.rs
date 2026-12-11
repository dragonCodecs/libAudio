// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use super::{MixerError, ModuleFile};
use crate::FileInfo;
use crate::tracker::ModuleType;
use crate::tracker::loop_scanner::LoopScanner;

pub trait ModuleMixer
{
	fn init_mixer(&mut self, info: &mut FileInfo);
	fn reset_channel_panning(&mut self);

	fn mix(&mut self, buffer: &mut [u8]) -> Result<usize, MixerError>;
}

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
	channel_volume: u8,
	channel_volume_slide: u8,
	sample_volume: u8,
	auto_vibrato_depth: u16,
	auto_vibrato_pos: u8,
	// sample
	// instrument
	fine_tune: u8,
	panning_slide: u8,
	raw_panning: u16,
	panning: u16, // TODO: panning should be u8?
}

impl ModuleMixer for ModuleFile<'_>
{
	fn init_mixer(&mut self, info: &mut FileInfo)
	{
		self.mix_sample_rate = info.sample_rate;
		self.mix_channels = info.channels;
		self.mix_bits_per_sample = info.bits_per_sample;
		self.music_speed = self.header.initial_speed;
		self.music_tempo = self.header.initial_tempo;
		self.tick_count = self.music_speed;
		if self.module_type != ModuleType::It {
			self.global_volume = (self.header.global_volume as u16) << 1;
		} else {
			self.global_volume = self.header.global_volume as u16;
		}
		self.samples_per_tick = (self.mix_sample_rate * 640) / ((self.music_tempo as u32) << 8);
		// If we have the possibility of NNAs, allocate a full set of channels.
		// if !self.instruments.is_empty() {}
		// else
		self.mixer_channels = unsafe { Box::new_zeroed_slice(self.header.channels as usize).assume_init() };

		for channel in 0..self.header.channels as usize {
			if channel >= 64 {
				break;
			}
			self.channels[channel].channel_volume = self.header.volumes[channel];
		}

		self.rows = 2;
		self.reset_channel_panning();
		self.loop_scan_patterns(info);
	}

	fn reset_channel_panning(&mut self)
	{
		if self.module_type == ModuleType::Mod || self.module_type == ModuleType::Aon {
			for (index, channel) in self.channels.iter_mut().enumerate() {
				let quad = index & 3;
				if quad == 0 || quad == 3 {
					channel.raw_panning = 64;
				} else {
					channel.raw_panning = 192;
				}
			}
		} else if self.module_type == ModuleType::S3m || self.module_type == ModuleType::It {
			if self.header.panning.is_empty() {
				for channel in self.channels.iter_mut() {
					channel.raw_panning = 128;
				}
			}
		} else if self.module_type == ModuleType::Stm {
			for (index, channel) in self.channels.iter_mut().enumerate() {
				if (index & 1) == 0 {
					channel.raw_panning = 192;
				} else {
					channel.raw_panning = 64;
				}
			}
		}
	}

	fn mix(&mut self, buffer: &mut [u8]) -> Result<usize, MixerError>
	{
		Err(MixerError::EndOfFile)
	}
}
