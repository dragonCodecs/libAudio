// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fmt::{self, Display};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;

use crate::FileInfo;
use crate::tracker::{DecoderContext, LoaderError, MixerError};

pub struct ImpulseTracker<'a>
{
	decoder_ctx: Box<DecoderContext<'a>>,
}

#[cfg_attr(test, derive(Debug))]
pub enum Error
{
	Io(io::Error),
	Module(LoaderError),
	InvalidIT,
}

const IT_HEADER_MAGIC: [u8; 4] = *b"IMPM";

impl ImpulseTracker<'_>
{
	pub fn open_read<P>(file_name: P) -> Result<Self, Error>
	where
		P: Into<PathBuf>,
	{
		// Try to open the requested file, and validate it as a valid Scream Tracker Module
		let mut file = File::open(file_name.into())?;
		if !Self::is_it(&mut file) {
			return Err(Error::InvalidIT);
		}
		// Create the decoding context from the file contents
		// let ctx = Box::new(DecoderContext::new_for::<ImpulseTracker>(file)?);
		// Ok(Self {
		// 	decoder_ctx: ctx,
		// })
		Err(Error::InvalidIT)
	}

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
			Self::InvalidIT => write!(fmt, "Invalid IT file"),
		}
	}
}
