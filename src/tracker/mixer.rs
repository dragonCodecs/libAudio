// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::array;

use self::channel::Channel;
use self::fixed_point::Fixed32d32;
use super::loop_scanner::LoopScanner;
use super::{Effect, EffectMod, EffectS3m, HeaderFlags, MIX_BUFFER_SIZE, MixKind, MixerError, ModuleFile, ModuleType};
use crate::FileInfo;

pub(super) mod channel;
mod fixed_point;
mod wave_tables;

pub trait ModuleMixer
{
	fn init_mixer(&mut self, info: &mut FileInfo);
	fn reset_channel_panning(&mut self);

	fn mix(&mut self, buffer: &mut [u8]) -> Result<usize, MixerError>;
	fn dc_fixing_fill(&mut self, sample_count: usize);
	fn create_stereo_mix(&mut self, sample_count: usize);
	fn mono_from_stereo(&mut self, count: usize);
	fn convert_32_to_16(&mut self, buffer: &mut [u8], sample_count: usize) -> usize;

	fn advance_tick(&mut self) -> bool;
	fn tick(&mut self) -> bool;
	fn find_free_channel(&self) -> usize;
	fn process_effects(&mut self) -> bool;
	fn handle_navigation_effects(
		&mut self,
		pattern_loop_row: Option<u16>,
		break_row: Option<u16>,
		position_jump: Option<u8>,
	) -> bool;
}

struct MixState<'a>
{
	module_type: ModuleType,
	header_flags: HeaderFlags,
	has_instruments: bool,
	sample_rate: u32,
	tick_count: u32,
	start_tick: u32,
	samples_to_mix: usize,
	min_period: u32,
	max_period: u32,
	mix_channels: MixKind,
	current_row: u16,
	speed: u8,
	tempo: u8,
	global_volume: u16,
	global_volume_slide: u8,
	pattern_delay: u8,
	frame_delay: u8,
	nna_channel: Option<Channel<'a>>,
}

trait Clip
{
	/// Applies range clamping on a value, treating it as-if signed for how the min vs max rules apply
	fn clip(self, min: Self, max: Self) -> Self;
}

impl<'a> ModuleMixer for ModuleFile<'a>
{
	fn init_mixer(&mut self, info: &mut FileInfo)
	{
		self.mix_sample_rate = info.sample_rate;
		self.mix_channels = MixKind::new(info);
		self.mix_bits_per_sample = info.bits_per_sample;
		self.speed = self.header.initial_speed;
		self.tempo = self.header.initial_tempo;
		self.tick_count = self.speed as u32;
		if self.module_type == ModuleType::It {
			self.global_volume = self.header.global_volume as u16;
		} else {
			self.global_volume = (self.header.global_volume as u16) << 1;
		}
		self.samples_per_tick = (self.mix_sample_rate * 640) / ((self.tempo as u32) << 8);
		// If we have the possibility of NNAs, allocate a full set of channels
		if !self.instruments.is_empty() {
			self.channels = Vec::from_iter((0..128).map(|_| Channel::default())).into_boxed_slice();
			self.mixer_channels = unsafe { Box::new_zeroed_slice(128).assume_init() };
		// Otherwise just allocate the number in the song as that's all we can process in this case
		} else {
			self.channels = Vec::from_iter((0..self.header.channels).map(|_| Channel::default())).into_boxed_slice();
			self.mixer_channels = unsafe { Box::new_zeroed_slice(self.header.channels as usize).assume_init() };
		}

		for channel in 0..self.header.channels as usize {
			if channel >= 64 {
				break;
			}
			self.channels[channel].channel_volume = self.header.volumes[channel];
		}

		self.rows_in_pattern = 2;
		self.reset_channel_panning();
		self.loop_scan_patterns(info);
	}

