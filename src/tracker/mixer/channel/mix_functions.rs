// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::slice;

use super::Channel;

pub trait MixFunctions
{
	fn mono_8bit_mix(&mut self, mix_buffer: &mut [i32], samples: usize);
	fn mono_8bit_ramp_mix(&mut self, mix_buffer: &mut [i32], samples: usize);
	fn mono_16bit_mix(&mut self, mix_buffer: &mut [i32], samples: usize);
	fn mono_16bit_ramp_mix(&mut self, mix_buffer: &mut [i32], samples: usize);

	fn stereo_8bit_mix(&mut self, mix_buffer: &mut [i32], samples: usize);
	fn stereo_8bit_ramp_mix(&mut self, mix_buffer: &mut [i32], samples: usize);
	fn stereo_16bit_mix(&mut self, mix_buffer: &mut [i32], samples: usize);
	fn stereo_16bit_ramp_mix(&mut self, mix_buffer: &mut [i32], samples: usize);
}

trait MixHelpers
{
	fn mono_8bit_sample(&self, sample_offset: u32, position: u32) -> (i16, i16);
	fn mono_16bit_sample(&self, sample_offset: u32, position: u32) -> (i16, i16);

	fn stereo_8bit_sample(&self, sample_offset: u32, position: u32) -> (i16, i16);
	fn stereo_16bit_sample(&self, sample_offset: u32, position: u32) -> (i16, i16);

	fn store_mono(
		&mut self,
		mix_buffer: &mut [i32],
		offset: usize,
		sample_left: i16,
		sample_right: i16,
		left_volume: &mut u32,
		right_volume: &mut u32,
	);

	fn ramp_mono(
		&mut self,
		mix_buffer: &mut [i32],
		offset: usize,
		sample_left: i16,
		sample_right: i16,
		left_volume: &mut u32,
		right_volume: &mut u32,
	);

	fn store_stereo(
		&mut self,
		mix_buffer: &mut [i32],
		offset: usize,
		sample_left: i16,
		sample_right: i16,
		left_volume: &mut u32,
		right_volume: &mut u32,
	);

	fn ramp_stereo(
		&mut self,
		mix_buffer: &mut [i32],
		offset: usize,
		sample_left: i16,
		sample_right: i16,
		left_volume: &mut u32,
		right_volume: &mut u32,
	);
}

macro_rules! sample_loop {
	($self:ident, $mix_buffer:ident, $samples:ident, $sample_fn:ident, $store_fn:ident) => {
		// Grab the current position in the sample we're at, along with the amount stepped each loop here
		let mut position = $self.position_low;
		let increment = $self.increment.as_i32();
		// Grab the offset we're currently at into the sample data, and unpack access to the sample buffer
		let sample_offset =
			$self.position_high << (unsafe { $self.sample.as_ref().unwrap_unchecked() }.is_stereo() as u32);
		// Grab the volume to mix the sample at
		let mut left_volume = $self.left_volume as u32;
		let mut right_volume = $self.right_volume as u32;
		// Loop through generating samples, and store them into the mix buffer
		for buffer_offset in 0..$samples {
			let (sample_left, sample_right) = $self.$sample_fn(sample_offset, position);
			$self.$store_fn(
				$mix_buffer,
				buffer_offset * 2,
				sample_left,
				sample_right,
				&mut left_volume,
				&mut right_volume,
			);
			position = position.strict_add_signed(increment);
		}
		// Store back where we ended up
		$self.position_high += position >> 16;
		$self.position_low = position & 0xffff;
		$self.left_volume = left_volume as u8;
		$self.right_volume = right_volume as u8;
	};
}

impl MixFunctions for Channel<'_>
{
	fn mono_8bit_mix(&mut self, mix_buffer: &mut [i32], samples: usize)
	{
		sample_loop!(self, mix_buffer, samples, mono_8bit_sample, store_mono);
	}

	fn mono_8bit_ramp_mix(&mut self, mix_buffer: &mut [i32], samples: usize)
	{
		sample_loop!(self, mix_buffer, samples, mono_8bit_sample, ramp_mono);
	}

	fn mono_16bit_mix(&mut self, mix_buffer: &mut [i32], samples: usize)
	{
		sample_loop!(self, mix_buffer, samples, mono_16bit_sample, store_mono);
	}

	fn mono_16bit_ramp_mix(&mut self, mix_buffer: &mut [i32], samples: usize)
	{
		sample_loop!(self, mix_buffer, samples, mono_16bit_sample, ramp_mono);
	}

	fn stereo_8bit_mix(&mut self, mix_buffer: &mut [i32], samples: usize)
	{
		sample_loop!(self, mix_buffer, samples, stereo_8bit_sample, store_stereo);
	}

	fn stereo_8bit_ramp_mix(&mut self, mix_buffer: &mut [i32], samples: usize)
	{
		sample_loop!(self, mix_buffer, samples, stereo_8bit_sample, ramp_stereo);
	}

