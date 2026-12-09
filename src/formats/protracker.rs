// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::ffi::CStr;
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
		let name = CStr::from_bytes_until_nul(&name)?.to_string_lossy();
		// Find and read the file magic number
		file.seek(SeekFrom::Current((30 * 31) + 130))?;
		let mut magic = [0; 4];
		file.read_exact(&mut magic)?;

		Ok(ModuleHeader::new(name.into_owned(), "".to_owned(), Box::new([]), Box::new([])))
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
