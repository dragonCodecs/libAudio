// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use crate::tracker::DecoderContext;

pub struct ImpulseTracker<'a>
{
	decoder_ctx: Box<DecoderContext<'a>>,
}

const IT_HEADER_MAGIC: [u8; 4] = *b"IMPM";

impl ImpulseTracker<'_>
{
	pub fn is_it(file: &mut File) -> bool
	{
		// The first bytes in the file should be the magic number if it is an Impulse Tracker module
		let mut it_magic = [0; 4];
		if file.read_exact(&mut it_magic).is_ok() &&
			let Ok(position) = file.seek(SeekFrom::Start(0)) &&
			position == 0
		{
			it_magic == IT_HEADER_MAGIC
		} else {
			false
		}
	}
}
