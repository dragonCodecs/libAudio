// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fmt::{self, Display};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::mem::MaybeUninit;
use std::path::PathBuf;
use std::rc::Rc;
use std::slice;

use crate::FileInfo;
use crate::tracker::dos_charset::DOS_CHARSET;
use crate::tracker::{
	Command, DecoderContext, Header, HeaderFlags, LoaderError, MixerError, ModuleFile, ModuleLoader, ModuleType,
	Pattern, Sample, SampleAllocation, SampleFlags, SampleNative, SampleType,
};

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

const S3M_HEADER_MAGIC: [u8; 4] = *b"SCRM";
const S3M_SAMPLE_MAGIC: [u8; 4] = *b"SCRS";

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
		let ctx = Box::new(DecoderContext::new_for::<ScreamTracker3>(file)?);
		Ok(Self {
			decoder_ctx: ctx,
		})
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
			s3m_magic1 == *b"\x1a" && s3m_magic2 == S3M_HEADER_MAGIC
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

	fn load_native_sample<'a>(
		file: &mut File,
		data_index: usize,
		sample_type: u8,
	) -> Result<Option<Rc<dyn Sample + 'a>>, LoaderError>
	{
		// Read the DOS filename for this sample
		let mut file_name = [0; 12];
		file.read_exact(&mut file_name)?;
		let end_index = file_name.iter().position(|&chr| chr == 0).unwrap_or(file_name.len());
		let file_name = file_name[0..end_index]
			.iter()
			.map(|&chr| DOS_CHARSET[chr as usize])
			.collect();
		// Read the sample data's file offset
		let mut sample_offset = [0; 4];
		// Only read 3 bytes - the last byte is always 0 as it's actually a 24-bit offset.
		file.read_exact(&mut sample_offset[0..3])?;
		// Format says all 24 bits are used, but S3M format spec is a liar and only [8:23] are used
		let sample_offset = u32::from_le_bytes(sample_offset) >> 8;
		// Now read the length, loop and volume data
		let mut length = [0; 4];
		file.read_exact(&mut length)?;
		let length = u32::from_le_bytes(length);
		let mut loop_start = [0; 4];
		file.read_exact(&mut loop_start)?;
		let mut loop_start = u32::from_le_bytes(loop_start);
		let mut loop_end = [0; 4];
		file.read_exact(&mut loop_end)?;
		let mut loop_end = u32::from_le_bytes(loop_end);
		let mut volume = [0];
		file.read_exact(&mut volume)?;
		// Read the don't care byte that follows then the sample flags and play speed
		let mut dont_care = [0];
		file.read_exact(&mut dont_care)?;
		let mut packing = [0];
		file.read_exact(&mut packing)?;
		let mut raw_flags = [0];
		file.read_exact(&mut raw_flags)?;
		let raw_flags = raw_flags[0];
		let mut c4_speed = [0; 4];
		file.read_exact(&mut c4_speed)?;
		let c4_speed = u32::from_le_bytes(c4_speed);
		// Read a block of data we don't care about
		let mut dont_care = [0; 12];
		file.read_exact(&mut dont_care)?;
		// Now read the sample's name and turn it into a string
		let mut name = [0; 28];
		file.read_exact(&mut name)?;
		let end_index = name.iter().position(|&chr| chr == 0).unwrap_or(name.len());
		let name = name[0..end_index]
			.iter()
			.map(|&chr| DOS_CHARSET[chr as usize])
			.collect();
		// Finally, read the sample's magic number and validate it
		let mut magic = [0; 4];
		file.read_exact(&mut magic)?;

		// Validate the sample magic number
		if magic != S3M_SAMPLE_MAGIC {
			return Err(LoaderError::InvalidFile);
		}

		// Unpack the sample flags
		let mut flags = SampleFlags::none();
		if (raw_flags & (1 << 0)) != 0 {
			flags |= SampleFlags::Loop;
		} else {
			// Looping is not enabled, so zero the loop start and end positions
			loop_start = 0;
			loop_end = 0;
		}
		if (raw_flags & (1 << 1)) != 0 {
			flags |= SampleFlags::Stereo;
		}
		if (raw_flags & (1 << 2)) != 0 {
			flags |= SampleFlags::Sample16Bit;
		}

		Ok(Some(Rc::new(SampleNative {
			sample_type,
			data_index,
			name,
			length,
			volume: volume[0].clamp(0, 64) << 1,
			instrument_volume: 64,
			loop_start,
			loop_end,
			file_name,
			sample_offset,
			packing: packing[0],
			flags,
			c4_speed,
			..SampleNative::default()
		})))
	}

	fn load_adlib_sample<'a>(
		_file: &mut File,
		_data_index: usize,
		_sample_type: u8,
	) -> Result<Option<Rc<dyn Sample + 'a>>, LoaderError>
	{
		Err(LoaderError::InvalidFile)
	}
}