	fn reset_channel_panning(&mut self)
	{
		match self.module_type {
			ModuleType::Mod | ModuleType::Aon => {
				for (index, channel) in self.channels.iter_mut().enumerate() {
					let quad = index & 3;
					if quad == 0 || quad == 3 {
						channel.raw_panning = 64;
					} else {
						channel.raw_panning = 192;
					}
				}
			},
			ModuleType::S3m | ModuleType::It => {
				if let Some(panning) = &self.header.panning {
					for (index, channel) in self.channels[0..self.header.channels as usize].iter_mut().enumerate() {
						// Copy in the raw panning value from the initial panning array and mark the channel for
						// surround sound as appropriate
						channel.raw_panning = panning[index];
						if self.header.pan_surround[index] {
							channel.set_surround_sound();
						}
					}
				} else {
					for channel in self.channels[0..self.header.channels as usize].iter_mut() {
						channel.raw_panning = 128;
					}
				}
			},
			ModuleType::Stm => {
				for (index, channel) in self.channels.iter_mut().enumerate() {
					if index.is_multiple_of(2) {
						channel.raw_panning = 192;
					} else {
						channel.raw_panning = 64;
					}
				}
			},
			_ => {},
		}
	}

	fn mix(&mut self, buffer: &mut [u8]) -> Result<usize, MixerError>
	{
		let bytes_per_sample = (self.mix_bits_per_sample / 8) as u16 * self.mix_channels.as_u16();
		let mut max_samples = buffer.len() / bytes_per_sample as usize;

		// If we calculate we can't fit any samples in the buffer, fail gracefully
		if max_samples == 0 {
			return Err(MixerError::InsufficientBufferSpace);
		}
		// If we've played all the orders of the song and there's nothing left to play, we're done
		if self.next_order as usize >= self.header.orders.len() {
			return Err(MixerError::EndOfFile);
		}

		let mut samples_mixed = 0;
		let mut offset = 0;
		// Loop trying to mix and produce more samples to fill the buffer as requested
		while samples_mixed < max_samples {
			// If we exhausted the samples needed for the current tick, try and advance the tick
			if self.samples_to_mix == 0 {
				// XXX: Deal with song fading properly
				if !self.advance_tick() {
					// If the tick failed for some reason, quick exit the loop
					max_samples = samples_mixed;
				}
			}
			// Figure out how many samples need mixing this run through
			let count = usize::min(usize::min(self.samples_to_mix, MIX_BUFFER_SIZE), max_samples - samples_mixed);
			if count == 0 {
				break;
			}
			let mut sample_count = count;
			// Reset the sound buffer with a fill that compensates for DC offset from the previous buffer
			self.dc_fixing_fill(sample_count);
			// If we're in stereo then double the sample count
			if self.mix_channels == MixKind::Stereo {
				sample_count *= 2;
				self.create_stereo_mix(count);
			} else {
				self.create_stereo_mix(count);
				self.mono_from_stereo(count);
			}
			// Now convert the resulting 32-bit samples to 16-bit and copy them to the output
			offset += self.convert_32_to_16(&mut buffer[offset..], sample_count);
			samples_mixed += count;
			self.samples_to_mix -= count;
		}
		// If we actually mixed no samples, we hit EOF
		if samples_mixed == 0 {
			Err(MixerError::EndOfFile)
		} else {
			Ok(samples_mixed * (self.mix_bits_per_sample as usize / 8) * self.mix_channels.as_usize())
		}
	}

	fn dc_fixing_fill(&mut self, sample_count: usize)
	{
		// Reset buffer contents to 0
		self.mix_buffer[0..sample_count * 2].fill(0);
		// Work through the DC offset that's accumulated, and apply fixing factors to the buffer
		let mut dc_offset_left = self.dc_offset_left;
		let mut dc_offset_right = self.dc_offset_right;
		for offset in 0..sample_count {
			// If we've exhausted the DC offset to adjust for, we're done
			if (dc_offset_left | dc_offset_right) == 0 {
				break;
			}
			let mut offset_left = -dc_offset_left;
			let mut offset_right = -dc_offset_right;

			// Calculate the offset adjustment for this sample in the left channel
			offset_left >>= 31;
			offset_left &= 0xff;
			offset_left += dc_offset_left;
			offset_left >>= 8;
			dc_offset_left -= offset_left;

			// Calculate the offset adjustment for this sample in the right channel
			offset_right >>= 31;
			offset_right &= 0xff;
			offset_right += dc_offset_right;
			offset_right >>= 8;
			dc_offset_right -= offset_right;

			// Apply the offset adjustments to the current sample
			self.mix_buffer[offset << 1] += dc_offset_right;
			self.mix_buffer[(offset << 1) + 1] += dc_offset_left;
		}
		// Write back the offset adjustments
		self.dc_offset_left = dc_offset_left;
		self.dc_offset_right = dc_offset_right;
	}

