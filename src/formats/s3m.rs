// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use crate::tracker::DecoderContext;

pub struct ScreamTracker3<'a>
{
	decoder_ctx: Box<DecoderContext<'a>>,
}

const S3M_MAGIC: [u8; 4] = *b"SCRM";

impl ScreamTracker3<'_>
{
	pub fn is_s3m(file: &mut File) -> bool
	{
		// Seek to where the magic marker should be at +28 bytes and then again 16 bytes later and try and read them
		let mut s3m_magic1 = [0];
		let mut s3m_magic2 = [0; 4];
		if let Ok(position) = file.seek(SeekFrom::Start(28)) &&
			position == 28 &&
			file.read_exact(&mut s3m_magic1).is_ok() &&
			let Ok(position) = file.seek(SeekFrom::Current(15)) &&
			position == 44 &&
			file.read_exact(&mut s3m_magic2).is_ok() &&
			let Ok(position) = file.seek(SeekFrom::Start(0)) &&
			position == 0
		{
			// Scream Tracker 3 files have a fixed '\x1a' and main magic number, if both match, it is one
			s3m_magic1 == *b"\x1a" && s3m_magic2 == S3M_MAGIC
		} else {
			false
		}
	}
}
