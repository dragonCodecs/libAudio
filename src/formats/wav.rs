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
	input_buffer: Box<[u8]>,
	bytes_available: usize,
	bytes_used: usize,
	playback_buffer: Box<[u8]>,
	file: File,
	file_length: u64,
	format: FormatTag,
	bits_per_sample: u16,
	data_end_offset: u64,
}

trait SampleFromData<const N: usize, const M: usize>: Sized
{
	fn to_sample(data: &[u8; N]) -> [u8; M];
}

#[repr(u16)]
enum FormatTag
{
	Pcm = 1,
	Adpcm = 2,
	IeeeFloat = 3,
}

#[cfg_attr(test, derive(Debug))]
pub enum Error
{
	Io(io::Error),
	InvalidWAV,
	EndOfFile,
	UnsupportedBitsPerSample,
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
		let ctx = self.decoder_ctx.as_mut();
		// Check if we're already at the end of the file's data
		let offset = ctx.file.stream_position()?;
		if offset >= ctx.data_end_offset {
			Err(Error::EndOfFile)
		} else {
			let remaining_bytes = ctx.data_end_offset - offset;
			match ctx.format {
				FormatTag::Pcm => ctx.read_pcm_samples(buffer, remaining_bytes),
				FormatTag::Adpcm => ctx.read_adpcm_samples(buffer, remaining_bytes),
				FormatTag::IeeeFloat => ctx.read_float_samples(buffer, remaining_bytes),
			}
		}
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
			input_buffer: unsafe { Box::new_zeroed_slice(8192).assume_init() },
			bytes_available: 0,
			bytes_used: 0,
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
			if chunk_length as u64 > self.file_length - (offset + 4) {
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

	pub fn read_pcm_samples(&mut self, buffer: &mut [u8], remaining_bytes: u64) -> Result<usize, Error>
	{
		match self.bits_per_sample {
			// 8-bit sample reader
			8 => self.read_samples::<i8, 1, 1>(buffer, remaining_bytes),
			// 16-bit sample reader
			16 => self.read_samples::<i16, 2, 2>(buffer, remaining_bytes),
			// 24-bit sample reader
			24 => self.read_samples::<i16, 3, 2>(buffer, remaining_bytes),
			// 32-bit sample reader
			32 => self.read_samples::<i16, 4, 2>(buffer, remaining_bytes),
			_ => Err(Error::UnsupportedBitsPerSample),
		}
	}

	pub fn read_adpcm_samples(&mut self, _buffer: &mut [u8], _remaining_bytes: u64) -> Result<usize, Error>
	{
		todo!()
	}

	pub fn read_float_samples(&mut self, buffer: &mut [u8], remaining_bytes: u64) -> Result<usize, Error>
	{
		if self.bits_per_sample == 32 {
			self.read_samples::<f32, 4, 2>(buffer, remaining_bytes)
		} else {
			Err(Error::UnsupportedBitsPerSample)
		}
	}

	fn read_samples<T, const N: usize, const M: usize>(
		&mut self,
		buffer: &mut [u8],
		mut remaining_bytes: u64,
	) -> Result<usize, Error>
	where
		T: SampleFromData<N, M>,
	{
		// Figure out how many samples we can fit in the buffer
		let length = buffer.len();
		let samples = u64::min((length / M) as u64, remaining_bytes / N as u64) as usize;
		// Now iterate and extract samples, converting them to the output format as we go
		let mut offset = 0;
		for _ in 0..samples {
			let mut data = [0; N];
			self.copy_data_to(&mut data, remaining_bytes)?;
			buffer[offset..offset + M].copy_from_slice(&T::to_sample(&data));
			remaining_bytes -= N as u64;
			offset += M;
		}
		Ok(offset)
	}

	fn copy_data_to(&mut self, buffer: &mut [u8], remaining_bytes: u64) -> Result<(), Error>
	{
		// Read another block of data from the file if required
		let consumed = self.maybe_read_data(remaining_bytes)?;
		// Figure out how much data we have to fill the buffer with, and fill it with what we have
		let amount = usize::min(self.bytes_available - self.bytes_used, buffer.len());
		let bytes_used = self.bytes_used;
		buffer[0..amount].copy_from_slice(&self.input_buffer[bytes_used..bytes_used + amount]);
		self.bytes_used += amount;
		// If that was enough, early return
		if amount == buffer.len() {
			return Ok(());
		}
		// If not, try and get a bit more data
		self.maybe_read_data(remaining_bytes - consumed)?;
		// Copy in the remainder of the data needed to the end of the buffer
		let bytes_used = self.bytes_used;
		let length = buffer.len();
		let remainder = length - amount;
		buffer[amount..length].copy_from_slice(&self.input_buffer[bytes_used..bytes_used + remainder]);
		self.bytes_used += remainder;
		Ok(())
	}

	fn maybe_read_data(&mut self, remaining_bytes: u64) -> Result<u64, Error>
	{
		// If all the data has been consumed from the buffer, fetch a new one
		if self.bytes_used == self.bytes_available {
			// Calculate how many bytes we should be getting next, and get them
			let amount = u64::min(self.input_buffer.len() as u64, remaining_bytes) as usize;
			self.file.read_exact(&mut self.input_buffer[0..amount])?;
			// Update the tracking now we have that data
			self.bytes_available = amount;
			self.bytes_used = 0;
			Ok(amount as u64)
		} else {
			Ok(0)
		}
	}
}

impl SampleFromData<1, 1> for i8
{
	fn to_sample(data: &[u8; 1]) -> [u8; 1]
	{
		[(data[0] ^ 0x80)]
	}
}

impl SampleFromData<2, 2> for i16
{
	fn to_sample(data: &[u8; 2]) -> [u8; 2]
	{
		let sample = ((data[1] as u16) << 8) | (data[0] as u16);
		sample.to_ne_bytes()
	}
}

impl SampleFromData<3, 2> for i16
{
	fn to_sample(data: &[u8; 3]) -> [u8; 2]
	{
		let sample = ((data[2] as u16) << 8) | (data[1] as u16);
		sample.to_ne_bytes()
	}
}

impl SampleFromData<4, 2> for i16
{
	fn to_sample(data: &[u8; 4]) -> [u8; 2]
	{
		let sample = ((data[3] as u16) << 8) | (data[2] as u16);
		sample.to_ne_bytes()
	}
}

impl SampleFromData<4, 2> for f32
{
	fn to_sample(data: &[u8; 4]) -> [u8; 2]
	{
		// Convert the sample to a proper float from the input buffer
		let sample = f32::from_le_bytes(*data);
		// Scale it and then turn it into the output type
		let sample = (sample * i16::MAX as f32) as i16;
		// Convert it back to bytes to return
		sample.to_ne_bytes()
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
			Self::UnsupportedBitsPerSample => write!(fmt, "Unsupported bits per sample"),
		}
	}
}

#[cfg(test)]
mod tests
{
	include!("tests/wav.rs");
}
