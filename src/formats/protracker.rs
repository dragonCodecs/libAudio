// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fmt::{self, Display};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;

use crate::FileInfo;
use crate::tracker::{DecoderContext, Error as ModuleError, ModuleFile, ModuleHeader, ModuleLoader};

pub struct Protracker
{
	file_info: FileInfo,
	decoder_ctx: Box<DecoderContext>,
}

pub enum Error
{
	Io(io::Error),
	Module(ModuleError),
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

impl Protracker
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
		// XXX: Need to ask the decoder context for this..
		let info = FileInfo::default();
		Ok(Self {
			file_info: info,
			decoder_ctx: ctx,
		})
	}

	pub fn is_mod(file: &mut File) -> bool
	{
		// Seek to where the magic marker should be and try and read it
		let mut mod_magic = [0; 4];
		if let Ok(position) = file.seek(SeekFrom::Start((30 * 31) + 150)) &&
			position == (30 * 31) + 150 &&
			file.read_exact(&mut mod_magic).is_ok()
		{
			// Now try and match the magic number against one of the possible magics above
			mod_magic == MOD_MAGIC_MK_ORIG ||
				mod_magic == MOD_MAGIC_MK_PRO_TRACKER_2_3 ||
				mod_magic == MOD_MAGIC_MK_ALT ||
				mod_magic == MOD_MAGIC_NEW_TRACKER ||
				mod_magic == MOD_MAGIC_CD81 ||
				mod_magic == MOD_MAGIC_OKTAMED
		} else {
			false
		}
	}

	pub fn file_info(&self) -> &FileInfo
	{
		&self.file_info
	}

	pub fn playback_buffer(&self) -> &[u8]
	{
		&self.decoder_ctx.as_ref().playback_buffer
	}
}

impl ModuleLoader for Protracker
{
	fn load_file(file: &mut File) -> Result<ModuleFile, ModuleError>
	{
		let header = Self::load_header(file)?;

		Ok(ModuleFile::new(header))
	}

	fn load_header(file: &mut File) -> Result<ModuleHeader, ModuleError>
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
		let mut orders = unsafe { Box::new_zeroed_slice(usize::max(header[0] as usize, 128)).assume_init() };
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

		Ok(ModuleHeader {
			name: name.to_owned(),
			remark: "".to_owned(),
			sample_count: samples,
			instrument_count: 0,
			pattern_count: 0,
			channels,
			orders,
			panning: Box::new([]),

			restart_pos,
		})
	}
}

impl From<io::Error> for Error
{
	fn from(error: io::Error) -> Self
	{
		Self::Io(error)
	}
}

impl From<ModuleError> for Error
{
	fn from(error: ModuleError) -> Self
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
