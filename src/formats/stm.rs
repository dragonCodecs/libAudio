// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fmt::{self, Display};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::mem::MaybeUninit;
use std::path::PathBuf;
use std::rc::Rc;

use crate::FileInfo;
use crate::tracker::{
	DecoderContext, Header, LoaderError, MixerError, ModuleFile, ModuleLoader, ModuleType, Pattern, Sample,
	SampleAllocation,
};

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
		let ctx = Box::new(DecoderContext::new_for::<ScreamTracker>(file)?);
		Ok(Self {
			decoder_ctx: ctx,
		})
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

impl ModuleLoader for ScreamTracker<'_>
{
	fn load_file<'a>(file: &mut File) -> Result<ModuleFile<'a>, LoaderError>
	{
		// Load the file's header and reset to just before the sample headers
		let header = Self::load_header(file)?;
		// Load the samples in and fill them out into a new Box
		let mut samples = Box::new_uninit_slice(header.sample_count as usize);
		for (index, sample) in samples.iter_mut().enumerate() {
			*sample = MaybeUninit::new(Self::load_sample(file, index)?);
		}
		let samples = unsafe { samples.assume_init() };
		// Seek past the orders which were already read by the header loader
		file.seek(SeekFrom::Current(128))?;
		// Load in the patterns and fill them out into a new Box
		let mut patterns = Box::new_uninit_slice(header.pattern_count as usize);
		for pattern in patterns.iter_mut() {
			*pattern = MaybeUninit::new(Self::load_pattern(file, header.channels)?);
		}
		let patterns = unsafe { patterns.assume_init() };
		// Seek to where the sample data actually is, which is not necessarily the end of the patterns exactly
		file.seek(SeekFrom::Start(1104 + (1024 * patterns.len() as u64)))?;
		// Finally load in the sample data for the samples, and set up the resulting ModuleFile
		let sample_data = Self::load_sample_data(file, samples.as_ref())?;

		Ok(ModuleFile::new(
			ModuleType::Stm,
			header,
			samples,
			patterns,
			sample_data,
			64,
			32767,
		))
	}

	fn load_header(file: &mut File) -> Result<Header, LoaderError>
	{
		// Read out the tune name and turn it into a string
		let mut name = [0; 20];
		file.read_exact(&mut name)?;
		let end_index = name.iter().position(|&chr| chr == 0).unwrap_or(name.len());
		let name = str::from_utf8(&name[0..end_index])?;
		// Read the file magic number, we already know this is correct because of is_stm() above
		let mut magic = [0; 9];
		file.read_exact(&mut magic)?;
		// Read the file type field next and validate it's good and proper
		let mut file_type = [0];
		file.read_exact(&mut file_type)?;
		if file_type[0] != 2 {
			return Err(LoaderError::InvalidFile);
		}
		// Now read the format version field adn the rest of the core header
		let mut format_version = [0; 2];
		file.read_exact(&mut format_version)?;
		let format_version = u16::from_le_bytes(format_version);
		let mut initial_speed = [0];
		file.read_exact(&mut initial_speed)?;
		let mut pattern_count = [0];
		file.read_exact(&mut pattern_count)?;
		let mut global_volume = [0];
		file.read_exact(&mut global_volume)?;
		let mut reserved = [0; 13];
		file.read_exact(&mut reserved)?;
		// Seek to offset 1040 where the orders live, and read them (there are always exactly 128)
		file.seek(SeekFrom::Start(1040))?;
		let mut orders = unsafe { Box::new_zeroed_slice(128).assume_init() };
		file.read_exact(&mut orders)?;
		// Then seek back to the end of the header so we can read the sample headers
		file.seek(SeekFrom::Start(48))?;

		// Scan through the orders and fix them up so pattern skips etc function properly
		for order in orders.iter_mut() {
			if *order >= 99 {
				*order = 255;
			}
		}

		Ok(Header {
			name: name.to_owned(),
			sample_count: 31, // STM files always have exactly 31 samples
			pattern_count: pattern_count[0] as u16,
			channels: 4, // STM files always have exactly 4 channels
			orders,
			format_version,

			file_type: file_type[0],
			global_volume: global_volume[0],
			initial_speed: initial_speed[0] >> 4,

			..Header::default()
		})
	}

	fn load_sample<'a>(_file: &mut File, _data_index: usize) -> Result<Rc<dyn Sample + 'a>, LoaderError>
	{
		Err(LoaderError::InvalidFile)
	}

	fn load_pattern(_file: &mut File, _channels: u8) -> Result<Option<Pattern>, LoaderError>
	{
		Err(LoaderError::InvalidFile)
	}

	fn load_sample_data(_file: &mut File, _samples: &[Rc<dyn Sample>]) -> Result<Box<[SampleAllocation]>, LoaderError>
	{
		Err(LoaderError::InvalidFile)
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