	fn create_stereo_mix(&mut self, sample_count: usize)
	{
		// Loop through all the active mixer channels
		for &mixer_channel in self.mixer_channels[0..self.active_mixer_channels].iter() {
			// Extract the channel this maps and equates to
			let channel = &mut self.channels[mixer_channel];
			// If this channel is not in use, skip it
			if !channel.is_active() {
				continue;
			}
			// Start processing making samples for this channel
			let mut samples_mixed = 0;
			while samples_mixed < sample_count {
				// Figure out the maximum length a volume ramp can take
				let mut ramp_samples = sample_count - samples_mixed;
				let ramp_length = channel.ramp_length();
				// If the channel call for a ramp, then limit the actual ramp to the one needed
				if ramp_length > 0 && ramp_samples > ramp_length {
					ramp_samples = ramp_length;
				}
				// Calculate how many samples this mixing operation will produce
				let samples = channel.calculate_sample_count(ramp_samples);
				// If the result is for no samples, do a DC fixing fill for the volume ramp instead
				if samples == 0 {
					channel.fix_dc_offset(
						&mut self.mix_buffer[samples_mixed * 2..sample_count * 2],
						sample_count - samples_mixed,
						&mut self.dc_offset_left,
						&mut self.dc_offset_right,
					);
					// And mark the channel as having had all the samples needed mixed
					samples_mixed = sample_count;
					continue;
				}
				// If there's a volume ramp or the channel is not silent, mix the samples for the channel
				if ramp_length != 0 || !channel.is_silent() {
					channel.mix_to_buffer(&mut self.mix_buffer[samples_mixed * 2..], samples);
				}
				// Now we've mixed that many samples, update the mixing tracking
				samples_mixed += samples;
				// And update the ramp handling
				channel.update_volume_ramp(samples);
			}
		}
	}

	fn mono_from_stereo(&mut self, count: usize)
	{
		// Loop through each of the samples
		for idx in 0..count {
			// Grab the next one to use for the left and right
			let left_sample = self.mix_buffer[idx << 1];
			let right_sample = self.mix_buffer[(idx << 1) + 1];
			// Add them, divide by 2 to compute mono version of the sample
			let mono_sample = (left_sample + right_sample) >> 1;
			// Store that back in the mono slot
			self.mix_buffer[idx] = mono_sample;
		}
	}

	fn convert_32_to_16(&mut self, buffer: &mut [u8], sample_count: usize) -> usize
	{
		// Loop through all the samples to convert
		for idx in 0..sample_count {
			// Grab the next sample from the mix buffer and clamp the value range
			let sample = self.mix_buffer[idx].clamp(0xf8000001u32.cast_signed(), 0x07ffffff);
			// Now divide and convert, writing the sample to the output
			let offset = idx << 1;
			let sample = (sample >> 12) as i16;
			buffer[offset..offset + 2].copy_from_slice(&sample.to_ne_bytes());
		}
		// Return the number of bytes copied to the output buffer
		sample_count << 1
	}

	fn advance_tick(&mut self) -> bool
	{
		if !self.tick() && self.tempo == 0 {
			return false;
		}
		// Recalulate how many samples are needed for this tick
		self.samples_to_mix = (self.mix_sample_rate as usize * 640) / ((self.tempo as usize) << 8);
		self.samples_per_tick = self.samples_to_mix as u32;
		// Reset the active mixer channels
		self.active_mixer_channels = 0;
		// If we're in a track that has instruments, allow the full 128 channel usage, otherwise restrict
		// to the number of channels the song actually has
		let channels_available = if self.instruments.is_empty() {
			self.header.channels as usize
		} else {
			128
		};
		// Extract some of the mixer state needed to pass to the channels so they can know where we're at
		let mix_state = MixState::new(self);
		// Loop through each one to update it
		for (idx, channel) in self.channels[0..channels_available].iter_mut().enumerate() {
			if channel.advance_tick(&mix_state) {
				// Enable this mixer channel if the channel has something to play
				self.mixer_channels[self.active_mixer_channels] = idx;
				self.active_mixer_channels += 1;
			}
		}

		true
	}

