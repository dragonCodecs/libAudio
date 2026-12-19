// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use crate::tracker::DecoderContext;

pub struct ScreamTracker<'a>
{
	decoder_ctx: Box<DecoderContext<'a>>,
}

const STM_MAGIC: [u8; 9] = *b"!Scream!\x1a";

impl ScreamTracker<'_>
{
	pub fn is_stm(file: &mut File) -> bool
	{
		// Seek to where the magic marker should be at +20 bytes and try and read it
		let mut stm_magic = [0; 9];
		if let Ok(position) = file.seek(SeekFrom::Start(20)) &&
			position == 20 &&
			file.read_exact(&mut stm_magic).is_ok() &&
			let Ok(position) = file.seek(SeekFrom::Start(0)) &&
			position == 0
		{
			// Scream Tracker Module files only have one magic number, if it matches, it is one
			stm_magic == STM_MAGIC
		} else {
			false
		}
	}
}
