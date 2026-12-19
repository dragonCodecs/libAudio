// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fmt::{self, Display};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;

use crate::FileInfo;
use crate::tracker::{DecoderContext, LoaderError, MixerError};

pub struct ScreamTracker<'a>
{
	decoder_ctx: Box<DecoderContext<'a>>,
}

const STM_MAGIC: [u8; 9] = *b"!Scream!\x1a";

#[cfg_attr(test, derive(Debug))]
pub enum Error
{
	Io(io::Error),
	Module(LoaderError),
	InvalidSTM,
}

impl ScreamTracker<'_>
{
	pub fn open_read<P>(file_name: P) -> Result<Self, Error>
	where
		P: Into<PathBuf>,
	{
		// Try to open the requested file, and validate it as a valid Scream Tracker Module
		let mut file = File::open(file_name.into())?;
		if !Self::is_stm(&mut file) {
			return Err(Error::InvalidSTM);
		}
		// Create the decoding context from the file contents
		// let ctx = Box::new(DecoderContext::new_for::<ScreamTracker>(file)?);
		// Ok(Self {
		// 	decoder_ctx: ctx,
		// })
		Err(Error::InvalidSTM)
	}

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
			Self::InvalidSTM => write!(fmt, "Invalid STM file"),
		}
	}
}