	fn tick(&mut self) -> bool
	{
		self.tick_count += 1;
		// If this tick will push us onto the next row
		if self.tick_count >= (self.speed as u32 * (self.pattern_delay as u32 + 1)) + self.frame_delay as u32 {
			// Reset the tick and delay parameters, and make the next row the current one
			self.tick_count = 0;
			self.pattern_delay = 0;
			self.frame_delay = 0;
			self.current_row = self.next_row;
			// Check if we need to adjust which pattern we're processing
			loop {
				// If this was the last pattern, we're done
				if self.next_order as usize >= self.header.orders.len() {
					return false;
				}
				// If the next selected pattern is not the next one from the orders, adjust where we go next
				if self.current_order != self.next_order {
					self.current_order = self.next_order;
				}
				self.pattern = self.header.orders[self.current_order as usize] as u16;
				// If the selected pattern is beyond the last pattern, try the next one in the order list
				if self.pattern as usize >= self.patterns.len() {
					self.next_order += 1;
				} else {
					break;
				}
			}
			self.next_order = self.current_order;
			// If the selected pattern is not a valid pattern, we're also done
			let Some(pattern) = &self.patterns[self.pattern as usize] else {
				return false;
			};
			// Otherwise extract from the pattern how many rows there are
			self.rows_in_pattern = pattern.rows;
			// Having adjusted the pattern we're on appropriately, now see if we need to adjust the row
			if self.current_row >= self.rows_in_pattern {
				self.current_row = 0;
			}
			self.next_row = self.current_row + 1;
			// If at the end of this row, we'd end the current pattern, set up for the next pattern
			if self.next_row >= self.rows_in_pattern {
				self.next_order += 1;
				self.next_row = 0;
			}
			// Update the channels with the instructions for this pattern row
			for (idx, channel) in self.channels[0..self.header.channels as usize].iter_mut().enumerate() {
				let command = &pattern.commands[idx][self.current_row as usize];
				channel.update_from_command(command, &self.header);
				// Unpack delay effects to set the start tick properly
				if command.effect == Effect::ModExtended(EffectMod::DelaySample) ||
					command.effect == Effect::S3MExtended(EffectS3m::DelaySample)
				{
					self.start_tick = (command.param & 0x0f) as u32;
				} else {
					self.start_tick = 0;
				}
			}
		}
		// Fix speed stalls
		if self.speed == 0 {
			self.speed = 1;
		}
		self.process_effects()
	}

	fn find_free_channel(&self) -> usize
	{
		// Set up some tracking for our choices
		let mut best_index = 0;
		let mut current_weight = 64 << 16;
		let mut envelope_position = u16::MAX;

		// Start scrubbing through higher numbered channels
		for index in self.header.channels as usize..128 {
			let channel = &self.channels[index];
			// Calculate a weighting for the channel as to whether to use it
			if let Some(channel_weight) = channel.calculate_weighting() {
				// If the calculated weight is less than the current, or the channel's volume envelope is
				// more advanced than the current benchmark with and equal weight
				let channel_envelope_position = channel.volume_envelope_position();
				if channel_weight < current_weight ||
					(channel_weight == current_weight && channel_envelope_position > envelope_position)
				{
					envelope_position = channel_envelope_position;
					current_weight = channel_weight;
					best_index = index;
				}
			// As the weighting came back None, this channel must be used next
			} else {
				return index;
			}
		}
		// If we didn't find a conclusive channel, return the best index we did find
		best_index
	}

