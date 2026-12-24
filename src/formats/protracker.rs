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
	Command, DecoderContext, Header, LoaderError, MixerError, ModuleFile, ModuleLoader, ModuleType, Pattern, Sample,
	SampleAllocation, SampleFlags, SampleNative,
};

pub struct Protracker<'a>
{
	decoder_ctx: Box<DecoderContext<'a>>,
}

#[cfg_attr(test, derive(Debug))]
pub enum Error
{
	Io(io::Error),
	Module(LoaderError),
	InvalidMOD,
}

const MOD_MAGIC_MK_ORIG: [u8; 4] = *b"M.K.";
const MOD_MAGIC_MK_PRO_TRACKER_2_3: [u8; 4] = *b"M!K!";
const MOD_MAGIC_MK_ALT: [u8; 4] = *b"M&K!";
const MOD_MAGIC_NEW_TRACKER: [u8; 4] = *b"N.T.";
const MOD_MAGIC_CD81: [u8; 4] = *b"CD81";
const MOD_MAGIC_OKTAMED: [u8; 4] = *b"OKTA";
const MOD_MAGIC_STARTREKKER: [u8; 3] = *b"FLT";
const MOD_MAGIC_CHN: [u8; 3] = *b"CHN";
const MOD_MAGIC_CH: [u8; 2] = *b"CH";
const MOD_MAGIC_TDZ: [u8; 3] = *b"TDZ";
const MOD_MAGIC_16_CHANNEL: [u8; 4] = *b"16CH";
const MOD_MAGIC_32_CHANNEL: [u8; 4] = *b"32CH";

impl Protracker<'_>
{
	pub fn open_read<P>(file_name: P) -> Result<Self, Error>
	where
		P: Into<PathBuf>,
	{
		// Try to open the requested file, and validate it as a probably valid MOD
		let mut file = File::open(file_name.into())?;
		if !Self::is_mod(&mut file) {
			return Err(Error::InvalidMOD);
		}
		// Create the decoding context from the file contents
		let ctx = Box::new(DecoderContext::new_for::<Protracker>(file)?);
		Ok(Self {
			decoder_ctx: ctx,
		})
	}

