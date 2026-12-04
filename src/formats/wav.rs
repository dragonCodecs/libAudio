// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fmt::{self, Display};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;

use crate::FileInfo;

pub struct Wav
{
	file_info: FileInfo,
	decoder_ctx: Box<DecoderContext>,
}

struct DecoderContext
{
	playback_buffer: Box<[u8]>,
	//
}
pub enum Error
{
	Io(io::Error),
	InvalidWAV,
	EndOfFile,
}

const RIFF_MAGIC: [u8; 4] = *b"RIFF";
const WAVE_MAGIC: [u8; 4] = *b"WAVE";

impl Wav
{
	pub fn open_read<P>(file_name: P) -> Result<Self, Error>
	where
		P: Into<PathBuf>,
	{
		// Try to open the requested file, and validate it as a probably valid WAV
		let mut file = File::open(file_name.into())?;
		if !Self::is_wav(&mut file) {
			return Err(Error::InvalidWAV);
		}
		// Create the decoding context and initial FileInfo
		let mut ctx = Box::new(DecoderContext::new());
		let mut info = FileInfo::default();
		// Figure out how long the file is exactly
		let file_length = file.metadata()?.len();

		Ok(Self {
			file_info: info,
			decoder_ctx: ctx,
		})
	}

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

	pub fn file_info(&self) -> &FileInfo
	{
		&self.file_info
	}

	pub fn fill_buffer(&mut self, buffer: &mut [u8]) -> Result<usize, Error>
	{
		Err(Error::EndOfFile)
	}

	pub fn playback_buffer(&self) -> &[u8]
	{
		&self.decoder_ctx.as_ref().playback_buffer
	}
}

impl DecoderContext
{
	pub fn new() -> Self
	{
		Self {
			playback_buffer: unsafe { Box::new_zeroed_slice(8192).assume_init() },
		}
	}
}

impl From<io::Error> for Error
{
	fn from(error: io::Error) -> Self
	{
		Self::Io(error)
	}
}

impl Display for Error
{
	fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result
	{
		match self {
			Self::Io(error) => write!(fmt, "I/O error: {error}"),
			Self::InvalidWAV => write!(fmt, "Invalid WAV file"),
			Self::EndOfFile => write!(fmt, "End of WAV file reached"),
		}
	}
}
