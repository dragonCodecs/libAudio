// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use crate::emulator::atari_ste::AtariSTe;

pub struct Sndh<'a>
{
	decoder_ctx: Box<DecoderContext<'a>>,
}

struct DecoderContext<'a>
{
	emulator: AtariSTe<'a>,
	total_playback_samples: usize,
	generated_samples: usize,
	eof: bool,
}

pub enum Error
{
	EmulationFailure,
	EndOfFile,
}

impl Sndh<'_>
{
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
}