	fn process_effects(&mut self) -> bool
	{
		// Set up navigation effect tracking
		let mut position_jump = None;
		let mut break_row = None;
		let mut pattern_loop_row = None;
		// Extract some of the mixer state needed to pass to the channels so they can know where we're at
		let mut mix_state = MixState::new(self);
		// Define some storage for new note action channels to go in pending processing
		let mut nna_channels = array::from_fn::<Option<Channel<'_>>, 128, fn(usize) -> Option<Channel<'a>>>(|_| None);
		// Loop through each of the channels
		for (index, channel) in self.channels[0..self.header.channels as usize].iter_mut().enumerate() {
			// Have them process their individual effects and record any changes to the jump effects data
			channel.process_effects(
				&mut mix_state,
				&self.samples,
				&self.instruments,
				&self.sample_data,
				&mut position_jump,
				&mut break_row,
				&mut pattern_loop_row,
			);
			// Store the new note action channel result
			nna_channels[index] = mix_state.nna_channel.take();
		}
		// Process through any pending NNA channels
		for channel in nna_channels.into_iter().flatten() {
			// Start by locating a channel that's currently free above the core set
			let index = self.find_free_channel();
			// If we found one, store the channel at that position
			if index != 0 {
				self.channels[index] = channel;
			}
		}
		// Transfer back the updated mixer state we care about
		self.start_tick = mix_state.start_tick;
		self.pattern_delay = mix_state.pattern_delay;
		self.frame_delay = mix_state.frame_delay;
		self.speed = mix_state.speed;
		self.tempo = mix_state.tempo;
		self.global_volume = mix_state.global_volume;
		self.global_volume_slide = mix_state.global_volume_slide;
		// Now apply navigation effects, so tick processing steers correctly
		self.handle_navigation_effects(pattern_loop_row, break_row, position_jump)
	}

	fn handle_navigation_effects(
		&mut self,
		pattern_loop_row: Option<u16>,
		break_row: Option<u16>,
		position_jump: Option<u8>,
	) -> bool
	{
		// If this is the first tick
		if self.tick_count == 0 {
			// If we have a pattern loop to apply
			if let Some(loop_row) = pattern_loop_row {
				self.next_order = self.current_order;
				self.next_row = loop_row;
				// Adjust the next row to play by if there is a pattern delay in effect
				if self.pattern_delay != 0 {
					self.next_row += 1;
				}
			}
			// Otherwise, check to see if we need to handle an effect that jumps about
			if break_row.is_some() || position_jump.is_some() {
				// Unpack where to jump to - if there is no valid position jump, it's the next selected pattern
				let jump_order = position_jump
					.map(|position| position as u16)
					.unwrap_or(self.current_order + 1);
				// Unpack what row to go to - if there's no valid row, it's the first of the new pattern
				let target_row = break_row.unwrap_or_default();
				// It was already guaranteed by the loop scanner that this won't cause a loop, so just do it
				if jump_order != self.current_order || target_row != self.current_row {
					// Clear out any pattern loop state as we do this
					if jump_order != self.current_order {
						for channel in self.channels.iter_mut() {
							channel.reset_pattern_loop();
						}
					}
					self.next_order = jump_order;
					self.next_row = target_row;
				}
			}
		}
		true
	}
}

impl MixState<'_>
{
	pub fn new(module: &ModuleFile) -> Self
	{
		Self {
			module_type: module.module_type,
			header_flags: module.header.flags,
			has_instruments: !module.instruments.is_empty(),
			sample_rate: module.mix_sample_rate,
			tick_count: module.tick_count,
			start_tick: module.start_tick,
			samples_to_mix: module.samples_to_mix,
			min_period: module.min_period,
			max_period: module.max_period,
			mix_channels: module.mix_channels,
			current_row: module.current_row,
			speed: module.speed,
			tempo: module.tempo,
			global_volume: module.global_volume,
			global_volume_slide: module.global_volume_slide,
			pattern_delay: module.pattern_delay,
			frame_delay: module.frame_delay,
			nna_channel: None,
		}
	}

	#[must_use]
	pub fn is_first_tick(&self) -> bool
	{
		// If this is a multple of the play speed, consider it a first tick again
		// for purposes handling pattern delays and such
		self.tick_count.is_multiple_of(self.speed as u32)
	}

	#[must_use]
	pub fn is_start_tick(&self) -> bool
	{
		self.tick_count == self.start_tick
	}

	#[must_use]
	pub fn is_after_start_tick(&self) -> bool
	{
		self.tick_count > self.start_tick
	}

	pub fn apply_speed(&mut self, param: u8)
	{
		// Calculate the actual maximum speed that should be applied
		let max_speed = if matches!(self.module_type, ModuleType::It | ModuleType::S3m) {
			255
		} else {
			127
		};
		// If the parameter's reasonable, update the playback tick speed
		if (1..=max_speed).contains(&param) {
			self.speed = param;
		}
	}