	fn stereo_16bit_mix(&mut self, mix_buffer: &mut [i32], samples: usize)
	{
		sample_loop!(self, mix_buffer, samples, stereo_16bit_sample, store_stereo);
	}

	fn stereo_16bit_ramp_mix(&mut self, mix_buffer: &mut [i32], samples: usize)
	{
		sample_loop!(self, mix_buffer, samples, stereo_16bit_sample, ramp_stereo);
	}
}

impl MixHelpers for Channel<'_>
{
	fn mono_8bit_sample(&self, sample_offset: u32, position: u32) -> (i16, i16)
	{
		// Convert the sample data to be interpreted as i8's
		let sample_data = unsafe { self.sample_data.as_ref().unwrap_unchecked() };
		let sample_data = unsafe { slice::from_raw_parts(sample_data.as_ptr() as *const i8, sample_data.len()) };
		// Extract the sample and convert it to 16-bit for mixing, returning the result
		let sample = (sample_data[(sample_offset + (position >> 16)) as usize] as i16) << 8;
		(sample, sample)
	}

	fn mono_16bit_sample(&self, sample_offset: u32, position: u32) -> (i16, i16)
	{
		// Convert the sample data to be interpeted as i16's
		let sample_data = unsafe { self.sample_data.as_ref().unwrap_unchecked() };
		let sample_data = unsafe { slice::from_raw_parts(sample_data.as_ptr() as *const i16, sample_data.len() >> 1) };
		// Extract the sample, returning the result
		let sample = sample_data[(sample_offset + (position >> 16)) as usize];
		(sample, sample)
	}

	fn stereo_8bit_sample(&self, sample_offset: u32, position: u32) -> (i16, i16)
	{
		// Convert the sample data to be interpreted as i8's
		let sample_data = unsafe { self.sample_data.as_ref().unwrap_unchecked() };
		let sample_data = unsafe { slice::from_raw_parts(sample_data.as_ptr() as *const i8, sample_data.len()) };
		// Calculate the stereo position for the sample pair
		let offset = (sample_offset + ((position >> 16) << 1)) as usize;
		// Extract the sample pair and convert them to 16-bit for mixing, returning the result
		((sample_data[offset] as i16) << 8, (sample_data[offset + 1] as i16) << 8)
	}

	fn stereo_16bit_sample(&self, sample_offset: u32, position: u32) -> (i16, i16)
	{
		// Convert the sample data to be interpeted as i16's
		let sample_data = unsafe { self.sample_data.as_ref().unwrap_unchecked() };
		let sample_data = unsafe { slice::from_raw_parts(sample_data.as_ptr() as *const i16, sample_data.len() >> 1) };
		// Calculate the stereo position for the sample pair
		let offset = (sample_offset + ((position >> 16) << 1)) as usize;
		// Extract the sample pair and return the result
		(sample_data[offset], sample_data[offset + 1])
	}

	fn store_mono(
		&mut self,
		mix_buffer: &mut [i32],
		offset: usize,
		sample_left: i16,
		sample_right: i16,
		left_volume: &mut u32,
		right_volume: &mut u32,
	)
	{
		mix_buffer[offset] += sample_right as i32 * (*right_volume << 4) as i32;
		mix_buffer[offset + 1] += sample_left as i32 * (*left_volume << 4) as i32;
	}

	fn ramp_mono(
		&mut self,
		mix_buffer: &mut [i32],
		offset: usize,
		sample_left: i16,
		sample_right: i16,
		left_volume: &mut u32,
		right_volume: &mut u32,
	)
	{
		*left_volume = left_volume.strict_add_signed(self.left_ramp as i32);
		*right_volume = right_volume.strict_add_signed(self.right_ramp as i32);
		self.store_mono(mix_buffer, offset, sample_left, sample_right, left_volume, right_volume);
	}

	fn store_stereo(
		&mut self,
		mix_buffer: &mut [i32],
		offset: usize,
		sample_left: i16,
		sample_right: i16,
		left_volume: &mut u32,
		right_volume: &mut u32,
	)
	{
		mix_buffer[offset] += sample_right as i32 * (*right_volume << 3) as i32;
		mix_buffer[offset + 1] += sample_left as i32 * (*left_volume << 3) as i32;
	}

	fn ramp_stereo(
		&mut self,
		mix_buffer: &mut [i32],
		offset: usize,
		sample_left: i16,
		sample_right: i16,
		left_volume: &mut u32,
		right_volume: &mut u32,
	)
	{
		*left_volume = left_volume.strict_add_signed(self.left_ramp as i32);
		*right_volume = right_volume.strict_add_signed(self.right_ramp as i32);
		self.store_stereo(mix_buffer, offset, sample_left, sample_right, left_volume, right_volume);
	}
}
