// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fmt::{self, Display};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;

use crate::FileInfo;
use crate::tracker::{DecoderContext, LoaderError, MixerError};

pub struct ScreamTracker3<'a>
{
	decoder_ctx: Box<DecoderContext<'a>>,
}

#[cfg_attr(test, derive(Debug))]
pub enum Error
{
	Io(io::Error),
	Module(LoaderError),
	InvalidS3M,
}

const S3M_MAGIC: [u8; 4] = *b"SCRM";

impl ScreamTracker3<'_>
{
	pub fn open_read<P>(file_name: P) -> Result<Self, Error>
	where
		P: Into<PathBuf>,
	{
		// Try to open the requested file, and validate it as a valid Scream Tracker Module
		let mut file = File::open(file_name.into())?;
		if !Self::is_s3m(&mut file) {
			return Err(Error::InvalidS3M);
		}
		// Create the decoding context from the file contents
		// let ctx = Box::new(DecoderContext::new_for::<ScreamTracker3>(file)?);
		// Ok(Self {
		// 	decoder_ctx: ctx,
		// })
		Err(Error::InvalidS3M)
	}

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

	pub fn file_info(&self) -> &FileInfo
	{
		self.decoder_ctx.file_info()
	}

	pub fn fill_buffer(&mut self, buffer: &mut [u8]) -> Result<usize, MixerError>
	{
		self.decoder_ctx.fill_buffer(buffer)
	}

	pub fn playback_buffer(&self) -> &[u8]
	{
		self.decoder_ctx.playback_buffer()
	}
}

impl From<io::Error> for Error
{
	fn from(error: io::Error) -> Self
	{
		Self::Io(error)
	}
}

impl From<LoaderError> for Error
{
	fn from(error: LoaderError) -> Self
	{
		Self::Module(error)
	}
}

impl Display for Error
{
	fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result
	{
		match self {
			Self::Io(error) => write!(fmt, "I/O error: {error}"),
			Self::Module(error) => write!(fmt, "Module loading error - {error}"),
			Self::InvalidS3M => write!(fmt, "Invalid S3M file"),
		}
	}
}