	pub fn apply_tempo(&mut self, param: u8)
	{
		// If the tempo param is less than 32, then it's a tempo slide
		if param < 32 {
			// If it's more than or equal 16, then it's a slide up
			if param >= 16 {
				// Multiply the tempo change by 2 and apply it
				// making sure changes that would exceed u8::MAX only saturate to that point
				self.tempo = self.tempo.saturating_add((param & 0x0f) << 1);
			// Otherwise, it's a slide down
			} else {
				// Multiply the tempo change by 2 and apply it
				self.tempo -= (param & 0x0f) << 1;
				// Make sure we don't go under 32
				if self.tempo < 32 {
					self.tempo = 32;
				}
			}
		// Otherwise it's a raw tempo to take
		} else {
			self.tempo = param;
		}
	}
}

#[inline]
fn linear_slide_up(slide: u8) -> u32
{
	((Fixed32d32::from_positive(slide as u32) / 192).pow2() * 65536).into()
}

#[inline]
fn linear_slide_up_period(period: u32, slide: u8) -> u32
{
	// Calculate the core slide
	let slide = (Fixed32d32::from_positive(slide as u32) / 192).pow2() * 65536;
	// Scale and recenter the resulting value, converting back to an int
	(((period * slide) + 32768) / 65536).into()
}

#[inline]
fn fine_linear_slide_up_period(period: u32, slide: u8) -> u32
{
	// Calculate the fine slide
	let slide = ((Fixed32d32::from_positive(slide as u32) / 4) / 192).pow2() * 65536;
	// Scale and recenter the resulting value, converting back to an int
	(((period * slide) + 32768) / 65536).into()
}

#[inline]
fn linear_slide_down(slide: u8) -> u32
{
	((Fixed32d32::from_negative(slide as u32) / 192).pow2() * 65535).into()
}

#[inline]
fn linear_slide_down_period(period: u32, slide: u8) -> u32
{
	// Calculate the core slide
	let slide = (Fixed32d32::from_negative(slide as u32) / 192).pow2() * 65535;
	// Scale and recenter the resulting value, converting back to an int
	(((period * slide) + 32768) / 65536).into()
}

#[inline]
fn fine_linear_slide_down_period(period: u32, slide: u8) -> u32
{
	// Calculate the fine slide
	let slide = ((Fixed32d32::from_negative(slide as u32) / 4) / 192).pow2() * 65535;
	// Scale and recenter the resulting value, converting back to an int
	(((period * slide) + 32768) / 65536).into()
}

impl Clip for u8
{
	fn clip(self, min: Self, max: Self) -> Self
	{
		// If the value is "negative", or less than the minimum, clamp it to the minimum
		if (self & 0x80) != 0 || self < min {
			min
		// Otherwise if it exceeds the maximum, clamp it to the maximum
		} else if self > max {
			max
		// Otherwise return the value back unharmed
		} else {
			self
		}
	}
}

impl Clip for u16
{
	fn clip(self, min: Self, max: Self) -> Self
	{
		// If the value is "negative", or less than the minimum, clamp it to the minimum
		if (self & 0x8000) != 0 || self < min {
			min
		// Otherwise if it exceeds the maximum, clamp it to the maximum
		} else if self > max {
			max
		// Otherwise return the value back unharmed
		} else {
			self
		}
	}
}

impl Clip for u32
{
	fn clip(self, min: Self, max: Self) -> Self
	{
		// If the value is "negative", or less than the minimum, clamp it to the minimum
		if (self & 0x80000000) != 0 || self < min {
			min
		// Otherwise if it exceeds the maximum, clamp it to the maximum
		} else if self > max {
			max
		// Otherwise return the value back unharmed
		} else {
			self
		}
	}
}

impl Clip for usize
{
	fn clip(self, min: Self, max: Self) -> Self
	{
		const SIGN_BIT: usize = 1 << (usize::BITS - 1);
		// If the value is "negative", or less than the minimum, clamp it to the minimum
		if (self & SIGN_BIT) != 0 || self < min {
			min
		// Otherwise if it exceeds the maximum, clamp it to the maximum
		} else if self > max {
			max
		// Otherwise return the value back unharmed
		} else {
			self
		}
	}
}

#[cfg(test)]
mod tests
{
	include!("tests/mixer.rs");
}