	pub fn is_mod(file: &mut File) -> bool
	{
		// Seek to where the magic marker should be and try and read it
		let mut mod_magic = [0; 4];
		if let Ok(position) = file.seek(SeekFrom::Start((30 * 31) + 150)) &&
			position == (30 * 31) + 150 &&
			file.read_exact(&mut mod_magic).is_ok() &&
			let Ok(position) = file.seek(SeekFrom::Start(0)) &&
			position == 0
		{
			// Now try and match the magic number against one of the possible magics above
			mod_magic == MOD_MAGIC_MK_ORIG ||
				mod_magic == MOD_MAGIC_MK_PRO_TRACKER_2_3 ||
				mod_magic == MOD_MAGIC_MK_ALT ||
				mod_magic == MOD_MAGIC_NEW_TRACKER ||
				mod_magic == MOD_MAGIC_CD81 ||
				mod_magic == MOD_MAGIC_OKTAMED ||
				(*mod_magic[0..3].as_array::<3>().unwrap() == MOD_MAGIC_STARTREKKER &&
					(b'4'..=b'9').contains(&mod_magic[3])) ||
				(*mod_magic[1..4].as_array::<3>().unwrap() == MOD_MAGIC_CHN && (b'4'..=b'9').contains(&mod_magic[0])) ||
				(*mod_magic[2..4].as_array::<2>().unwrap() == MOD_MAGIC_CH &&
					(b'1'..=b'3').contains(&mod_magic[0]) &&
					mod_magic[1].is_ascii_digit()) ||
				(*mod_magic[0..3].as_array::<3>().unwrap() == MOD_MAGIC_TDZ && (b'4'..=b'9').contains(&mod_magic[3])) ||
				mod_magic == MOD_MAGIC_16_CHANNEL ||
				mod_magic == MOD_MAGIC_32_CHANNEL
		} else {
			// Probbaly not a MOD, but just as likely with the above tests that it is..
			// so we can't do old ProTracker MODs with 15 samples and can't take the auto-detect tests 100% seriously.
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

impl ModuleLoader for Protracker<'_>
{
	fn load_file<'a>(file: &mut File) -> Result<ModuleFile<'a>, LoaderError>
	{
		// Load the file's header and reset to just before the sample headers
		let mut header = Self::load_header(file)?;
		file.seek(SeekFrom::Start(20))?;
		// Load the samples in and fill them out into a new Box
		let mut samples = Box::new_uninit_slice(header.sample_count as usize);
		for (index, sample) in samples.iter_mut().enumerate() {
			*sample = MaybeUninit::new(Self::load_sample(file, index)?);
		}
		let samples = unsafe { samples.assume_init() };
		// Skip back past the file header we already consumed so we can read patterns
		file.seek(SeekFrom::Current(
			130 + if header.sample_count != 15 {
				4
			} else {
				0
			},
		))?;
		// Count the number of patterns actually present and adjust the header pattern count
		header.pattern_count = header
			.orders
			// For each order in the patterns
			.iter()
			.copied()
			// If the pattern number is less than 128
			.filter(|&pattern| pattern < 128)
			// Track which is the highest value seen
			.reduce(u8::max).unwrap_or_default() as u16 +
			1;
		// Load in the patterns and fill them out into a new Box
		let mut patterns = Box::new_uninit_slice(header.pattern_count as usize);
		for pattern in patterns.iter_mut() {
			*pattern = MaybeUninit::new(Self::load_pattern(file, header.channels)?);
		}
		let patterns = unsafe { patterns.assume_init() };
		// Finally load in the sample data for the samples, and set up the resulting ModuleFile
		let sample_data = Self::load_sample_data(file, &header, samples.as_ref())?;
		Ok(ModuleFile::new(
			ModuleType::Mod,
			header,
			samples,
			patterns,
			Box::default(),
			sample_data,
			56,
			7040,
		))
	}

	fn load_header(file: &mut File) -> Result<Header, LoaderError>
	{
		// Read out the tune name and turn it into a string
		let mut name = [0; 20];
		file.read_exact(&mut name)?;
		let end_index = name.iter().position(|&chr| chr == 0).unwrap_or(name.len());
		let name = str::from_utf8(&name[0..end_index])?;
		// Scrub forwards to the main song header
		file.seek(SeekFrom::Current(30 * 31))?;
		let mut header = [0; 130];
		file.read_exact(&mut header)?;
		// And read the file magic number
		let mut magic = [0; 4];
		file.read_exact(&mut magic)?;

		// Extract from the header the orders, and restart position
		let mut orders = unsafe { Box::new_zeroed_slice(usize::min(header[0] as usize, 128)).assume_init() };
		orders.copy_from_slice(&header[2..2 + orders.len()]);
		let restart_pos = u8::max(header[1], 127);

		// Decode the magic number to a channel count
		let channels = match magic {
			MOD_MAGIC_MK_ORIG | MOD_MAGIC_MK_PRO_TRACKER_2_3 | MOD_MAGIC_MK_ALT | MOD_MAGIC_NEW_TRACKER => Some(4),
			MOD_MAGIC_CD81 | MOD_MAGIC_OKTAMED => Some(8),
			MOD_MAGIC_16_CHANNEL => Some(16),
			MOD_MAGIC_32_CHANNEL => Some(32),
			_ => {
				// If the magic number is for a channel count (4CHN..9CHN)
				if magic.ends_with(&MOD_MAGIC_CHN) {
					let channels = magic[0];
					if (b'4'..=b'9').contains(&channels) {
						Some(channels - b'0')
					} else {
						None
					}
				} else {
					// Otherwise split it to see if the front matches Startrekker or TDZ
					match magic.as_chunks::<3>() {
						// These 2 have channel counts between 4 and 9 inclusive
						([MOD_MAGIC_STARTREKKER], &[channels]) | ([MOD_MAGIC_TDZ], &[channels]) => {
							if (b'4'..=b'9').contains(&channels) {
								Some(channels - b'0')
							} else {
								None
							}
						},
						// It doesn't? Then split in the middle and see if we have a channel count 10 <= count < 40
						_ => match unsafe { magic.as_chunks_unchecked::<2>() }.as_array::<2>().unwrap() {
							[channels, MOD_MAGIC_CH] => {
								// Check the channel count is between 10 and 39
								if (b'1'..=b'3').contains(&channels[0]) {
									Some(((channels[0] - b'0') * 10) + (channels[1] - b'0'))
								} else {
									None
								}
							},
							_ => None,
						},
					}
				}
			},
		};
		// Unpack the channel count we got, and suplement with a default one if we didn't get a successful decode
		let (channels, samples) = match channels {
			// A Valid channel count means there are 31 samples
			Some(channels) => (channels, 31),
			// Fallback is there are 15 samples only, and 4 channels.
			None => (4, 15),
		};

		Ok(Header {
			name: name.to_owned(),
			sample_count: samples,
			channels,
			orders,

			restart_pos,

			..Header::default()
		})
	}

	fn load_sample<'a>(file: &mut File, data_index: usize) -> Result<Option<Rc<dyn Sample + 'a>>, LoaderError>
	{
		// Read out the sample name and turn it into a string
		let mut name = [0; 22];
		file.read_exact(&mut name)?;
		let end_index = name.iter().position(|&chr| chr == 0).unwrap_or(name.len());
		let name = str::from_utf8(&name[0..end_index])?;
		// Now read out the sample header
		let mut length = [0; 2];
		file.read_exact(&mut length)?;
		let length = u16::from_be_bytes(length);
		let mut fine_tune = [0];
		file.read_exact(&mut fine_tune)?;
		let mut volume = [0];
		file.read_exact(&mut volume)?;
		let mut loop_start = [0; 2];
		file.read_exact(&mut loop_start)?;
		let loop_start = u16::from_be_bytes(loop_start);
		let mut loop_end = [0; 2];
		file.read_exact(&mut loop_end)?;
		let loop_end = u16::from_be_bytes(loop_end);

		// Properly bound and unpack the loop end point, as it's given
		// relative to the loop start point in the header data
		let loop_end = if loop_start < length && loop_end > 1 {
			loop_start + loop_end
		} else {
			0
		};

		Ok(Some(Rc::new(SampleNative {
			data_index,
			name: name.to_owned(),
			length: length as u32 * 2,
			fine_tune: fine_tune[0] & 0x0f,
			volume: volume[0].clamp(0, 64) << 1,
			instrument_volume: 64,
			loop_start: loop_start as u32 * 2,
			loop_end: loop_end as u32 * 2,
			flags: if loop_end == 0 {
				SampleFlags::none()
			} else {
				SampleFlags::Loop
			},
			c4_speed: 8363,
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
				// Read 4 bytes of data and unpack it into the structure
				let mut data = [0; 4];
				file.read_exact(&mut data)?;
				commands[channel as usize][row] = MaybeUninit::new(Command::from_mod_data(data));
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
				// TODO: Handle ADPCM data here if sample starts with b"ADPCM"
				// Samples must start with the first sample bytes 0'd
				pcm_data[0] = 0;
				pcm_data[1] = 0;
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
			Self::InvalidMOD => write!(fmt, "Invalid MOD file"),
		}
	}
}

#[cfg(test)]
mod tests
{
	include!("tests/protracker.rs");
}
