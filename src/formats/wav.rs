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
	file: File,
	file_length: u64,
	format: FormatTag,
	bits_per_sample: u16,
	data_end_offset: u64,
}

#[repr(u16)]
enum FormatTag
{
	Pcm = 1,
	Adpcm = 2,
	IeeeFloat = 3,
}

pub enum Error
{
	Io(io::Error),
	InvalidWAV,
	EndOfFile,
}

const FORMAT_CHUNK: [u8; 4] = *b"fmt ";
const DATA_CHUNK: [u8; 4] = *b"data";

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
		// Create an initial FileInfo
		let mut info = FileInfo::default();
		// Figure out how long the file is exactly
		let file_length = file.metadata()?.len();

		// As we already know (because of `is_wav`) that there's a RIFF header for a WAVE file,
		// start by reading out the RIFF chunk's length, validating it, and then skipping to the
		// end of the RIFF chunk where a new chunk should start, and shouuld be a format chunk.
		// NB: No WAV file can actually be bigger than 4GiB!
		file.seek(SeekFrom::Start(4))?;
		let mut chunk_length = [0; 4];
		file.read_exact(&mut chunk_length)?;
		if u32::from_le_bytes(chunk_length) as u64 > file_length.saturating_sub(8) {
			return Err(Error::InvalidWAV);
		}
		file.seek(SeekFrom::Current(4))?;
		// Create the decoder context and use that to find the format chunk
		let mut ctx = Box::new(DecoderContext::new(file, file_length));
		ctx.skip_to_chunk(FORMAT_CHUNK)?;
		// Read out and validate the chunk's length
		ctx.file.read_exact(&mut chunk_length)?;
		let chunk_length = u32::from_le_bytes(chunk_length);
		let offset = ctx.file.stream_position()?;
		if chunk_length < 16 || chunk_length as u64 > file_length.saturating_sub(offset) {
			return Err(Error::InvalidWAV);
		}
		// Now read out the format chunk's data
		ctx.read_format(&mut info)?;
		// If there are any bytes left in this chunk (eg, because it's an extended WAV file), skip them
		ctx.file.seek(SeekFrom::Current(chunk_length as i64 - 16))?;

		// Now locate the data chunk and consume + validate its length field
		ctx.skip_to_chunk(DATA_CHUNK)?;
		let mut chunk_length = [0; 4];
		ctx.file.read_exact(&mut chunk_length)?;
		let chunk_length = u32::from_le_bytes(chunk_length);
		let offset = ctx.file.stream_position()?;
		if chunk_length as u64 > file_length.saturating_sub(offset) {
			return Err(Error::InvalidWAV);
		}

		// Finally, calculate the total time for this track and where the end of the data chunk should be
		info.total_time = {
			let mut total_time = chunk_length / info.channels as u32;
			total_time /= ctx.bits_per_sample as u32 / 8;
			total_time / info.sample_rate
		} as u64;
		ctx.data_end_offset = chunk_length as u64 + offset;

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
			// All valid WAV files are RIFF files, and in their RIFF headers should be found
			// the WAVE file format ID - both denoted by their FourCCs.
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
	pub fn new(file: File, file_length: u64) -> Self
	{
		Self {
			playback_buffer: unsafe { Box::new_zeroed_slice(8192).assume_init() },
			file,
			file_length,
			format: FormatTag::Pcm,
			bits_per_sample: 16,
			data_end_offset: 0,
		}
	}

	pub fn skip_to_chunk(&mut self, chunk_name: [u8; 4]) -> Result<(), Error>
	{
		// First read out the current chunk's FourCC tag
		let mut chunk_tag = [0; 4];
		self.file.read_exact(&mut chunk_tag)?;

		// Now get where we are in the file, and make sure that each read doesn't wind up blowing the file size
		let mut offset = self.file.stream_position()?;
		while chunk_tag != chunk_name && offset < self.file_length {
			// Extract the chunk's length
			let mut chunk_length = [0; 4];
			self.file.read_exact(&mut chunk_length)?;
			// Make sure the length does not exceed the file's size
			let chunk_length = u32::from_le_bytes(chunk_length);
			if chunk_length as u64 > self.file_length - offset {
				return Err(Error::InvalidWAV);
			}
			// Otherwise seek past this chunk
			self.file.seek(SeekFrom::Current(chunk_length as i64))?;
			// Read the new chunk tag and update our offset tally
			self.file.read_exact(&mut chunk_tag)?;
			offset += chunk_length as u64 + 8;
		}
		// Return if we got a match as an Err or Ok
		(chunk_tag == chunk_name).ok_or(Error::InvalidWAV)
	}

	pub fn read_format(&mut self, info: &mut FileInfo) -> Result<(), Error>
	{
		let mut format = [0; 2];
		self.file.read_exact(&mut format)?;
		// Convert and see if this is a format we support
		self.format = u16::from_le_bytes(format).try_into()?;
		let mut channels = [0; 2];
		self.file.read_exact(&mut channels)?;
		let channels = u16::from_le_bytes(channels);
		let mut sample_rate = [0; 4];
		self.file.read_exact(&mut sample_rate)?;
		let sample_rate = u32::from_le_bytes(sample_rate);
		// We don't currently care about this one, but it must be read
		let mut average_bytes_per_second = [0; 4];
		self.file.read_exact(&mut average_bytes_per_second)?;
		// We don't currently care about this one, but it must be read
		let mut bytes_per_block = [0; 2];
		self.file.read_exact(&mut bytes_per_block)?;
		let mut bits_per_sample = [0; 2];
		self.file.read_exact(&mut bits_per_sample)?;
		self.bits_per_sample = u16::from_le_bytes(bits_per_sample);
		// Validate we got sensible values for a bunch of thing here - non-zero channels,
		// non-zero sample rate, and a bits per sample that's a valid multiple of 8.
		// We also want there to not be more than 255 channels.
		if channels == 0 ||
			channels >= 256 ||
			sample_rate == 0 ||
			self.bits_per_sample == 0 ||
			(self.bits_per_sample & 7) != 0
		{
			return Err(Error::InvalidWAV);
		}
		// Otherwise, update the FileInfo structure with the information
		info.sample_rate = sample_rate;
		info.channels = channels as u8;
		info.bits_per_sample = self.map_bps();
		Ok(())
	}

	fn map_bps(&self) -> u8
	{
		// For now, map either to 8- or 16-bit audio.. this is _not_ right, but w/e
		if self.bits_per_sample == 8 {
			8
		} else {
			16
		}
	}
}

impl TryFrom<u16> for FormatTag
{
	type Error = Error;

	fn try_from(format: u16) -> Result<Self, Error>
	{
		match format {
			1 => Ok(Self::Pcm),
			2 => Ok(Self::Adpcm),
			3 => Ok(Self::IeeeFloat),
			_ => Err(Error::InvalidWAV),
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
