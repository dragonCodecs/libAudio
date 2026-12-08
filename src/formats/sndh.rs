// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fmt::{self, Display};
use std::fs::File;
use std::io;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use crate::emulator::atari_ste::{self, AtariSTe};
use crate::sndh::loader::SndhLoader;
use crate::sndh::{ice_decrunch, loader};
use crate::{FileInfo, console};

pub struct Sndh<'a>
{
	file_info: FileInfo,
	decoder_ctx: Box<DecoderContext<'a>>,
}

struct DecoderContext<'a>
{
	playback_buffer: Box<[u8]>,
	emulator: AtariSTe<'a>,
	total_playback_samples: usize,
	generated_samples: usize,
	eof: bool,
}

#[cfg_attr(test, derive(Debug))]
pub enum Error
{
	Io(io::Error),
	Loader(loader::Error),
	Decruncher(ice_decrunch::Error),
	InvalidSNDH,
	InitFailure,
	EmulationFailure,
	EndOfFile,
}

const ICE_PACK_MAGIC: [u8; 4] = *b"ICE!";
const SNDH_MAGIC: [u8; 4] = *b"SNDH";

impl Sndh<'_>
{
	pub fn open_read<P>(file_name: P) -> Result<Self, Error>
	where
		P: Into<PathBuf>,
	{
		// Try to open the requested file, and validate it as a probably valid SNDH
		let mut file = File::open(file_name.into())?;
		if !Self::is_sndh(&mut file) {
			return Err(Error::InvalidSNDH);
		}
		// Create the decoding context
		let mut ctx = Box::new(DecoderContext::new());
		// Load the SNDH and get the data ready for use
		let mut loader = SndhLoader::new(&mut file)?;

		let metadata = loader.metadata();

		// Copy the metadata for this SNDH into the [`FileInfo`]
		let mut info = FileInfo {
			sample_rate: atari_ste::SAMPLE_RATE,
			..FileInfo::default()
		};
		metadata.load_file_info(&mut info);
		// If there was a total play length set as a result, convert that into a total samples count
		if info.total_time != 0 {
			// If the total play time is set by the frame time info, then use that more directly to calc this
			if !metadata.tune_frame_counts().is_empty() {
				// Extract the frame count for the tune to play
				ctx.total_playback_samples =
					metadata.tune_frame_counts()[metadata.default_tune() as usize - 1] as usize;
				// Convert that into samples by factoring the sample rate against the number of
				// samples per "frame" (timer cadence)
				ctx.total_playback_samples *= (atari_ste::SAMPLE_RATE / metadata.timer_frequency() as u32) as usize;
			} else {
				ctx.total_playback_samples = info.total_time as usize * atari_ste::SAMPLE_RATE as usize;
			}
		}
		// Tell the emulator which timer this tune uses, and at what rate
		ctx.emulator
			.configure_timer(metadata.timer(), metadata.timer_frequency());
		// Try to copy the decrunched SNDH data into the Atari STe's memory
		ctx.emulator.copy_to_ram(loader.decruncher_mut())?;
		// Having done that, set up to play the first subtune in the file
		if !ctx.emulator.init(0) {
			ctx.emulator.display_cpu_state();
			console::error!("Error while setting up emulator for SNDH file");
			return Err(Error::InitFailure);
		}

		Ok(Self {
			file_info: info,
			decoder_ctx: ctx,
		})
	}

	pub fn is_sndh(file: &mut File) -> bool
	{
		// Try to read the Pack Ice and SNDH magic numbers from the file
		let mut ice_pack_magic = [0; 4];
		let mut sndh_magic = [0; 4];
		if file.read_exact(&mut ice_pack_magic).is_ok() &&
			let Ok(position) = file.seek(SeekFrom::Current(8)) &&
			position == 12 &&
			file.read_exact(&mut sndh_magic).is_ok() &&
			let Ok(position) = file.seek(SeekFrom::Start(0)) &&
			position == 0
		{
			// All packed SNDH files begin with "ICE!" and this is the test
			// that the Linux/Unix Magic Numbers system does too, so
			// it will always work. All unpacked SNDH files start with 'SDNH' at offset 12.
			ice_pack_magic == ICE_PACK_MAGIC || sndh_magic == SNDH_MAGIC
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
		if ctx.eof {
			return Err(Error::EndOfFile);
		}
		// Calculate how many samples should be filled in this buffer
		let samples = usize::min(ctx.total_playback_samples - ctx.generated_samples, buffer.len() / 2);
		// Fill the sample buffer as much as we can
		for offset in 0..samples {
			// Advance the emulator state till we get a new sample out
			while !ctx.emulator.sample_ready() {
				if !ctx.emulator.advance_clock() {
					// If something went wrong while emulating the machine, display the
					// crash state to allow debugging
					ctx.emulator.display_cpu_state();
					return Err(Error::EmulationFailure);
				}
			}
			let index = offset * 2;
			buffer[index..index + 2].copy_from_slice(&ctx.emulator.read_sample().to_ne_bytes());
		}
		// Update the total number of samples generated so far with how many more we made this call
		ctx.generated_samples += samples;
		// If we've now generated all the samples this song calls for, mark us done
		if ctx.total_playback_samples == ctx.generated_samples {
			ctx.eof = true;
		}
		// Return how much we filled the buffer by
		Ok(samples * 2)
	}

	pub fn playback_buffer(&self) -> &[u8]
	{
		&self.decoder_ctx.as_ref().playback_buffer
	}
}

impl Drop for Sndh<'_>
{
	fn drop(&mut self)
	{
		let ctx = self.decoder_ctx.as_mut();
		// Make sure to cleanly deinitialise the tune
		ctx.emulator.exit();
	}
}

impl DecoderContext<'_>
{
	pub fn new() -> Self
	{
		Self {
			playback_buffer: unsafe { Box::new_zeroed_slice(8192).assume_init() },
			emulator: AtariSTe::new(),
			total_playback_samples: 0,
			generated_samples: 0,
			eof: false,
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

impl From<loader::Error> for Error
{
	fn from(error: loader::Error) -> Self
	{
		Self::Loader(error)
	}
}

impl From<ice_decrunch::Error> for Error
{
	fn from(error: ice_decrunch::Error) -> Self
	{
		Self::Decruncher(error)
	}
}

impl Display for Error
{
	fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result
	{
		match self {
			Self::Io(error) => write!(fmt, "I/O error: {error}"),
			Self::Loader(error) => write!(fmt, "Loader error: {error}"),
			Self::Decruncher(error) => write!(fmt, "Decruncher error: {error}"),
			Self::InvalidSNDH => write!(fmt, "Invalid SNDH file"),
			Self::InitFailure => write!(fmt, "Initialisation failed"),
			Self::EmulationFailure => write!(fmt, "Emulation failure while playing SNDH file"),
			Self::EndOfFile => write!(fmt, "End of SNDH file reached"),
		}
	}
}

#[cfg(test)]
mod tests
{
	include!("tests/sndh.rs");
}
