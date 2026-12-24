// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fmt::{self, Display};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::mem::MaybeUninit;
use std::path::PathBuf;
use std::rc::Rc;

use crate::FileInfo;
use crate::tracker::dos_charset::DOS_CHARSET;
use crate::tracker::{
	Command, DecoderContext, Header, LoaderError, MixerError, ModuleFile, ModuleLoader, ModuleType, Pattern, Sample,
	SampleAllocation, SampleFlags, SampleNative,
};

pub struct ScreamTracker<'a>
{
	decoder_ctx: Box<DecoderContext<'a>>,
}

#[cfg_attr(test, derive(Debug))]
pub enum Error
{
	Io(io::Error),
	Module(LoaderError),
	InvalidSTM,
}

const STM_MAGIC: [u8; 9] = *b"!Scream!\x1a";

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
		let sample_data = Self::load_sample_data(file, &header, samples.as_ref())?;

		Ok(ModuleFile::new(
			ModuleType::Stm,
			header,
			samples,
			patterns,
			Box::default(),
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
		let name = name[0..end_index]
			.iter()
			.map(|&chr| DOS_CHARSET[chr as usize])
			.collect();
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
		let format_version = u16::from_be_bytes(format_version);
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

		// Before v2.20, global volume will be unused, so default it to 64.
		if format_version < 0x0214 {
			global_volume[0] = 64;
		}

		// Scan through the orders and fix them up so pattern skips etc function properly
		for order in orders.iter_mut() {
			if *order >= 99 {
				*order = 255;
			}
		}

		Ok(Header {
			name,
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

	fn load_sample<'a>(file: &mut File, data_index: usize) -> Result<Option<Rc<dyn Sample + 'a>>, LoaderError>
	{
		// Read out the sample name and turn it into a string
		let mut name = [0; 12];
		file.read_exact(&mut name)?;
		let end_index = name.iter().position(|&chr| chr == 0).unwrap_or(name.len());
		let name = name[0..end_index]
			.iter()
			.map(|&chr| DOS_CHARSET[chr as usize])
			.collect();
		// Now read out the sample header
		let mut id = [0];
		file.read_exact(&mut id)?;
		let mut disk = [0];
		file.read_exact(&mut disk)?;
		let mut reserved = [0; 2];
		file.read_exact(&mut reserved)?;
		let mut length = [0; 2];
		file.read_exact(&mut length)?;
		let length = u16::from_le_bytes(length);
		let mut loop_start = [0; 2];
		file.read_exact(&mut loop_start)?;
		let mut loop_start = u16::from_le_bytes(loop_start);
		let mut loop_end = [0; 2];
		file.read_exact(&mut loop_end)?;
		let mut loop_end = u16::from_le_bytes(loop_end);
		let mut volume = [0];
		file.read_exact(&mut volume)?;
		let mut reserved = [0];
		file.read_exact(&mut reserved)?;
		// Spec calls this "C3 speed", but it appears to function like our C4 speed value
		let mut c4_speed = [0; 2];
		file.read_exact(&mut c4_speed)?;
		let c4_speed = u16::from_le_bytes(c4_speed);
		let mut reserved = [0; 4];
		file.read_exact(&mut reserved)?;
		// XXX: One spec says this is the "Length in Paragraphs", need to figure out what that means.
		let mut unknown = [0; 2];
		file.read_exact(&mut unknown)?;

		// Properly bound the loop start/end parameters
		if loop_end < loop_start || loop_end == u16::MAX {
			loop_start = 0;
			loop_end = 0;
		}

		Ok(Some(Rc::new(SampleNative {
			data_index,
			name,
			length: length as u32,
			volume: volume[0].clamp(0, 64) << 1,
			instrument_volume: 64,
			loop_start: loop_start as u32,
			loop_end: loop_end as u32,
			flags: if loop_end == 0 {
				SampleFlags::none()
			} else {
				SampleFlags::Loop
			},
			c4_speed: c4_speed as u32,
			..SampleNative::default()
		})))
	}

	fn load_pattern(file: &mut File, channels: u8) -> Result<Option<Pattern>, LoaderError>
	{
		// Allocate all the storage needed for this pattern, and mark the outer box as initialised
		let mut commands = Box::new_uninit_slice(channels as usize);
		for channel in commands.iter_mut() {
			*channel = MaybeUninit::new(Box::new_uninit_slice(64));
		}
		let mut commands = unsafe { commands.assume_init() };

		// Loop through all the data for the pattern and ingest it
		for row in 0..64 {
			for channel in 0..channels {
				// Read the note and the 3 parameter bytes
				let mut note = [0];
				file.read_exact(&mut note)?;
				let mut params = [0; 3];
				file.read_exact(&mut params)?;
				// Dispatch to Command to decode those into something sensible and make a Command
				commands[channel as usize][row] = MaybeUninit::new(Command::from_stm_data(note[0], params));
			}
		}

		let commands = commands
			.into_iter()
			.map(|channel| unsafe { channel.assume_init() })
			.collect();

		Ok(Some(Pattern {
			commands,
			rows: 64,
		}))
	}

	fn load_sample_data(
		file: &mut File,
		_header: &Header,
		samples: &[Option<Rc<dyn Sample>>],
	) -> Result<Box<[SampleAllocation]>, LoaderError>
	{
		// Allocate storage for the sample data
		let mut sample_data = Box::new_uninit_slice(samples.len());
		for (sample, sample_data) in samples.iter().zip(sample_data.iter_mut()) {
			let sample = sample.as_ref().unwrap();
			let length = sample.length();
			// If there is a sample in this slot, allocate it and read its data from the file
			if length != 0 {
				let mut sample = Rc::new_zeroed_slice(length);
				let pcm_data = unsafe { Rc::make_mut(&mut sample).assume_init_mut() };
				file.read_exact(pcm_data)?;
				// If the length is not a clean multiple of 16, adjust for the next sample's start
				let remainder = length % 16;
				if remainder != 0 {
					file.seek(SeekFrom::Current(remainder as i64))?;
				}
				*sample_data = MaybeUninit::new(Some(sample));
			} else {
				// Otherwise fill the slot with a lack of sample
				*sample_data = MaybeUninit::new(None);
			}
		}

		Ok(unsafe { sample_data.assume_init() }
			.into_iter()
			.map(|sample| sample.map(|sample| unsafe { sample.assume_init() }))
			.collect())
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

#[cfg(test)]
mod tests
{
	include!("tests/stm.rs");
}