impl ModuleLoader for ScreamTracker3<'_>
{
	fn load_file<'a>(file: &mut File) -> Result<ModuleFile<'a>, LoaderError>
	{
		// Load the file's header
		let mut header = Self::load_header(file)?;
		// Load the samples in using the offsets from the header and fill them out into a new Box
		let sample_offsets = header.sample_offsets.as_ref().unwrap();
		let mut samples = Box::new_uninit_slice(header.sample_count as usize);
		for (index, sample) in samples.iter_mut().enumerate() {
			// The offsets are stored in the file divided by 16, so we have to undo that before using them
			let offset = sample_offsets[index] << 4;
			file.seek(SeekFrom::Start(offset as u64))?;
			*sample = MaybeUninit::new(Self::load_sample(file, index)?);
		}
		let samples = unsafe { samples.assume_init() };
		// Calculate the number of channels present, defauting to 32 if all are present
		header.channels = 32;
		for (idx, channel_setting) in header.channel_settings.iter().enumerate() {
			// If this channel is disabled, note the index and terminate the search
			if (channel_setting & (1 << 7)) != 0 {
				header.channels = idx as u8;
				break;
			}
		}
		// Load the patterns in using the offsets from the header and fill them out into a new Box
		let pattern_offsets = header.pattern_offsets.as_ref().unwrap();
		let mut patterns = Box::new_uninit_slice(header.pattern_count as usize);
		for (index, pattern) in patterns.iter_mut().enumerate() {
			// The offsets are stored in the file divided by 16, so we have to undo that before using them
			let offset = pattern_offsets[index] << 4;
			file.seek(SeekFrom::Start(offset as u64))?;
			*pattern = MaybeUninit::new(Self::load_pattern(file, header.channels)?);
		}
		let patterns = unsafe { patterns.assume_init() };
		// Finally load in the sample data for the samples, and set up the resulting ModuleFile
		let sample_data = Self::load_sample_data(file, &header, samples.as_ref())?;

		Ok(ModuleFile::new(
			ModuleType::S3m,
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
		let mut name = [0; 28];
		file.read_exact(&mut name)?;
		let end_index = name.iter().position(|&chr| chr == 0).unwrap_or(name.len());
		let name = name[0..end_index]
			.iter()
			.map(|&chr| DOS_CHARSET[chr as usize])
			.collect();
		// Read the first magic byte
		let mut s3m_magic1 = [0];
		file.read_exact(&mut s3m_magic1)?;
		// Read the file type field next
		let mut file_type = [0];
		file.read_exact(&mut file_type)?;
		// Read a couple bytes we don't care about next
		let mut dont_care = [0; 2];
		file.read_exact(&mut dont_care)?;
		// Now read in the counts for the number of orders, samples and patterns
		let mut count = [0; 2];
		file.read_exact(&mut count)?;
		let order_count = u16::from_le_bytes(count);
		file.read_exact(&mut count)?;
		let sample_count = u16::from_le_bytes(count);
		file.read_exact(&mut count)?;
		let pattern_count = u16::from_le_bytes(count);
		// Read in the header flags next
		let mut flags = [0; 2];
		file.read_exact(&mut flags)?;
		let raw_flags = u16::from_le_bytes(flags);
		// Now the file versioning data - which version of Scream Tracker 3 it was created with and to what format spec
		let mut version = [0; 2];
		file.read_exact(&mut version)?;
		let creation_version = u16::from_le_bytes(version);
		file.read_exact(&mut version)?;
		let format_version = u16::from_le_bytes(version);
		// Now read the main magic number
		let mut s3m_magic2 = [0; 4];
		file.read_exact(&mut s3m_magic2)?;
		// Now read out the global configs
		let mut global_volume = [0];
		file.read_exact(&mut global_volume)?;
		let mut initial_speed = [0];
		file.read_exact(&mut initial_speed)?;
		let mut initial_tempo = [0];
		file.read_exact(&mut initial_tempo)?;
		let mut master_volume = [0];
		file.read_exact(&mut master_volume)?;
		// Read a bunch more data we don't care about next
		let mut dont_care = [0; 10];
		file.read_exact(&mut dont_care)?;
		// Read out the pointer to special custom data
		let mut special = [0; 2];
		file.read_exact(&mut special)?;
		// Finally, read out the channel settings
		let mut channel_settings = [0; 32];
		file.read_exact(&mut channel_settings)?;

		// Validate various important header values are good and proper
		if s3m_magic1 != *b"\x1a" ||
			file_type[0] != 16 ||
			!(1..=2).contains(&format_version) ||
			s3m_magic2 != S3M_HEADER_MAGIC
		{
			return Err(LoaderError::InvalidFile);
		}

		// Unpack the file flags
		let mut flags = HeaderFlags::none();
		if (raw_flags & (1 << 2)) != 0 {
			flags |= HeaderFlags::AmigaSlides;
		}
		if (raw_flags & (1 << 4)) != 0 {
			flags |= HeaderFlags::AmigaLimits;
		}
		if creation_version < 0x1320 && (raw_flags & (1 << 6)) != 0 {
			flags |= HeaderFlags::FastSlides;
		}

		// Now we know things are okay, read in the orders
		let mut orders = unsafe { Box::new_zeroed_slice(order_count as usize).assume_init() };
		file.read_exact(&mut orders)?;
		// Now read the aligned sample and pattern offsets
		let mut sample_offsets = unsafe { Box::new_zeroed_slice(sample_count as usize).assume_init() };
		for offset in sample_offsets.iter_mut() {
			let mut sample_offset = [0; 2];
			file.read_exact(&mut sample_offset)?;
			*offset = u16::from_le_bytes(sample_offset) as u32;
		}
		let mut pattern_offsets = unsafe { Box::new_zeroed_slice(pattern_count as usize).assume_init() };
		for offset in pattern_offsets.iter_mut() {
			let mut pattern_offset = [0; 2];
			file.read_exact(&mut pattern_offset)?;
			*offset = u16::from_le_bytes(pattern_offset) as u32;
		}
		// If we have default panning data provided, get it out from the file
		let panning = if dont_care[1] == 0xfc {
			let mut panning = unsafe { Box::new_zeroed_slice(32).assume_init() };
			for entry in panning.iter_mut() {
				let mut value = [0];
				file.read_exact(&mut value)?;
				let value = value[0];
				// Decode the default panning entry to our internal representation
				*entry = if (value & (1 << 5)) != 0 {
					// The actual default panning position is stored entirely in the bottom 4 bits, so
					// replicate that up to the upper bits to generate a full panning value
					(((value & 0x0f) << 4) | (value & 0x0f)) as u16
				} else {
					128
				};
			}
			Some(panning)
		} else {
			None
		};

		Ok(Header {
			name,
			sample_count,
			pattern_count,
			// The channel count will be created by the controlling code in the file reader
			orders,
			panning,
			flags,
			creation_version,
			format_version,
			sample_offsets: Some(sample_offsets),
			pattern_offsets: Some(pattern_offsets),

			file_type: file_type[0],
			global_volume: global_volume[0],
			initial_speed: initial_speed[0],
			initial_tempo: initial_tempo[0],
			master_volume: master_volume[0],
			channel_settings,

			..Header::default()
		})
	}

	fn load_sample<'a>(file: &mut File, data_index: usize) -> Result<Option<Rc<dyn Sample + 'a>>, LoaderError>
	{
		// Start by reading the sample type byte
		let mut sample_type = [0];
		file.read_exact(&mut sample_type)?;
		let sample_type = sample_type[0];
		match sample_type {
			// A type of 0 is used for samples that are intentionally missing
			0 => Ok(None),
			// If this is a type 1 header, it's a normal old-fashioned simple sample
			1 => Self::load_native_sample(file, data_index, sample_type),
			// Everything else is an Adlib sample
			_ => Self::load_adlib_sample(file, data_index, sample_type),
		}
	}

	fn load_pattern(file: &mut File, channels: u8) -> Result<Option<Pattern>, LoaderError>
	{
		// Allocate all the storage needed for this pattern, and mark the outer box as initialised
		let mut commands = Box::new_uninit_slice(channels as usize);
		for channel in commands.iter_mut() {
			*channel = MaybeUninit::new(Box::new_uninit_slice(64));
		}
		let mut commands = unsafe { commands.assume_init() };

		// Read out the length of the packed pattern data
		let mut length = [0; 2];
		file.read_exact(&mut length)?;
		let length = u16::from_le_bytes(length) as u32;

		// Now start working through the packed data, making sure not to read more than `length` bytes
		let check_length = |offset: u32| {
			if offset > length {
				Err(LoaderError::InvalidFile)
			} else {
				Ok(())
			}
		};
		let mut offset = 0;
		let mut row = 0;
		while row < 64 && offset < length {
			// Read the control byte ("what")
			let mut control_byte = [0];
			file.read_exact(&mut control_byte)?;
			let control_byte = control_byte[0];
			offset += 1;
			check_length(offset)?;
			// If the command byte is 0, this row has concluded, so continue to the next
			if control_byte == 0 {
				row += 1;
				continue;
			}

			// Extract out which channel this command is for
			let channel = control_byte & 0x1f;
			// If there is a note and sample, read and unpack them - otherwise synthesise dummy values
			let (note, sample) = if (control_byte & (1 << 5)) != 0 {
				let mut note_sample = [0; 2];
				file.read_exact(&mut note_sample)?;
				offset += 2;
				check_length(offset)?;
				(note_sample[0], note_sample[1])
			} else {
				(0xff, 0)
			};
			// If there is a volume, read and unpack it
			let volume = if (control_byte & (1 << 6)) != 0 {
				let mut volume = [0];
				file.read_exact(&mut volume)?;
				offset += 1;
				check_length(offset)?;
				Some(volume[0])
			} else {
				None
			};
			// If there is an effect and parameter, read and unpack them - otherwise again synthesise dummy values
			let (effect, param) = if (control_byte & (1 << 7)) != 0 {
				let mut effect_param = [0; 2];
				file.read_exact(&mut effect_param)?;
				offset += 2;
				check_length(offset)?;
				(effect_param[0], effect_param[1])
			} else {
				(0, 0)
			};
			// If the channel is a valid channel, store the results of that
			if channel < channels {
				commands[channel as usize][row] =
					MaybeUninit::new(Command::from_s3m_data(note, sample, volume, effect, param));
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
		header: &Header,
		samples: &[Option<Rc<dyn Sample>>],
	) -> Result<Box<[SampleAllocation]>, LoaderError>
	{
		// Allocate storage for the sample data
		let mut sample_data = Box::new_uninit_slice(samples.len());
		for (sample, sample_data) in samples.iter().zip(sample_data.iter_mut()) {
			let Some(sample) = sample else {
				continue;
			};
			// Compute the total sample length (16-bit samples have twice as much data as indicated by this)
			let is16Bit = sample.is_16_bit();
			let length = sample.length() << is16Bit as usize;
			// If the length is valid and this is a native sample
			if length != 0 && sample.sample_type() == SampleType::Native(1) {
				// The offset is stored in the file divided by 16, so we have to undo that before using it
				let offset = sample.data_offset() << 4;
				file.seek(SeekFrom::Start(offset as u64))?;
				// Allocate data for this sample and read it in
				let mut sample = Rc::new_zeroed_slice(length);
				let pcm_data = unsafe { Rc::make_mut(&mut sample).assume_init_mut() };
				file.read_exact(pcm_data)?;
				// Convert the 16-bit sample from LE to NE
				if is16Bit {
					// Convert the PCM data to a buffer of u16's to loop through
					let pcm_data =
						unsafe { slice::from_raw_parts_mut(pcm_data.as_mut_ptr() as *mut u16, pcm_data.len() >> 1) };
					for sample in pcm_data.iter_mut() {
						*sample = u16::from_le_bytes(sample.to_ne_bytes());
					}
				}
				// If this is a v2 S3M file, samples are stored in the wrong sign system for our mixer
				// Simply xor'ing the sign bit will correct the samples to be the right kind of signed
				// as this operation is identical to subtracting i8::MIN or i16::MIN from the sample
				if header.format_version == 2 {
					// Is this a 16- or 8-bit sample?
					if is16Bit {
						// Convert the PCM data to a buffer of u16's to loop through
						let pcm_data = unsafe {
							slice::from_raw_parts_mut(pcm_data.as_mut_ptr() as *mut u16, pcm_data.len() >> 1)
						};
						for sample in pcm_data.iter_mut() {
							*sample ^= 1 << 15;
						}
					} else {
						// Samples are already as u8's, so just loop through them
						for sample in pcm_data.iter_mut() {
							*sample ^= 1 << 7;
						}
					}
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
			Self::InvalidS3M => write!(fmt, "Invalid S3M file"),
		}
	}
}

#[cfg(test)]
mod tests
{
	include!("tests/s3m.rs");
}
