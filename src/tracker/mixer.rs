// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use super::{MixerError, ModuleFile};
use crate::FileInfo;

pub trait ModuleMixer
{
	fn init_mixer(&mut self, info: &FileInfo);

	fn mix(&mut self, buffer: &mut [u8]) -> Result<usize, MixerError>;
}

impl ModuleMixer for ModuleFile<'_>
{
	fn init_mixer(&mut self, info: &FileInfo)
	{
		self.mix_sample_rate = info.sample_rate;
		self.mix_channels = info.channels;
		self.mix_bits_per_sample = info.bits_per_sample;
		self.music_speed = self.header.initial_speed;
		self.music_tempo = self.header.initial_tempo;
		self.tick_count = self.music_speed;
	}

	fn mix(&mut self, buffer: &mut [u8]) -> Result<usize, MixerError>
	{
		Err(MixerError::EndOfFile)
	}
}
