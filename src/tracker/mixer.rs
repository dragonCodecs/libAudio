// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use super::{MixerError, ModuleFile};

pub trait ModuleMixer
{
	fn mix(&mut self, buffer: &mut [u8]) -> Result<usize, MixerError>;
}

impl ModuleMixer for ModuleFile<'_>
{
	fn mix(&mut self, buffer: &mut [u8]) -> Result<usize, MixerError>
	{
		Err(MixerError::EndOfFile)
	}
}
