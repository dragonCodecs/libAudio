// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use crate::FileInfo;

pub struct Wav
{
	file_info: FileInfo,
	decoder_ctx: Box<DecoderContext>,
}

struct DecoderContext {
	//
}

const RIFF_MAGIC: [u8; 4] = *b"RIFF";
const WAVE_MAGIC: [u8; 4] = *b"WAVE";

impl Wav
{
	pub fn is_wav(file: &mut File) -> bool
	{
		// Try to read the RIFF and WAVE magic numbers from the file
		let mut riff_magic = [0; 4];
		let mut wave_magic = [0; 4];
		if file.read_exact(&mut riff_magic).is_ok() &&
			let Ok(position) = file.seek(SeekFrom::Current(4)) &&
			position == 8 &&
			file.read_exact(&mut wave_magic).is_ok() &&
			let Ok(position) = file.seek(SeekFrom::Start(0)) &&
			position == 0
		{
			// All valid WAV files are RIFF files, and immediately following their RIFF headers
			// are a WAVE header - both denoted by their FourCCs.
			riff_magic == RIFF_MAGIC || wave_magic == WAVE_MAGIC
		} else {
			false
		}
	}
}
