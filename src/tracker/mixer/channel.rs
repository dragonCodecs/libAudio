// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::rc::Rc;

use bitmask_enum::bitmask;

use self::frequency_tables::{MOD_PERIODS, MOD_TUNED_PERIODS, S3M_PERIODS, S3M_SPEED_TABLE};
use self::mix_functions::MixFunctions;
use super::wave_tables::{FT2_VIBRATO_TABLE, RAMP_DOWN_TABLE, RANDOM_TABLE, SINUS_TABLE, SQUARE_TABLE};
use super::{
	Clip, MixState, fine_linear_slide_down_period, fine_linear_slide_up_period, linear_slide_down,
	linear_slide_down_period, linear_slide_up, linear_slide_up_period,
};
use crate::console;
use crate::tracker::mixer::wave_tables::IT_VOLUME_EFFECT_PORTAMENTO_TABLE;
use crate::tracker::{
	Command, Effect, EffectMod, EffectS3m, EnvelopeKind, Header, HeaderFlags, Instrument, MixKind, ModuleType,
	NewNoteAction, Sample, SampleAllocation, VolumeEffect,
};

pub(crate) mod frequency_tables;
mod mix_functions;

#[derive(Clone)]
pub struct Channel<'a>
{
	sample_data: SampleAllocation,
	new_sample_data: SampleAllocation,
	note: u8,
	ramp_length: u8,
	new_note: u8,
	new_sample: u8,
	loop_start: u32,
	loop_end: u32,
	length: u32,
	raw_volume: u8,
	volume: u8,
	volume_param: u8,
	sample_volume_slide: u8,
	fine_sample_volume_slide: u8,
	pub channel_volume: u8,
	channel_volume_slide: u8,
	sample_volume: u8,
	sample_offset: u8,
	auto_vibrato_depth: u16,
	auto_vibrato_position: u8,
	sample: Option<Rc<dyn Sample + 'a>>,
	instrument: Option<Rc<dyn Instrument + 'a>>,
	fine_tune: u8,
	panning_slide: u8,
	pub raw_panning: u16,
	panning: u16, // TODO: panning should be u8?
	row_note: u8,
	row_sample: u8,
	row_volume_effect: VolumeEffect,
	row_effect: Effect,
	row_volume_param: u8,
	row_param: u8,
	flags: ChannelFlags,
	period: u32,
	c4_speed: u32,
	position_high: u32,
	position_low: u32,
	increment: I16d16,
	portamento_target: u32,
	portamento: u8,
	portamento_slide: u8,
	arpeggio: u8,
	extended_command: u8,
	tremor: u8,
	tremor_tick: u8,
	left_volume: u8,
	right_volume: u8,
	new_left_volume: u8,
	new_right_volume: u8,
	left_ramp: i16,
	right_ramp: i16,
	pattern_loop_count: u8,
	pattern_loop_start: u16,
	tremolo_depth: u8,
	tremolo_speed: u8,
	tremolo_position: u8,
	tremolo_type: u8,
	vibrato_depth: u8,
	vibrato_speed: u8,
	vibrato_position: u8,
	vibrato_type: u8,
	panbrello_depth: u8,
	panbrello_speed: u8,
	panbrello_position: u16,
	panbrello_type: u8,
	envelop_volume_position: u16,
	envelop_panning_position: u16,
	envelop_pitch_position: u16,
	fade_out_volume: u16,
	dc_offset_left: i32,
	dc_offset_right: i32,
}

#[bitmask(u16)]
enum ChannelFlags
{
	Loop = 1 << 0,
	Tremolo = 1 << 1,
	Arpeggio = 1 << 2,
	Vibrato = 1 << 3,
	VolumeRamp = 1 << 4,
	FastVolumeRamp = 1 << 5,
	Portamento = 1 << 6,
	Glissando = 1 << 7,
	Tremor = 1 << 8,
	Panbrello = 1 << 9,
	NoteOff = 1 << 10,
	NoteFade = 1 << 11,
	PingPongLoop = 1 << 12,
	PingPongReverse = 1 << 13,
	Surround = 1 << 14,
	SustainLoop = 1 << 15,
}

#[derive(Default, Clone, Copy)]
struct I16d16
{
	high: i16,
	low: u16,
}

impl<'a> Channel<'a>
{
	pub fn is_active(&self) -> bool
	{
		self.sample_data.is_some()
	}

	pub fn is_silent(&self) -> bool
	{
		self.left_volume == 0 && self.right_volume == 0
	}

	pub fn ramp_length(&self) -> usize
	{
		self.ramp_length as usize
	}

	pub fn reset_pattern_loop(&mut self)
	{
		self.pattern_loop_count = 0;
	}

	pub fn set_surround_sound(&mut self)
	{
		self.flags |= ChannelFlags::Surround;
	}

	pub fn calculate_sample_count(&mut self, mut ramp_samples: usize) -> usize
	{
		// If we have no ramp samples requested, the increment speed is 0, or the sample has no length,
		// we have nothing to do here and have to return no samples needed
		if ramp_samples == 0 || self.increment.as_i32() == 0 || self.length == 0 {
			return 0;
		}

		// Figure out what the start of any loop in the sample to play might be
		let loop_start = if self.flags.contains(ChannelFlags::Loop) {
			self.loop_start
		} else {
			0
		};
		// And clamp the length of the sample to the end of the loop for the sample
		if self.length > self.loop_end {
			self.length = self.loop_end;
		}
		let mut next_increment = self.increment;
		// If we before the loop start point for the sample
		if self.position_high < loop_start {
			// If we have a negative increment
			if self.increment.as_i32() < 0 {
				// Compute how long it is to the loop start exactly
				let delta = (((loop_start - self.position_high) << 16) - (self.position_low & 0xffff)) as i32;
				// Update the position state using the delta
				self.position_high = loop_start.wrapping_add_signed(delta >> 16);
				self.position_low = delta as u16 as u32;
				// If we're parked before the start of the loop now, or are after the end of the sample
				if self.position_high < loop_start || self.position_high >= (loop_start + self.length) / 2 {
					// Reset the position to exactly the start of the loop
					self.position_high = loop_start;
					self.position_low = 0;
				}
				// Change the direction of increment
				next_increment.negate();
				self.increment = next_increment;
				// Disable any fast ping-pong in effect
				self.flags &= !ChannelFlags::PingPongReverse;
				// And if the channel's not marked looped and we're past the end, we're done
				if !self.flags.contains(ChannelFlags::Loop) || self.position_high >= self.length {
					self.position_high = self.length;
					self.position_low = 0;
					return 0;
				}
			} else if (self.position_high & 0x80000000) != 0 {
				// If the position would be negative, reset it
				self.position_high = 0
			}
		}
		// Otherwise if we're past the end of the sample
		else if self.position_high >= self.length {
			// If we're not looping, we're done
			if !self.flags.contains(ChannelFlags::Loop) {
				return 0;
			}
			// Handle ping-pong loops
			if self.flags.contains(ChannelFlags::PingPongLoop) {
				// Turn around to head backward
				if next_increment.as_i32() > 0 {
					next_increment.negate();
					self.increment = next_increment;
				}
				self.flags |= ChannelFlags::PingPongReverse;
				// Adjust the playback position accordingly so we don't overflow the buffers
				let delta = (!self.position_low & 0xffff) + 1;
				self.position_high -= ((self.position_high - self.length) << 1) + (delta >> 16);
				self.position_low = delta & 0xffff;
				if self.position_high <= self.loop_start || self.position_high >= self.length {
					self.position_high = self.length - 1;
				}
			} else {
				// Theory says this is impossible, so warn but correct
				if self.increment.as_i32() < 0 {
					console::error!(
						"Increment is negative during forward-running sample playback, this should not happen"
					);
					next_increment.negate();
					self.increment = next_increment;
				}
				// Reset the playback position to the start of the loop, properly adjusted
				self.position_high -= self.length - loop_start;
				if self.position_high < loop_start {
					self.position_high = loop_start;
				}
			}
		}
		// If we're before the start of the loop and traveling backwards
		if self.position_high < loop_start && ((self.position_high & 0x80000000) != 0 || self.increment.as_i32() < 0) {
			// Then we've no more samples to generate
			return 0;
		}
		// Likewise if the position puts us past the end of the sample or before the start
		if (self.position_high & 0x80000000) != 0 || self.position_high >= self.length {
			return 0;
		}
		// Otherwise we need to figure out how many samples we can actually generate on this channel
		let mut sample_count = ramp_samples;
		// Make sure we're going in the right direction for the next calculations
		if next_increment.as_i32() < 0 {
			next_increment.negate();
		}
		// Figure out the absolute max number of samples we can actually generate
		let max_samples = usize::max(16384 / (next_increment.high as usize + 1), 2);
		// Apply it as a bound on the ramp sample count
		if ramp_samples > max_samples {
			ramp_samples = max_samples;
		}
		// Compute the delta on the sample playback position
		let delta_high = (next_increment.high as u32) * (ramp_samples as u32 - 1);
		let delta_low = (next_increment.low as u32) * (ramp_samples as u32 - 1);
		// If we're traveling backwards
		if self.increment.as_i32() < 0 {
			// Calculate the destination position in the sample
			let position_destination = self
				.position_high
				.wrapping_sub(delta_high - ((delta_low - self.position_low) >> 16));
			// If that went negative or is before the loop start
			if (position_destination & 0x80000000) != 0 || position_destination < loop_start {
				// Calculate a new sample count
				sample_count = ((((self.position_high - loop_start) << 16) + self.position_low - 1) /
					next_increment.as_i32() as u32) as usize;
				sample_count += 1;
			}
		// If we're traveling forwards
		} else {
			// Calculate the destination position in the sample
			let position_destination = self.position_high + delta_high + ((delta_low + self.position_low) >> 16);
			// If that went past the end of the sample length
			if position_destination >= self.length {
				// Calculate a new sample count
				sample_count = ((((self.length - self.position_high) << 16) - self.position_low - 1) /
					next_increment.as_i32() as u32) as usize;
				sample_count += 1;
			}
		}
		// Make sure the sample count returned is reasonable - not more than the number of ramp samples, not less than 1
		sample_count.clamp(1, ramp_samples)
	}

	pub fn fix_dc_offset(
		&mut self,
		mix_buffer: &mut [i32],
		sample_count: usize,
		global_dc_offset_left: &mut i32,
		global_dc_offset_right: &mut i32,
	)
	{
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
			mix_buffer[offset << 1] += dc_offset_right;
			mix_buffer[(offset << 1) + 1] += dc_offset_left;
		}
		// Transfer the resulting offset adjustments to the global DC offset, zero'ing the channel's
		*global_dc_offset_left += dc_offset_left;
		*global_dc_offset_right += dc_offset_right;
		self.dc_offset_left = 0;
		self.dc_offset_right = 0;
	}

	pub fn mix_to_buffer(&mut self, mix_buffer: &mut [i32], samples: usize)
	{
		// Grab the negation of the pre-mix final two samples as the basis of the DC offset on the channel
		self.dc_offset_right = -mix_buffer[(samples * 2) - 2];
		self.dc_offset_left = -mix_buffer[(samples * 2) - 1];
		// Run the mixing operation (this is safe because we ensure elsewhere that to get here, sample is valid)
		let sample = unsafe { self.sample.as_ref().unwrap_unchecked() };
		if sample.is_stereo() {
			if sample.is_16_bit() {
				if self.ramp_length == 0 {
					self.stereo_16bit_mix(mix_buffer, samples);
				} else {
					self.stereo_16bit_ramp_mix(mix_buffer, samples);
				}
			} else {
				if self.ramp_length == 0 {
					self.stereo_8bit_mix(mix_buffer, samples);
				} else {
					self.stereo_8bit_ramp_mix(mix_buffer, samples);
				}
			}
		} else {
			if sample.is_16_bit() {
				if self.ramp_length == 0 {
					self.mono_16bit_mix(mix_buffer, samples);
				} else {
					self.mono_16bit_ramp_mix(mix_buffer, samples);
				}
			} else {
				if self.ramp_length == 0 {
					self.mono_8bit_mix(mix_buffer, samples);
				} else {
					self.mono_8bit_ramp_mix(mix_buffer, samples);
				}
			}
		};
		// Now grab the final two samples again to compute the final DC offset for the channel
		self.dc_offset_right += mix_buffer[(samples * 2) - 2];
		self.dc_offset_left += mix_buffer[(samples * 2) - 1];
	}

	pub fn update_volume_ramp(&mut self, sample_count: usize)
	{
		// If there is an ongoing volume ramp
		if self.ramp_length != 0 {
			// Update with how much of the ramp was completed
			self.ramp_length -= sample_count as u8;
			// If that resulted in the ramp being completed, update channel state so no more happens
			if self.ramp_length == 0 {
				self.left_volume = self.new_left_volume;
				self.right_volume = self.new_right_volume;
				self.left_ramp = 0;
				self.right_ramp = 0;
				self.flags &= !(ChannelFlags::FastVolumeRamp | ChannelFlags::VolumeRamp);
			}
		}
	}

	pub fn update_from_command(&mut self, command: &Command, header: &Header)
	{
		// Update the row properties from the command data
		self.row_note = command.note;
		self.row_sample = command.sample;
		self.row_volume_effect = command.volume_effect;
		self.row_volume_param = command.volume_param;
		self.row_effect = command.effect;
		self.row_param = command.param;
		// Reset the row sample if it would be outside the available
		// instruments (if available) or samples (otherwise) in the tune
		if (header.instrument_count != 0 && self.row_sample as u16 > header.instrument_count) ||
			(header.instrument_count == 0 && self.row_sample as u16 > header.sample_count)
		{
			self.row_sample = 0;
		}
		// Reset all channel effect flags
		self.flags &= !(ChannelFlags::Tremolo |
			ChannelFlags::Arpeggio |
			ChannelFlags::Vibrato |
			ChannelFlags::Portamento |
			ChannelFlags::Glissando |
			ChannelFlags::Tremor |
			ChannelFlags::Panbrello);
	}

	pub(super) fn advance_tick(&mut self, mix_state: &MixState) -> bool
	{
		// Extract out if this channel was last running backwards through its sample data
		let increment_negative = self.increment.as_i32() < 0;

		// Reset basic channel state to prepare for this new tick
		self.increment.reset();
		self.volume = 0;
		self.panning = self.raw_panning;
		self.ramp_length = 0;

		// If there is a note to play and the sample length is non-zero
		if self.period != 0 && self.length != 0 {
			// Compute all volume adjustments needed
			let mut volume = self.raw_volume as u16;
			// Starting with tremolo
			if self.flags.contains(ChannelFlags::Tremolo) {
				volume = volume.wrapping_add_signed(self.apply_tremolo(mix_state, volume));
			}
			// Then tremor, which is subtractive
			if self.flags.contains(ChannelFlags::Tremor) {
				volume = self.apply_tremor(mix_state, volume);
			}

			// Now apply envelopes to the channel
			volume = self.apply_volume_envelope(mix_state, volume);
			self.apply_panning_envelope();
			// Handle if the channel has a note fade to do
			if self.flags.contains(ChannelFlags::NoteFade) {
				volume = self.apply_note_fade(volume);
				// If the channel is not using an instrument, reset fade state
				if self.instrument.is_none() {
					self.fade_out_volume = 0;
					volume = 0;
				}
			}
			// Handle pitch/panning seperation
			self.apply_pitch_panning_seperation();

			// Apply global and channel volume scaling on the result
			let volume = muldiv_u32(
				volume as u32 * mix_state.global_volume as u32,
				self.channel_volume as u32 * self.sample_volume as u32,
				1 << 19,
			);
			// Having applied all volume effects, store the result back to the channel
			self.volume = volume.clip(0, 128) as u8;
			// Now apply the min and max period parameters
			let mut period = self.period.clip(mix_state.min_period, mix_state.max_period);
			self.period = period;
			// If the channel is in a portamento and glissando slide, apply that
			if self.flags.contains(ChannelFlags::Glissando | ChannelFlags::Portamento) {
				period = self.period_from_note(mix_state, self.note);
			}
			// If we're applying arpeggiation to this channel
			if self.flags.contains(ChannelFlags::Arpeggio) {
				// Figure out where in the arpeggiation cycle we are
				match mix_state.tick_count % 3 {
					// Second step
					1 => period = self.period_from_note(mix_state, self.note + (self.arpeggio >> 4)),
					// Third step
					2 => period = self.period_from_note(mix_state, self.note + (self.arpeggio & 0x0f)),
					// For everything else, no-op
					_ => {},
				}
			}
			// If we're running on Amiga period limits, apply them
			if mix_state.header_flags.contains(HeaderFlags::AmigaLimits) {
				period = period.clip(452, 3424);
			}
			// Apply pitch envelopes and vibrato
			period = self.apply_pitch_envelope(period);
			period = period.wrapping_add_signed(self.apply_vibrato(mix_state, period) as i32);
			self.apply_panbrello();
			let (mut period, mut fractional_period) = self.apply_auto_vibrato(mix_state, period);
			// If the period value has gone below the minimum or went negative
			if period <= mix_state.min_period || (period & 0x80000000) != 0 {
				// If it's a Scream Tracker 3 module, reset the sample length
				if mix_state.module_type == ModuleType::S3m {
					self.length = 0;
				}
				// And re-bound to the minimum period
				period = mix_state.min_period;
			}
			// Otherwise if it went above the max
			if period > mix_state.max_period {
				// If it's an Impulse Tracker module or went above 1048576
				if mix_state.module_type == ModuleType::It || period >= 0x100000 {
					// Reset the channel volume and mark this as a note fade
					self.fade_out_volume = 0;
					self.volume = 0;
					self.flags |= ChannelFlags::NoteFade;
				}
				// Re-bound to the max period and reset the fractional component
				period = mix_state.max_period;
				fractional_period = 0;
			}
			// Calculate the note frequency from the period and its fractional adjustment
			let freq = self.freq_from_period(mix_state, period, fractional_period);
			// Silence impulse tracker notes that fall off the bottom of the reproduction spectrum
			if mix_state.module_type == ModuleType::It && freq < 256 {
				self.fade_out_volume = 0;
				self.volume = 0;
				self.flags |= ChannelFlags::NoteFade;
			}
			// Calculate from the frequency an increment factor for stepping throught the sample data
			let mut inc = muldiv_u32(freq, 65536, mix_state.sample_rate) as i32 + 1;
			// If the original increment was negative, make this one negative if we're not at the start
			// of the sample and are in a ping-pong loop
			if increment_negative && self.flags.contains(ChannelFlags::PingPongLoop) && self.position_high != 0 {
				inc = -inc;
			}
			// Update the channel increment value accordingly
			self.increment = inc.into();
		}
		// If the channel volume in any part is non-zero, we're in a volume ramp
		if self.volume != 0 || self.left_volume != 0 || self.right_volume != 0 {
			self.flags |= ChannelFlags::VolumeRamp;
		} else {
			self.flags &= !ChannelFlags::VolumeRamp;
		}
		// Reset the new left and right volumes and figure out if we should stop looping
		self.new_left_volume = 0;
		self.new_right_volume = 0;
		if self.increment.high as i32 + 1 > self.loop_end as i32 {
			self.flags &= !ChannelFlags::Loop;
		}
		// If possible, set up any new sample data that's incoming as the channel's sample data
		self.sample_data = if self.new_sample_data.is_some() && self.length != 0 && self.increment.as_i32() != 0 {
			self.new_sample_data.clone()
		} else {
			None
		};
		if self.sample_data.is_some() {
			// If we're mixing in stereo and the channel's not in surround sound mode
			if mix_state.mix_channels == MixKind::Stereo && !self.flags.contains(ChannelFlags::Surround) {
				// Calculate the new channel volumes based on the panning
				self.new_left_volume = ((self.volume as u16 * self.panning) >> 8) as u8;
				self.new_right_volume = ((self.volume as u16 * (256 - self.panning)) >> 8) as u8;
			} else {
				self.new_left_volume = self.volume;
				self.new_right_volume = self.volume;
			}

			// Reset the volume ramps
			self.right_ramp = 0;
			self.left_ramp = 0;
			// If the ping-pong loop is marked as running in reverse, flip the increment
			if self.flags.contains(ChannelFlags::PingPongReverse) {
				self.increment.negate();
			}
			// If the channel is marked for volume ramping, check left or right volume actually needs ramping
			if self.flags.contains(ChannelFlags::VolumeRamp) &&
				(self.left_volume != self.new_left_volume || self.right_volume != self.new_right_volume)
			{
				// Calculate deltas for the volumes
				let left_delta = self.new_left_volume as i16 - self.left_volume as i16;
				let right_delta = self.new_right_volume as i16 - self.right_volume as i16;
				// Calculate the ramp length needed
				let ramp_length = if (self.left_volume | self.right_volume) != 0 &&
					(self.new_left_volume | self.new_right_volume) != 0 &&
					self.flags.contains(ChannelFlags::FastVolumeRamp)
				{
					// Fast ramps take not more than samples_to_mix, clamped to 2 < samples < 256
					mix_state.samples_to_mix.clamp(2, 256) as i16
				} else {
					1
				};
				// Calculate the ramping value to use during mixing
				self.left_ramp = left_delta / ramp_length;
				self.right_ramp = right_delta / ramp_length;
				// Normalise the current volume so the ramping won't under/overshoot
				self.left_volume = self.new_left_volume - (self.left_ramp * ramp_length) as u8;
				self.right_volume = self.new_right_volume - (self.right_ramp * ramp_length) as u8;
				// If the ramp values aren't already 0, store the ramp length back
				if self.left_ramp != 0 || self.right_ramp != 0 {
					self.ramp_length = ramp_length as u8;
				} else {
					// Otherwise we're all done with ramping, so turn ramping back off
					self.flags &= !ChannelFlags::VolumeRamp;
					self.left_volume = self.new_left_volume;
					self.right_volume = self.new_right_volume;
				}
			} else {
				// Ensure there's no ramp and no volume differences
				self.flags &= !ChannelFlags::Vibrato;
				self.left_volume = self.new_left_volume;
				self.right_volume = self.new_right_volume;
			}
		} else {
			// As we've got no sample data to play, set the channel as being silent
			self.left_volume = 0;
			self.right_volume = 0;
			self.length = 0;
		}
		// Return whether the channel has a valid, playable, sample set up on it
		self.sample_data.is_some()
	}

	#[allow(clippy::too_many_arguments)]
	pub(super) fn process_effects(
		&mut self,
		mix_state: &mut MixState<'a>,
		samples: &[Option<Rc<dyn Sample + 'a>>],
		instruments: &[Rc<dyn Instrument + 'a>],
		sample_data: &[SampleAllocation],
		position_jump: &mut Option<u8>,
		break_row: &mut Option<u16>,
		pattern_loop_row: &mut Option<u16>,
	)
	{
		// Extract the main channel parameters we need
		let mut handle_portamento = matches!(self.row_effect, Effect::TonePortamento | Effect::TonePortamentoVolume) ||
			self.row_volume_effect == VolumeEffect::TonePortamento;

		// Clear the fast volume ramp flag
		self.flags &= !ChannelFlags::FastVolumeRamp;
		// Process extended effects next
		if matches!(self.row_effect, Effect::ModExtended(_) | Effect::S3MExtended(_)) {
			// Determine whether to store or load the parameter value
			// XXX: Because of how we load pattern data in, we actually need a special None
			// variant for the two extended effects enums which are translated to when
			// the command is otherwise Filter with a 0 parameter. This is presently wrong.
			if self.row_param == 0 && matches!(mix_state.module_type, ModuleType::S3m | ModuleType::It) {
				// If the parameter is 0, then for Scream Tracker 3 and Impulse Tracker files, load from channel data
				self.row_effect = if let Effect::ModExtended(_) = self.row_effect {
					Effect::ModExtended(self.extended_command.into())
				} else {
					Effect::S3MExtended(self.extended_command.into())
				};
				self.row_param = self.extended_command & 0x0f;
			} else {
				// Re-encode and store the extended command but make use of it still
				self.extended_command = self.row_param | self.row_effect.reencode_extended();
			}
			let param = self.row_param;
			// Re-decode the command if on the first tick for the row
			if mix_state.is_first_tick() {
				match self.row_effect {
					Effect::ModExtended(EffectMod::DelaySample) => mix_state.start_tick = param as u32,
					Effect::ModExtended(EffectMod::Loop) | Effect::S3MExtended(EffectS3m::Loop) => {
						let loop_row = self.pattern_loop(param, mix_state.current_row);
						if loop_row.is_some() {
							*pattern_loop_row = loop_row;
						}
					},
					Effect::ModExtended(EffectMod::DelayPattern) => mix_state.pattern_delay = param,
					_ => {},
				};
			}
		}

		// If we're on the starting tick for this channel
		if mix_state.is_start_tick() {
			// Extract the note and set the new sample to use
			let mut note = self.row_note;
			let mut sample = self.row_sample;
			if sample != 0 {
				self.new_sample = sample;
			}
			// If the note value is the special value for key off w/ a sample, convert to note cut
			// (only applies to MOD, XM and MT2 modules)
			if matches!(mix_state.module_type, ModuleType::Mod) && note == 0xff {
				self.flags |= ChannelFlags::FastVolumeRamp;
				self.raw_volume = 0;
				note = 0;
				sample = 0;
			}
			// If we have no note and we do have a sample
			if note == 0 && sample != 0 {
				// If this track has instruments
				if mix_state.has_instruments {
					// If the channel has an active instrument assignment, look up the instrument's volume
					if let Some(instrument) = &self.instrument {
						self.raw_volume = instrument.volume();
					}
					// If it's an XM or MT2 module, apply a cut to the old note
				} else {
					// Otherwise look up the sample and extract its volume
					self.raw_volume = samples[sample as usize - 1]
						.as_ref()
						.map_or_default(|sample| sample.volume());
				}
				// Unless it's an Impulse Tracker module, clear the sample selection now
				if mix_state.module_type != ModuleType::It {
					sample = 0;
				}
			}
			// If the note is note cut or note off, ignore the sample setting
			if note >= 0xfe {
				sample = 0;
			}
			// If the note is an actual real note, then set that on the channel
			if (1..=128).contains(&note) {
				self.new_note = note;
				// If we're not handling portamento, check if this should trigger a new note action
				if !handle_portamento {
					self.handle_new_note_action(mix_state, samples, instruments, sample, note);
				}
			}
			// If we have a valid sample still
			if sample != 0 {
				let current_sample = self.sample.clone();
				self.sample_change(
					mix_state,
					samples,
					instruments,
					sample_data,
					sample as usize - 1,
					handle_portamento,
				);
				// Special case - if an Impulse Tracker or Scream Tracker 3 module tries to change note
				// and also do a portamento simultaneously, ignore the portamento
				if matches!(mix_state.module_type, ModuleType::S3m | ModuleType::It) &&
					current_sample != self.sample &&
					(1..128).contains(&note)
				{
					handle_portamento = false;
				}
			}
			// If we have a valid note
			if note != 0 {
				// Do we need to do a sample change?
				if sample == 0 && self.new_sample != 0 && note < 128 {
					// Run the sample change
					self.sample_change(
						mix_state,
						samples,
						instruments,
						sample_data,
						self.new_sample as usize - 1,
						handle_portamento,
					);
				}
				// Followed by a note change
				self.note_change(mix_state, samples, sample_data, note, handle_portamento);
			}
			// Handle volume change volume effects
			if self.row_volume_effect == VolumeEffect::Volume {
				self.raw_volume = self.row_volume_param << 1;
				self.flags |= ChannelFlags::FastVolumeRamp;
			}
			// Handle panning change volume effects
			else if self.row_volume_effect == VolumeEffect::Panning {
				self.raw_panning = (self.row_volume_param as u16) << 2;
				self.flags |= ChannelFlags::FastVolumeRamp;
			}
		}
		self.apply_volume_effects(mix_state);
		self.apply_effects(mix_state, samples, sample_data, self.row_param, break_row, position_jump)
	}

	fn apply_volume_effects(&mut self, mix_state: &MixState)
	{
		// If we're before the start tick for this row, do nothing
		if !(mix_state.is_start_tick() || mix_state.is_after_start_tick()) {
			return;
		}
		// If this is not a tone portamento
		let param = if self.row_volume_effect != VolumeEffect::TonePortamento {
			// Reconstitute the parameter value if needed, store it otherwise
			if self.row_volume_param == 0 {
				self.volume_param
			} else {
				self.volume_param = self.row_volume_param;
				self.row_volume_param
			}
		} else {
			self.row_volume_param
		};
		// Otherwise look at what volume effect is in play and apply it
		match self.row_volume_effect {
			// Volume and panning are already handled
			VolumeEffect::None | VolumeEffect::Volume | VolumeEffect::Panning => {},
			VolumeEffect::FineVolumeUp => {
				// Impulse Tracker modules only apply this effect on the first tick, and using the IT-specific
				// slide machinery
				if mix_state.module_type == ModuleType::It {
					if mix_state.is_start_tick() {
						self.sample_volume_slide(mix_state, (param << 4) | 0x0f);
					}
				} else {
					// Everyone else just uses the fine slide machinery
					self.fine_sample_volume_slide(mix_state, param, |volume, adjust| volume + adjust as u16);
				}
			},
			VolumeEffect::FineVolumeDown => {
				// Impulse Tracker modules only apply this effect on the first tick, and using the IT-specific
				// slide machinery
				if mix_state.module_type == ModuleType::It {
					if mix_state.is_start_tick() {
						self.sample_volume_slide(mix_state, (param & 0x0f) | 0xf0);
					}
				} else {
					// Everyone else just uses the fine slide machinery
					self.fine_sample_volume_slide(mix_state, param, |volume, adjust| volume - adjust as u16);
				}
			},
			VolumeEffect::VolumeSlideUp => self.sample_volume_slide(mix_state, param << 4),
			VolumeEffect::VolumeSlideDown => self.sample_volume_slide(mix_state, param & 0x0f),
			VolumeEffect::PortamentoUp => self.portamento_up(mix_state, param << 2),
			VolumeEffect::PortamentoDown => self.portamento_down(mix_state, param << 2),
			VolumeEffect::TonePortamento => {
				// If this is an Impulse Tracker module, map the volume parameter and apply the portamento
				if mix_state.module_type == ModuleType::It {
					self.tone_portamento(mix_state, IT_VOLUME_EFFECT_PORTAMENTO_TABLE[param as usize]);
				} else {
					// Otherwise just apply the portamento scaled up appropriately
					self.tone_portamento(mix_state, param << 4);
				}
			},
			VolumeEffect::Vibrato => self.vibrato(param, 4),
		}
	}

	fn apply_effects(
		&mut self,
		mix_state: &mut MixState,
		samples: &[Option<Rc<dyn Sample + 'a>>],
		sample_data: &[SampleAllocation],
		param: u8,
		break_row: &mut Option<u16>,
		position_jump: &mut Option<u8>,
	)
	{
		match self.row_effect {
			// If this is the starting tick for effects processing, and the channel has a valid note defined
			Effect::Arpeggio if mix_state.is_start_tick() && self.period != 0 && self.note != 0xff => {
				// If the effect parameter is 0 and this is not a Scream Tracker 3 module, we're done
				if param == 0 && mix_state.module_type != ModuleType::S3m {
					return;
				}
				// Otherwise apply the arpeggiation
				self.flags |= ChannelFlags::Arpeggio;
				if param != 0 {
					self.arpeggio = param;
				}
			},
			Effect::PortamentoUp => self.portamento_up(mix_state, param),
			Effect::PortamentoDown => self.portamento_down(mix_state, param),
			Effect::TonePortamento => self.tone_portamento(mix_state, param),
			Effect::Vibrato => self.vibrato(param, 4),
			Effect::TonePortamentoVolume => {
				// If we have a volume slide parameter, apply it
				if param != 0 {
					self.sample_volume_slide(mix_state, param);
				}
				// Apply tone portamento from the channel settings
				self.tone_portamento(mix_state, 0);
			},
			Effect::TonePortamentoVolumeUp => {
				// param contains the volume in the high nibble, and the portamento slide in the low
				// setting the low nibble of the volume param passed makes it a slide up
				self.sample_volume_slide(mix_state, param & 0xf0);
				self.tone_portamento(mix_state, param & 0x0f);
			},
			Effect::TonePortamentoVolumeDown => {
				// param contains the volume in the high nibble, and the portamento slide in the low
				// setting the high nibble of the volume param passed makes it a slide down
				self.sample_volume_slide(mix_state, param >> 4);
				self.tone_portamento(mix_state, param & 0x0f);
			},
			Effect::VibratoVolume => {
				// If the parameter's not 0, apply a volume slide
				if param != 0 {
					self.sample_volume_slide(mix_state, param);
				}
				// Mark the channel as having vibrato
				self.flags |= ChannelFlags::Vibrato;
			},
			Effect::Tremolo => self.tremolo(param),
			// If this is the start tick for the effect
			Effect::Offset if mix_state.is_start_tick() => self.sample_start_offset(param),
			// If the param's not zero or this is a not a Protracker module, apply the slide
			Effect::VolumeSlide if param != 0 || mix_state.module_type != ModuleType::Mod => {
				self.sample_volume_slide(mix_state, param)
			},
			Effect::ChannelVolumeSlide => self.channel_volume_slide(mix_state, param),
			Effect::GlobalVolumeSlide => self.global_volume_slide(mix_state, param),
			// If this is a position jump, load the parameter in for that
			Effect::PositionJump => *position_jump = Some(param),
			// Likewise for pattern break
			Effect::PatternBreak => *break_row = Some(param as u16),
			// If this is the first tick on the row, apply the speed change
			Effect::Speed if mix_state.is_first_tick() => mix_state.apply_speed(param),
			Effect::ModExtended(effect) => self.apply_mod_extended(mix_state, samples, sample_data, effect),
			Effect::S3MExtended(effect) => self.apply_s3m_extended(mix_state, effect),
			// If the parameter's not 0 and the tick count's a multiple of the parameter, apply retrigger
			Effect::Retrigger if param != 0 && mix_state.tick_count.is_multiple_of(param as u32) => {
				self.note_change(mix_state, samples, sample_data, self.new_note, false);
			},
			// If this is the first tick on the row, apply the tempo change
			Effect::Tempo if mix_state.is_first_tick() => mix_state.apply_tempo(param),
			// If this is the first tick on the row, apply the volume indicated
			Effect::Volume if mix_state.is_first_tick() => {
				// Bound the volume change so we don't blow eardrums
				self.raw_volume = param.clamp(0, 64) << 1;
				self.flags |= ChannelFlags::FastVolumeRamp;
			},
			// If this is the first tick on the row, and the voume is valid, apply it
			Effect::ChannelVolume if mix_state.is_first_tick() && param <= 64 => {
				self.channel_volume = param;
				self.flags |= ChannelFlags::FastVolumeRamp;
			},
			// If this is the start tick for the effect
			Effect::GlobalVolume if mix_state.is_start_tick() => {
				// If this is not an Impulse Tracker module, double the parameter
				let volume = if mix_state.module_type == ModuleType::It {
					param
				} else {
					param << 1
				};
				// Apply a bound on the parameter and set the global volume
				mix_state.global_volume = volume.clamp(0, 128) as u16;
			},
			// If this is the start tick for this effect
			Effect::Panning if mix_state.is_start_tick() => self.panning(mix_state, param),
			Effect::PanningSlide => self.panning_slide(mix_state, param),
			Effect::FineVibrato => self.vibrato(param, 1),
			// If this is the first tick on the row, apply tremor
			Effect::Tremor if mix_state.is_first_tick() => {
				// If the parameter is valid, store it
				if param != 0 {
					self.tremor = param;
				}
				// Mark the channel as having tremor applied
				self.flags |= ChannelFlags::Tremor;
			},
			Effect::Panbrello => self.panbrello(param),
			// For everything else, do nothing
			_ => {},
		}
	}

	fn apply_mod_extended(
		&mut self,
		mix_state: &MixState,
		samples: &[Option<Rc<dyn Sample + 'a>>],
		sample_data: &[SampleAllocation],
		effect: EffectMod,
	)
	{
		let param = self.row_param;

		match effect {
			// Filter commands are currently noop, but this should really be a 7kHz lowpass filter
			EffectMod::Filter => {},
			// If this is the start tick for the command, and we have valid params, apply the portamento up
			EffectMod::FinePortamentoUp if mix_state.is_start_tick() && self.period != 0 && param != 0 => {
				self.period -= (param as u32) << 2;
				// Re-bound the note period in the minimum
				if self.period < 56 {
					self.period = 56;
				}
			},
			// If this is the start tick for the command, and we have valid params, apply the portamento down
			EffectMod::FinePortamentoDown if mix_state.is_start_tick() && self.period != 0 && param != 0 => {
				self.period += (param as u32) << 2;
				// Re-bound the note period in the maximum
				if self.period > 7040 {
					self.period = 7040;
				}
			},
			EffectMod::Glissando => {
				// Interpret the parameter as a bool, and apply glisando accordingly
				if param == 0 {
					self.flags &= !ChannelFlags::Glissando;
				} else if param == 1 {
					self.flags |= ChannelFlags::Glissando;
				}
			},
			EffectMod::VibratoWaveform => self.vibrato_type = param & 0x07,
			// If this is the starting tick for the effect, apply a fine tune
			EffectMod::Finetune if mix_state.is_start_tick() => {
				self.c4_speed = S3M_SPEED_TABLE[param as usize] as u32;
				self.fine_tune = param;
				// If the note to be tuned is not silent, calculate its new tuning
				if self.period != 0 {
					self.period = self.period_from_note(mix_state, self.note);
				}
			},
			EffectMod::TremeloWaveform => self.tremolo_type = param & 0x07,
			// If the parameter is valid and htis tick is a multiple of it
			EffectMod::Retrigger if param != 0 && mix_state.tick_count.is_multiple_of(param as u32) => {
				self.note_change(mix_state, samples, sample_data, self.new_note, false);
			},
			// If the parameter is valid and this is the start tick for the effect, apply a fine volume up adjustment
			EffectMod::FineVolumeUp if param != 0 && mix_state.is_start_tick() => {
				// Adjust the parameter so it applies sufficiently
				let volume = param << 1;
				// If the adjustment would not exceed the max sample volume
				if 128 - volume > self.raw_volume {
					// Apply it to the channel
					self.raw_volume += volume;
				} else {
					// Otherwise apply the max
					self.raw_volume = 128;
				}
			},
			// If the parameter is valid and this is the start tick for the effect, apply a fine volume down adjustment
			EffectMod::FineVolumeDown if param != 0 && mix_state.is_start_tick() => {
				// Adjust the parameter so it applies sufficiently
				let volume = param << 1;
				// If the adjustment would not exceed the min sample volume
				if self.raw_volume > volume {
					// Apply it to the channel
					self.raw_volume -= volume;
				} else {
					// Otherwise apply the min
					self.raw_volume = 0;
				}
			},
			// If this is the tick the effect should be applied on, cut the playing note
			EffectMod::Cut => self.note_cut(mix_state, param as u32),
			// If this is a Protracker module, invert the sample traversal direction on this command
			EffectMod::InvertLoop if mix_state.module_type == ModuleType::Mod => self.increment.negate(),
			_ => {},
		}
	}

	fn apply_s3m_extended(&mut self, mix_state: &mut MixState, effect: EffectS3m)
	{
		let param = self.row_param;

		match effect {
			// Filter commands are currently noop, but this should really be a 7kHz lowpass filter
			EffectS3m::Filter => {},
			EffectS3m::Glissando => {
				// Interpret the parameter as a bool, and apply glisando accordingly
				if param == 0 {
					self.flags &= !ChannelFlags::Glissando;
				} else if param == 1 {
					self.flags |= ChannelFlags::Glissando;
				}
			},
			// If this is the starting tick for the effect, apply a fine tune
			EffectS3m::Finetune if mix_state.is_start_tick() => {
				self.c4_speed = S3M_SPEED_TABLE[param as usize] as u32;
				self.fine_tune = param;
				// If the note to be tuned is not silent, calculate its new tuning
				if self.period != 0 {
					self.period = self.period_from_note(mix_state, self.note);
				}
			},
			EffectS3m::VibratoWaveform => {
				// Scream Tracker only allows 4 waveform types, everything else can have up to 8
				if mix_state.module_type == ModuleType::S3m {
					self.vibrato_type = param & 0x03
				} else {
					self.vibrato_type = param & 0x07
				}
			},
			EffectS3m::TremeloWaveform => {
				// Scream Tracker only allows 4 waveform types, everything else can have up to 8
				if mix_state.module_type == ModuleType::S3m {
					self.tremolo_type = param & 0x03
				} else {
					self.tremolo_type = param & 0x07
				}
			},
			EffectS3m::PanningWaveform => self.panbrello_type = param & 0x07,
			EffectS3m::FrameDelay => mix_state.frame_delay = param,

			// If this is the starting tick for the effect, apply the parameter as the panning
			EffectS3m::Panning if mix_state.is_start_tick() => {
				self.raw_panning = ((param & 0x0f) | (param << 4)) as u16;
				self.flags |= ChannelFlags::FastVolumeRamp;
			},

			// If this is the starting tick for the effect and the note is valid
			EffectS3m::Offset if mix_state.is_start_tick() && (1..128).contains(&self.row_note) => {
				// Convert the parameter to an actual offset, and bound to the sample length
				self.position_high = ((param as u32) << 16).clamp(0, self.length);
			},
			EffectS3m::NoteCut => {
				self.note_cut(mix_state, param as u32);
			},
			EffectS3m::DelayPattern => mix_state.pattern_delay = param,
			_ => {},
		}
	}

	fn apply_tremolo(&mut self, mix_state: &MixState, volume: u16) -> i16
	{
		let mut adjustment = 0;
		// If we're not trying to adjust silence
		if volume != 0 {
			// Extract which kind of tremolo we're applying and how deeply it should affect volume
			let depth = (self.tremolo_depth as i16) << 4;
			adjustment = ((match self.tremolo_type & 0x03 {
				// Grab the adjustment from the tables
				0 => SINUS_TABLE[self.tremolo_position as usize] as i16,
				1 => RAMP_DOWN_TABLE[self.tremolo_position as usize] as i16,
				2 => SQUARE_TABLE[self.tremolo_position as usize] as i16,
				3 => RANDOM_TABLE[self.tremolo_position as usize] as i16,
				_ => unreachable!(),
			}) * depth) >> 8;
		}
		// If we're after the start tick for this effect, update the position appropriately
		if mix_state.is_after_start_tick() {
			self.tremolo_position = (self.tremolo_position + self.tremolo_speed) & 0x3f;
		}
		// Return the tremolo adjustment
		adjustment
	}

	fn apply_tremor(&mut self, mix_state: &MixState, volume: u16) -> u16
	{
		// if we've run at least one tick, or it's a Scream Tracker 3 or Impulse Tracker module
		let volume = if !mix_state.is_first_tick() || matches!(mix_state.module_type, ModuleType::S3m | ModuleType::It)
		{
			// Determine whether we're applying tremor in old or new Impulse Tracker effects mode
			let old_effects =
				mix_state.module_type != ModuleType::It || mix_state.header_flags.contains(HeaderFlags::OldITEffects);
			// Calculate the start tick and tick duration of the tremor adjusted for that
			let on_time = (self.tremor >> 4) + old_effects as u8;
			let duration = on_time + (self.tremor & 0x0f) + old_effects as u8;
			// If the tremor has been going for more ticks than the duration, wrap
			let tick = if self.tremor_tick >= duration {
				0
			} else {
				self.tremor_tick
			};
			// Update the tremor tick counter
			self.tremor_tick = tick + 1;
			// If we're past the onset point, reduce the volume to 0 as the adjustment
			if tick >= on_time {
				0
			} else {
				volume
			}
		} else {
			volume
		};
		// Mark the channel as needing a fast volume ramp, and return the adjustment
		self.flags |= ChannelFlags::FastVolumeRamp;
		volume
	}

	fn apply_note_fade(&mut self, volume: u16) -> u16
	{
		// If this channel doesn't have an assigned instrument, there's nothing to do
		let fade_out = if let Some(instrument) = &self.instrument {
			// Grab the fade out step rate as we have a valid instrument
			instrument.fade_out()
		} else {
			return volume;
		};
		// If the fade out step rate is non-zero
		if fade_out != 0 {
			// Apply a step, making sure we don't go past 0
			if self.fade_out_volume < (fade_out << 1) {
				self.fade_out_volume = 0;
			} else {
				self.fade_out_volume -= fade_out << 1;
			}
			// The new volume is scaled by the fade out level
			((volume as u32 * self.fade_out_volume as u32) >> 16) as u16
		// Otherwise if the volume to fade to is 0, give 0
		} else if self.fade_out_volume == 0 {
			0
		// Otherwise return the volume un-changed
		} else {
			volume
		}
	}

	fn apply_vibrato(&mut self, mix_state: &MixState, period: u32) -> i16
	{
		// If this channel is set for needing vibrato applied
		if self.flags.contains(ChannelFlags::Vibrato) {
			// Extract the base amount from the tables based on the type
			let mut delta = match self.vibrato_type & 3 {
				0 => SINUS_TABLE[self.vibrato_position as usize],
				1 => RAMP_DOWN_TABLE[self.vibrato_position as usize],
				2 => SQUARE_TABLE[self.vibrato_position as usize],
				3 => RANDOM_TABLE[self.vibrato_position as usize],
				_ => unreachable!(),
			} as i16;
			// Determine if we're in old effects mode
			let old_effects =
				mix_state.module_type == ModuleType::It && mix_state.header_flags.contains(HeaderFlags::OldITEffects);
			// Calculate the shift for and apply the depth modulation
			let depth_shift = if old_effects {
				7
			} else {
				6
			} as usize;
			delta = (delta * self.vibrato_depth as i16) >> depth_shift;
			// If this is an Impulse Tracker module, apply linear slides if required
			if mix_state.module_type == ModuleType::It && mix_state.header_flags.contains(HeaderFlags::LinearSlides) {
				// If the delta is negative, apply a slide down
				if delta < 0 {
					let amount = -delta as u16;
					delta = (linear_slide_down_period(period, (amount >> 2) as u8).wrapping_sub(period)) as i16;
					let fine_slide = (amount & 3) as u8;
					if fine_slide != 0 {
						delta += (fine_linear_slide_down_period(period, fine_slide) - period) as i16;
					}
				}
				// If the delta is positive, apply a slide up
				else if delta > 0 {
					let amount = delta as u16;
					delta = (linear_slide_up_period(period, (amount >> 2) as u8).wrapping_sub(period)) as i16;
					let fine_slide = (amount & 3) as u8;
					if fine_slide != 0 {
						delta += (fine_linear_slide_up_period(period, fine_slide) - period) as i16;
					}
				}
			}
			// If we're not on the first tick or we're in old effects mode
			if !mix_state.is_first_tick() || old_effects {
				// Update the vibrato position
				self.vibrato_position = (self.vibrato_position + self.vibrato_speed) & 0x3f;
			}
			delta
		} else {
			0
		}
	}

	fn apply_auto_vibrato(&mut self, mix_state: &MixState, period: u32) -> (u32, i8)
	{
		// If the channel has a valid sample and that has a vibrato requirement
		if let Some(sample) = &self.sample &&
			sample.vibrato_depth() != 0
		{
			// If the vibrato rate is 0, set up the depth parameter tracking
			if sample.vibrato_rate() == 0 {
				self.auto_vibrato_depth = (sample.vibrato_depth() as u16) << 8;
			} else {
				// Otherwise if this is an Impulse Tracker module add the rate to accumulate depth
				if mix_state.module_type == ModuleType::It {
					self.auto_vibrato_depth += (sample.vibrato_rate() as u16) << 3;
				// Otherwise if we're not handling a note off command
				} else if !self.flags.contains(ChannelFlags::NoteOff) {
					// Accumulate depth it as a fraction of the depth to rate
					self.auto_vibrato_depth += ((sample.vibrato_depth() as u16) << 8) / sample.vibrato_rate() as u16;
				}
				// If the auto vibrato depth is more than the main vibrato depth, clamp to the vibrato depth
				if (self.auto_vibrato_depth >> 8) as u8 > self.vibrato_depth {
					self.auto_vibrato_depth = (self.vibrato_depth as u16) << 8;
				}
			}
			// Increment the position we're at in the auto vibrato
			self.auto_vibrato_position += sample.vibrato_speed();
			// Figure out, based on the required type, the amount of vibrato to apply
			let delta = match sample.vibrato_type() {
				// Square
				1 => {
					if (self.auto_vibrato_position & 0x80) != 0 {
						64
					} else {
						-64
					}
				},
				// Ramp up
				2 => (0x40_u8.wrapping_add(self.auto_vibrato_position >> 1) & 0x7f) as i8 - 0x40,
				// Ramp down
				3 => (0x40_u8.wrapping_sub(self.auto_vibrato_position >> 1) & 0x7f) as i8 - 0x40,
				// Random
				4 => {
					let delta = RANDOM_TABLE[self.auto_vibrato_position as usize & 0x3f];
					self.auto_vibrato_position += 1;
					delta
				},
				// FT2 vibrato table
				_ => FT2_VIBRATO_TABLE[self.auto_vibrato_position as usize],
			};
			// Apply the vibrato depth to the delta
			let vibrato = (delta as i32 * self.auto_vibrato_depth as i32) >> 8;
			// If this is an Impulse Tracker module
			if mix_state.module_type == ModuleType::It {
				// If the vibrato is for a negative amount
				let (mut slide, a, b) = if vibrato < 0 {
					// Turn the vibrato into a slide amount
					let slide = ((-vibrato as u32) >> 8) as u8;
					// Calculate two slide values for where the vibrato sits between
					(-vibrato, linear_slide_up(slide), linear_slide_up(slide + 1))
				// Otherwise it's positive
				} else {
					// Turn the vibrato into a slide amount
					let slide = ((vibrato as u32) >> 8) as u8;
					// Calculate two slide values for where the vibrato sits between
					(vibrato, linear_slide_down(slide), linear_slide_down(slide + 1))
				};
				slide >>= 2;
				// Rescale the note period to produce a finer vibrato amount via a LERP
				let period = muldiv_u32(
					period,
					a.wrapping_add_signed((b.wrapping_sub(a) as i32 * (slide & 0x3f)) >> 6),
					256,
				);
				// Apply the result to the period to get a delta, and extract the bottom 8 bits for a fine adjust
				(period >> 8, period as i8)
			} else {
				// Otherwise we're done, just return the simple vibrato value
				(period.wrapping_add_signed(vibrato >> 6), 0)
			}
		} else {
			(period, 0)
		}
	}

	fn apply_panbrello(&mut self)
	{
		// If this channel is set for needing panbrello applied
		if self.flags.contains(ChannelFlags::Panbrello) {
			// Calculate the current linearised position in the tables
			let position = ((self.panbrello_position as usize + 1) >> 2) & 0x3f;
			// Extract the base amount from the tables based on the type
			let delta = match self.panbrello_type & 3 {
				0 => SINUS_TABLE[position],
				1 => RAMP_DOWN_TABLE[position],
				2 => SQUARE_TABLE[position],
				3 => RANDOM_TABLE[position],
				_ => unreachable!(),
			} as i16;
			// Update the position in the tables and apply the panbrello to the panning
			self.panbrello_position += self.panbrello_speed as u16;
			self.panning = self
				.panning
				.saturating_add_signed(((delta * self.panbrello_depth as i16) + 2) >> 3)
				.clip(0, 256);
		}
	}

	fn apply_pitch_panning_seperation(&mut self)
	{
		// If this channel doesn't have an assigned instrument, there's nothing to do
		let instrument = if let Some(instrument) = &self.instrument {
			instrument
		} else {
			return;
		};
		// If we have seperation required, and a valid note
		if instrument.pitch_panning_seperation() == 0 || self.note == 0 {
			return;
		}
		// Calculate the distance between the instrument speration center note and the channel note
		let note_delta = (self.note as u16 - 1)
			.wrapping_sub(instrument.pitch_panning_center_note() as u16)
			.cast_signed();
		// Now apply the seperation factor and apply the result to the panning scaled down
		let panning = self
			.panning
			.saturating_add_signed((note_delta * instrument.pitch_panning_seperation() as i16) / 8);
		// Clamp the result and assign it back as the channel panning
		self.panning = panning.clip(0, 256);
	}

	fn apply_volume_envelope(&mut self, mix_state: &MixState, volume: u16) -> u16
	{
		// If this channel doesn't have an assigned instrument, there's nothing to do
		let envelope = if let Some(instrument) = &self.instrument {
			// Grab the volume envelope as we have a valid instrument
			instrument.envelope_for(EnvelopeKind::Volume)
		} else {
			return volume;
		};
		// Otherwise, if the volume envelope isn't enabled or doesn't have nodes, we can't do much else
		if !envelope.is_enabled() || !envelope.has_nodes() {
			return volume;
		}
		// Apply the volume envelope and get a new multiplier value
		let value = envelope.apply(self.envelop_volume_position);
		// Calculate the resulting volume to use and step the envelope position
		let volume = muldiv_u32(volume as u32, value as u32, 1 << 6) as u16;
		let volume = volume.clip(0, 128);
		self.envelop_volume_position += 1;
		// If the envelope is looped, check and see if we need to handle that
		if envelope.is_looped() {
			// Check if the position is at the loop end
			let end_tick = envelope.loop_end() + 1;
			if self.envelop_volume_position == end_tick {
				// It is, so reset back to the loop start and check if this was for a 0-length loop
				self.envelop_volume_position = envelope.loop_begin();
				if envelope.is_zero_loop() && envelope.apply(self.envelop_volume_position) == 0 {
					// Mark the note to be faded out to 0
					self.flags |= ChannelFlags::NoteFade;
					self.fade_out_volume = 0;
				}
			}
		}
		// Next if this envelope has a sustain loop, and the node is not yet released
		if envelope.is_sustain_looped() && !self.flags.contains(ChannelFlags::NoteOff) {
			// Check if the position is at the sustain loop end
			let end_tick = envelope.sustain_loop_end() + 1;
			if self.envelop_volume_position == end_tick {
				// It is, so reset back to the loop start
				self.envelop_volume_position = envelope.sustain_loop_begin();
			}
		// Otherwise if we're at the end of the envelope
		} else if envelope.is_at_end(self.envelop_volume_position) {
			// If this is an Impulse Tracker module or a Note Off has been triggered, fade the note out
			if mix_state.module_type == ModuleType::It || self.flags.contains(ChannelFlags::NoteOff) {
				self.flags |= ChannelFlags::NoteFade;
			}
			// Grab the position of the final tick and check if it also marks the note for fade
			self.envelop_volume_position = envelope.last_tick();
			if envelope.apply(self.envelop_volume_position) == 0 {
				self.flags |= ChannelFlags::NoteFade;
				self.fade_out_volume = 0;
				return 0;
			}
		}
		// Having adjusted envelope processing state, return the volume calculated
		volume
	}

	fn apply_panning_envelope(&mut self)
	{
		// If this channel doesn't have an assigned instrument, there's nothing to do
		let envelope = if let Some(instrument) = &self.instrument {
			// Grab the panning envelope as we have a valid instrument
			instrument.envelope_for(EnvelopeKind::Panning)
		} else {
			return;
		};
		// Otherwise, if the panning envelope isn't enabled or doesn't have nodes, we can't do much else
		if !envelope.is_enabled() || !envelope.has_nodes() {
			return;
		}
		// Apply the panning envelope and get a new multiplier value, converting it to a signed value
		let value = envelope
			.apply(self.envelop_panning_position)
			.wrapping_sub(128)
			.cast_signed()
			.clamp(-32, 32);
		// Calculate the resulting panning to use and step the envelope position
		// If we're center-or-right panned, convert to apply the adjustment
		let panning = self.raw_panning.wrapping_add_signed(
			if self.raw_panning >= 128 {
				(value as i16 * (256 - self.raw_panning) as i16) / 32
			} else {
				(value as i16 * self.raw_panning as i16) / 32
			},
		);
		self.panning = panning.clip(0, 256);
		self.envelop_panning_position += 1;
		// If the envelope is looped, check and see if we need to handle that
		if envelope.is_looped() {
			// Check if the position is at the loop end
			let end_tick = envelope.loop_end() + 1;
			if self.envelop_panning_position == end_tick {
				// It is, so reset back to the loop start
				self.envelop_panning_position = envelope.loop_begin();
			}
		}
		// Next if this envelope has a sustain loop, and the node is not yet released
		if envelope.is_sustain_looped() && !self.flags.contains(ChannelFlags::NoteOff) {
			// Check if the position is at the sustain loop end
			let end_tick = envelope.sustain_loop_end() + 1;
			if self.envelop_panning_position == end_tick {
				// It is, so reset back to the loop start
				self.envelop_panning_position = envelope.sustain_loop_begin();
			}
		// Otherwise if we're at the end of the envelope
		} else if envelope.is_at_end(self.envelop_panning_position) {
			// Grab the position of the final tick
			self.envelop_panning_position = envelope.last_tick();
		}
	}

	fn apply_pitch_envelope(&mut self, period: u32) -> u32
	{
		// If this channel doesn't have an assigned instrument, there's nothing to do
		let envelope = if let Some(instrument) = &self.instrument {
			// Grab the pitch envelope as we have a valid instrument
			instrument.envelope_for(EnvelopeKind::Pitch)
		} else {
			return period;
		};
		// Otherwise, if the pitch envelope isn't enabled or doesn't have nodes, we can't do much else
		if !envelope.is_enabled() || !envelope.has_nodes() {
			return period;
		}
		// Apply the pitch envelope and get a new multiplier value, converting it to a signed value
		let value = envelope
			.apply(self.envelop_pitch_position)
			.wrapping_sub(128)
			.cast_signed()
			.clamp(-32, 32);
		// If this envelope should be being applied to the filter rather than pitch
		let period = if envelope.use_as_filter() {
			// XXX: Actually handle this
			period
		} else {
			// If this is a pitch up adjustment
			if value < 0 {
				// Convert the value from the envelope into the actual pitch adjustment amount
				let slide = {
					let value = ((-value) as u16) << 3;
					if value > 255 {
						255
					} else {
						value as u8
					}
				};
				linear_slide_up_period(period, slide)
			// Otherwise if it's a pitch down
			} else if value > 0 {
				// Convert the value from the envelope into the actual pitch adjustment amount
				let slide = {
					let value = (value as u16) << 3;
					if value > 255 {
						255
					} else {
						value as u8
					}
				};
				linear_slide_down_period(period, slide)
			// No modification? okie, just return the period unchanged
			} else {
				period
			}
		};
		self.envelop_pitch_position += 1;
		// If the envelope is looped, check and see if we need to handle that
		if envelope.is_looped() {
			// Check if the position is at the loop end
			let end_tick = envelope.loop_end() + 1;
			if self.envelop_pitch_position == end_tick {
				// It is, so reset back to the loop start
				self.envelop_pitch_position = envelope.loop_begin();
			}
		}
		// Next if this envelope has a sustain loop, and the node is not yet released
		if envelope.is_sustain_looped() && !self.flags.contains(ChannelFlags::NoteOff) {
			// Check if the position is at the sustain loop end
			let end_tick = envelope.sustain_loop_end() + 1;
			if self.envelop_pitch_position == end_tick {
				// It is, so reset back to the loop start
				self.envelop_pitch_position = envelope.sustain_loop_begin();
			}
		// Otherwise if we're at the end of the envelope
		} else if envelope.is_at_end(self.envelop_pitch_position) {
			// Grab the position of the final tick
			self.envelop_pitch_position = envelope.last_tick();
		}
		period
	}

	fn note_cut(&mut self, mix_state: &MixState, tick: u32)
	{
		// If it's the trigger tick for the effect
		if mix_state.tick_count == tick {
			// Cut the note's playback
			self.raw_volume = 0;
			self.flags |= ChannelFlags::FastVolumeRamp;
		}
	}

	fn note_off(&mut self)
	{
		// Check if the note off flag is not already set, then set it
		let note_on = !self.flags.contains(ChannelFlags::NoteOff);
		self.flags |= ChannelFlags::NoteOff;
		// If the channel is using an instrument without a volume envelope, enable a note fade
		if let Some(instrument) = &self.instrument &&
			!instrument.envelope_enabled(EnvelopeKind::Volume)
		{
			self.flags |= ChannelFlags::NoteFade;
		}
		// If the sample's length is 0, we're done
		if self.length == 0 {
			return;
		}
		// Otherwise if the sample has a sustain loop and is valid and was playing
		if self.flags.contains(ChannelFlags::SustainLoop) &&
			let Some(sample) = &self.sample &&
			note_on
		{
			// If the sample is looped
			if sample.is_looped() {
				// If it's a bidirectional loop, apply ping-pong looping
				if sample.is_bidi_looped() {
					self.flags |= ChannelFlags::PingPongLoop;
				} else {
					// Otherwise clear any ping-pong state
					self.flags &= !(ChannelFlags::PingPongLoop | ChannelFlags::PingPongReverse);
				}
				// Mark the channel as loped and set things up for that
				self.flags |= ChannelFlags::Loop;
				self.length = sample.length() as u32;
				self.loop_start = sample.loop_begin();
				self.loop_end = sample.loop_end();
				if self.loop_end > self.length {
					self.loop_end = self.length;
				}
				if self.length > self.loop_end {
					self.length = self.loop_end;
				}
			} else {
				// Otherwise clear all loop flags and reset the sample length parameter
				self.flags &= !(ChannelFlags::Loop | ChannelFlags::PingPongLoop | ChannelFlags::PingPongReverse);
				self.length = sample.length() as u32;
			}
		}
		// If an instrument is involved and has a volume envelope that should fade out
		if let Some(instrument) = &self.instrument &&
			instrument.envelope_looped(EnvelopeKind::Volume) &&
			instrument.fade_out() != 0
		{
			self.flags |= ChannelFlags::NoteFade;
		}
	}

	fn pattern_loop(&mut self, param: u8, row: u16) -> Option<u16>
	{
		// Figure out where the pattern loop is to
		if param != 0 {
			// If we're already processing a pattern loop, we just hit the command again,
			// so check to see if there are any loops needed left
			if self.pattern_loop_count != 0 {
				self.pattern_loop_count -= 1;
				// If this is the last loop, do no more
				if self.pattern_loop_count == 0 {
					return None;
				}
			// If there are no loops left to process, this is a new loop
			} else {
				self.pattern_loop_count = param;
			}
			Some(self.pattern_loop_start)
		} else {
			// If this was to set where the loop should start, store that
			self.pattern_loop_start = row;
			None
		}
	}

	fn portamento_up(&mut self, mix_state: &MixState, mut param: u8)
	{
		// If this parameter is 0 and this is a Protracker module, do nothing
		if param == 0 && mix_state.module_type == ModuleType::Mod {
			return;
		}

		// Reconstitute the parameter value if needed, store it otherwise
		if param == 0 {
			param = self.portamento;
		} else {
			self.portamento = param;
		}

		// Extract which kind of portamento this is from the parameter
		let command = param & 0xf0;
		// If this is a Scream Tracker, or Impulse tracker module, and it's some kind of finer portamento
		if matches!(mix_state.module_type, ModuleType::S3m | ModuleType::Stm | ModuleType::It) && command >= 0xe0 {
			// Remove the command nibble from the parameter and check it's not 0
			param &= 0x0f;
			if param != 0 {
				// Determine if this is a fine or extra-fine portamento
				if command == 0xf0 {
					self.fine_portamento_up(mix_state, param);
				} else {
					self.extra_fine_portamento_up(mix_state, param);
				}
			}
		// Otherwise if we're past the first tick this should apply on
		} else if mix_state.is_after_start_tick() {
			// If the note is silent, do nothing
			if self.period == 0 {
				return;
			}
			// Otherwise if the module uses linear slides
			if mix_state.header_flags.contains(HeaderFlags::LinearSlides) {
				// Calculate the linear slide period value
				let period = self.period;
				self.period = linear_slide_down_period(period, param);
				// If that resulted in no change, manually cause a change up (smaller period == higher pitch)
				if self.period == period {
					self.period -= 1;
				}
			} else {
				// No linear slides means just apply the parameter as a slide directly
				self.period -= (param as u32) << 2;
			}
			// Re-bound the note period in the minimum note period
			if self.period < mix_state.min_period {
				self.period = mix_state.min_period;
				if mix_state.module_type == ModuleType::It {
					self.flags |= ChannelFlags::NoteFade;
					self.fade_out_volume = 0;
				}
			}
		}
	}

	fn fine_portamento_up(&mut self, mix_state: &MixState, param: u8)
	{
		// If this is the start tick of the effect and we've valid parameters to apply it
		if mix_state.is_start_tick() && self.period != 0 && param != 0 {
			// Determine if this should be done by linear slides rules, or by direct application
			if mix_state.header_flags.contains(HeaderFlags::LinearSlides) {
				self.period = linear_slide_down_period(self.period, param);
			} else {
				self.period -= (param as u32) << 2;
			}
			// Re-bound the note period in the minimum note period
			if self.period < mix_state.min_period {
				self.period = mix_state.min_period;
			}
		}
	}

	fn extra_fine_portamento_up(&mut self, mix_state: &MixState, param: u8)
	{
		// If this is the start tick of the effect and we've valid parameters to apply it
		if mix_state.is_start_tick() && self.period != 0 && param != 0 {
			// Determine if this should be done by linear slides rules, or by direct application
			if mix_state.header_flags.contains(HeaderFlags::LinearSlides) {
				self.period = fine_linear_slide_down_period(self.period, param);
			} else {
				self.period -= param as u32;
			}
			// Re-bound the note period in the minimum note period
			if self.period < mix_state.min_period {
				self.period = mix_state.min_period;
			}
		}
	}

	fn portamento_down(&mut self, mix_state: &MixState, mut param: u8)
	{
		// If this parameter is 0 and this is a Protracker module, do nothing
		if param == 0 && mix_state.module_type == ModuleType::Mod {
			return;
		}

		// Reconstitute the parameter value if needed, store it otherwise
		if param == 0 {
			param = self.portamento;
		} else {
			self.portamento = param;
		}

		// Extract which kind of portamento this is from the parameter
		let command = param & 0xf0;
		// If this is a Scream Tracker, or Impulse tracker module, and it's some kind of finer portamento
		if matches!(mix_state.module_type, ModuleType::S3m | ModuleType::Stm | ModuleType::It) && command >= 0xe0 {
			// Remove the command nibble from the parameter and check it's not 0
			param &= 0x0f;
			if param != 0 {
				// Determine if this is a fine or extra-fine portamento
				if command == 0xf0 {
					self.fine_portamento_down(mix_state, param);
				} else {
					self.extra_fine_portamento_down(mix_state, param);
				}
			}
		// Otherwise if we're past the first tick this should apply on
		} else if mix_state.is_after_start_tick() {
			// If the note is silent, do nothing
			if self.period == 0 {
				return;
			}
			// Otherwise if the module uses linear slides
			if mix_state.header_flags.contains(HeaderFlags::LinearSlides) {
				// Calculate the linear slide period value
				let period = self.period;
				self.period = linear_slide_up_period(period, param);
				// If that resulted in no change, manually cause a change down (larger period == lower pitch)
				if self.period == period {
					self.period += 1;
				}
			} else {
				// No linear slides means just apply the parameter as a slide directly
				self.period += (param as u32) << 2;
			}
			// Re-bound the note period in the maximum note period
			if self.period > mix_state.max_period {
				self.period = mix_state.max_period;
				if mix_state.module_type == ModuleType::It {
					self.flags |= ChannelFlags::NoteFade;
					self.fade_out_volume = 0;
				}
			}
		}
	}

	fn fine_portamento_down(&mut self, mix_state: &MixState, param: u8)
	{
		// If this is the start tick of the effect and we've valid parameters to apply it
		if mix_state.is_start_tick() && self.period != 0 && param != 0 {
			// Determine if this should be done by linear slides rules, or by direct application
			if mix_state.header_flags.contains(HeaderFlags::LinearSlides) {
				self.period = linear_slide_up_period(self.period, param);
			} else {
				self.period += (param as u32) << 2;
			}
			// Re-bound the note period in the minimum note period
			if self.period > mix_state.max_period {
				self.period = mix_state.max_period;
			}
		}
	}

	fn extra_fine_portamento_down(&mut self, mix_state: &MixState, param: u8)
	{
		// If this is the start tick of the effect and we've valid parameters to apply it
		if mix_state.is_start_tick() && self.period != 0 && param != 0 {
			// Determine if this should be done by linear slides rules, or by direct application
			if mix_state.header_flags.contains(HeaderFlags::LinearSlides) {
				self.period = fine_linear_slide_up_period(self.period, param);
			} else {
				self.period += param as u32;
			}
			// Re-bound the note period in the minimum note period
			if self.period > mix_state.max_period {
				self.period = mix_state.max_period;
			}
		}
	}

	fn tone_portamento(&mut self, mix_state: &MixState, param: u8)
	{
		// Save the parameter if it's not 0
		if param != 0 {
			self.portamento_slide = param;
		}
		self.flags |= ChannelFlags::Portamento;
		// If we have valid parameters, and this is not the start tick for the effect
		if self.period != 0 && self.portamento_target != 0 && !mix_state.is_first_tick() {
			// Determine if this should be a slide up or down
			if self.period < self.portamento_target {
				// Note is currently playing higher pitched than we're aiming for, slide down
				let delta = if mix_state.header_flags.contains(HeaderFlags::LinearSlides) {
					// Compute the slide and turn it into an amount to apply
					let slide = linear_slide_up_period(self.period, self.portamento_slide) as i32 - self.period as i32;
					// Bound the slide properly so we don't overshoot
					if slide < 1 {
						1
					} else {
						slide as u32
					}
				} else {
					// Convert the slide factor directly into an amount to apply
					(self.portamento_slide as u32) << 2
				};
				// If this overshoots, adjust so we hit the target exactly
				if self.portamento_target - self.period < delta {
					self.period = self.portamento_target;
				} else {
					self.period += delta;
				}
			} else if self.period > self.portamento_target {
				// Note is currently playing lower ptiched than we're aiming for, slide up
				let delta = if mix_state.header_flags.contains(HeaderFlags::LinearSlides) {
					// Compute the slide and turn it into an amount to apply
					let slide =
						linear_slide_down_period(self.period, self.portamento_slide) as i32 - self.period as i32;
					// Bound the slide properly so we don't overshoot
					if slide > -1 {
						1
					} else {
						-slide as u32
					}
				} else {
					// Convert the slide factor directly into an amount to apply
					(self.portamento_slide as u32) << 2
				};
				// If this overshoots, adjust so we hit the target exactly
				if self.period - self.portamento_target < delta {
					self.period = self.portamento_target;
				} else {
					self.period -= delta;
				}
			}
		}
	}

	fn vibrato(&mut self, param: u8, multiplier: u8)
	{
		// Check if there's a depth, and copy that into the channel
		if (param & 0x0f) != 0 {
			self.vibrato_depth = (param & 0x0f) * multiplier;
		}
		// Check if there's a speed, and copy that into the channel
		if (param & 0xf0) != 0 {
			self.vibrato_speed = param >> 4;
		}
		// Mark the channel for having vibrato
		self.flags |= ChannelFlags::Vibrato;
	}

	fn panbrello(&mut self, param: u8)
	{
		// Check if there's a depth, and copy that into the channel
		if (param & 0x0f) != 0 {
			self.panbrello_depth = param & 0x0f;
		}
		// Check if there's a speed, and copy that into the channel
		if (param & 0xf0) != 0 {
			self.panbrello_speed = param >> 4;
		}
		// Mark the channel for having panbrello
		self.flags |= ChannelFlags::Panbrello;
	}

	fn tremolo(&mut self, param: u8)
	{
		// Check if there's a depth, and copy that into the channel
		if (param & 0x0f) != 0 {
			self.tremolo_depth = param & 0x0f;
		}
		// Check if there's a speed, and copy that into the channel
		if (param & 0xf0) != 0 {
			self.tremolo_speed = param >> 4;
		}
		// Mark the channel for having tremolo
		self.flags |= ChannelFlags::Tremolo;
	}

	fn panning(&mut self, mix_state: &MixState, param: u8)
	{
		// If this is a Impulse Tracker, or Fast Tracker module
		if matches!(mix_state.module_type, ModuleType::It) {
			// Slam the parameter straight into the panning setting
			self.raw_panning = param as u16;
		// Otherwise if it's a normal panning amount, scale and apply it
		} else if param <= 128 {
			self.raw_panning = (param as u16) << 1;
		// Otherwise if it's the special marker value for surround sound
		} else if param == 164 {
			// Setup for surround sound panning
			self.raw_panning = 128;
			self.flags |= ChannelFlags::Surround;
		}
		// Mark the channel for a fast volume ramp to accomodate the panning change
		self.flags |= ChannelFlags::FastVolumeRamp;
	}

	fn sample_volume_slide(&mut self, mix_state: &MixState, mut param: u8)
	{
		// Reconstitute the parameter value if needed, store it otherwise
		if param == 0 {
			param = self.sample_volume_slide;
		} else {
			self.sample_volume_slide = param;
		}
		// Grab the current volume to build from
		let mut volume = self.raw_volume as u16;

		// Extract the low and high nibbles of the slide parameter
		let slide_low = param & 0x0f;
		let slide_high = param & 0xf0;

		// If this is a Scream Tracker or Impulse Tracker module
		if matches!(mix_state.module_type, ModuleType::S3m | ModuleType::Stm | ModuleType::It) {
			// Check and see if this is a fine slide of some kind
			if slide_low == 0x0f {
				// See if this is a fine slide up
				if slide_high != 0 {
					// It is, so apply the slide using the provided lambda and exit
					self.fine_sample_volume_slide(mix_state, slide_high >> 4, |volume, adjust| volume + adjust as u16);
					return;
				// If it was not and this is the start tick without fast slides
				} else if mix_state.is_start_tick() && !mix_state.header_flags.contains(HeaderFlags::FastSlides) {
					// Make an adjustment so this value applies correctly
					volume -= 0x1e;
				}
			} else if slide_high == 0xf0 {
				// Sef if this is a fine slide down
				if slide_low != 0 {
					// It is, so apply the slide using the provided lambda and exit
					self.fine_sample_volume_slide(mix_state, slide_low, |volume, adjust| volume - adjust as u16);
					return;
				// If it was not and this is the start tick without fast slides
				} else if mix_state.is_start_tick() && !mix_state.header_flags.contains(HeaderFlags::FastSlides) {
					// Make an adjustment so this value applies correctly
					volume += 0x1e;
				}
			}
		}
		// If we're past the first tick, or we're running fast slides
		if mix_state.is_after_start_tick() || mix_state.header_flags.contains(HeaderFlags::FastSlides) {
			// Check if this is a slide up and apply that
			if slide_high != 0 && slide_low == 0 {
				volume += (slide_high >> 3) as u16;
			// Otherwise check if it's a slide down and apply that
			} else if slide_low != 0 && slide_high == 0 {
				volume -= (slide_low << 1) as u16;
			}
			// If this is a Protracker module, apply this as a fast volume ramp
			if mix_state.module_type == ModuleType::Mod {
				self.flags |= ChannelFlags::FastVolumeRamp;
			}
		}
		// Clip the computed volume and apply it
		self.raw_volume = volume.clip(0, 128) as u8;
	}

	fn fine_sample_volume_slide(&mut self, mix_state: &MixState, mut param: u8, op: impl Fn(u16, u8) -> u16)
	{
		// Reconstitute the parameter value if needed, store it otherwise
		if param == 0 {
			param = self.fine_sample_volume_slide;
		} else {
			self.fine_sample_volume_slide = param;
		}

		// If it's the start tick for the effect, apply it
		if mix_state.is_start_tick() {
			let volume = op(self.raw_volume as u16, param << 1);
			// If this is a Protracker module, apply this as a fast volume ramp
			if mix_state.module_type == ModuleType::Mod {
				self.flags |= ChannelFlags::FastVolumeRamp;
			}
			// Clip and store the volume calculated
			self.raw_volume = volume.clip(0, 128) as u8;
		}
	}

	fn channel_volume_slide(&mut self, mix_state: &MixState, mut param: u8)
	{
		// Reconstitute the parameter value if needed, store it otherwise
		if param == 0 {
			param = self.channel_volume_slide;
		} else {
			self.channel_volume_slide = param;
		}
		// Grab the current volume to build from
		let mut volume = self.channel_volume;

		// Extract the low and high nibbles of the slide parameter
		let slide_low = param & 0x0f;
		let slide_high = param & 0xf0;
		// Check if this is a first tick slide up
		if slide_low == 0x0f && slide_high != 0 {
			// If this is the first tick of the row
			if mix_state.is_first_tick() {
				volume = volume.wrapping_add(slide_high >> 4);
			}
		// Check if this is a first tick slide down
		} else if slide_high == 0xf0 && slide_low != 0 {
			// If this is the first tick of the row
			if mix_state.is_first_tick() {
				volume = volume.wrapping_sub(slide_low);
			}
		// Otherwise apply the slide more generally after the first tick, dependant on which half was 0 or not
		} else if !mix_state.is_first_tick() {
			volume = if slide_low != 0 {
				volume.wrapping_sub(slide_low)
			} else {
				volume.wrapping_add(slide_high >> 4)
			};
		}

		// If the volume has change as a result, clip and apply it back to the channel
		if volume != self.channel_volume {
			self.channel_volume = volume.clip(0, 64);
		}
	}

	fn global_volume_slide(&mut self, mix_state: &mut MixState, mut param: u8)
	{
		// Reconstitute the parameter value if needed, store it otherwise
		if param == 0 {
			param = mix_state.global_volume_slide;
		} else {
			mix_state.global_volume_slide = param;
		}
		// Grab the current volume to build from
		let mut volume = mix_state.global_volume;

		// Extract the low and high nibbles of the slide parameter
		let slide_low = param & 0x0f;
		let slide_high = param & 0xf0;
		// Check if this is a first tick slide up
		if slide_low == 0x0f && slide_high != 0 {
			// If this is the first tick of the row
			if mix_state.is_first_tick() {
				volume = volume.wrapping_add((slide_high as u16) >> 4);
			}
		// Check if this is a first tick slide down
		} else if slide_high == 0xf0 && slide_low != 0 {
			// If this is the first tick of the row
			if mix_state.is_first_tick() {
				volume = volume.wrapping_sub(slide_low as u16);
			}
		// Otherwise apply the slide more generally after the first tick, dependant on which half was 0 or not
		} else if !mix_state.is_first_tick() {
			volume = if slide_low != 0 {
				volume.wrapping_sub(slide_low as u16)
			} else {
				volume.wrapping_add((slide_high as u16) >> 4)
			};
		}

		// If the volume has change as a result, clip and apply it back to the global volume
		if volume != mix_state.global_volume {
			mix_state.global_volume = volume.clip(0, 128);
		}
	}

	fn panning_slide(&mut self, mix_state: &mut MixState, mut param: u8)
	{
		// Reconstitute the parameter value if needed, store it otherwise
		if param == 0 {
			param = self.panning_slide;
		} else {
			self.panning_slide = param;
		}
		// Grab the current panning to build from
		let mut panning = self.raw_panning;

		// Extract the low and high nibbles of the slide parameter
		let slide_low = param & 0x0f;
		let slide_high = param & 0xf0;
		// If this is a Scream Tracker or Impulse Tracker module
		if matches!(mix_state.module_type, ModuleType::S3m | ModuleType::Stm | ModuleType::It) {
			// Check if this is a first tick slide right
			if slide_low == 0x0f && slide_high != 0 {
				// If this is the first tick of the row
				if mix_state.is_first_tick() {
					panning = panning.wrapping_add((slide_high as u16) >> 2);
				}
			// Check if this is a first tick slide left
			} else if slide_high == 0xf0 && slide_low != 0 {
				// If this is the first tick of the row
				if mix_state.is_first_tick() {
					panning = panning.wrapping_sub((slide_low as u16) << 2);
				}
			// Otherwise apply the slide more generally after the first tick, dependant on which half was 0 or not
			} else if !mix_state.is_first_tick() {
				panning = if slide_low != 0 {
					panning.wrapping_sub((slide_low as u16) << 2)
				} else {
					panning.wrapping_add((slide_high as u16) >> 2)
				};
			}
		// Otherwise for everything else, apply the slide only after the first tick
		} else if !mix_state.is_first_tick() {
			panning = if slide_low != 0 {
				panning.wrapping_sub((slide_low as u16) << 2)
			} else {
				panning.wrapping_add((slide_high as u16) >> 2)
			};
		}

		// If the panning has change as a result, clip and apply it back to the channel
		if panning != self.raw_panning {
			self.raw_panning = panning.clip(0, 256);
		}
	}

	fn sample_start_offset(&mut self, mut param: u8)
	{
		// Reconstitute the parameter value if needed, store it otherwise
		if param == 0 {
			param = self.sample_offset;
		} else {
			self.sample_offset = param;
		}

		// Adjust the sample playback position based on the offset value
		self.position_high = (param as u32) << 8;
		self.position_low = 0;
		// And re-bound the playback position in the sample's actual length
		if self.position_high > self.length {
			self.position_high = self.length;
		}
	}

	fn note_change(
		&mut self,
		mix_state: &MixState,
		samples: &[Option<Rc<dyn Sample + 'a>>],
		sample_data: &[SampleAllocation],
		mut note: u8,
		mut handle_portamento: bool,
	)
	{
		// If the note's not valid, we're already done
		let sample = if note == 0 {
			return;
		// Otherwise if an instrument is involved on the channel
		} else if let Some(instrument) = &self.instrument {
			// Map the note to change to based on the instrument's mapping table
			let (mapped_note, sample_index) = instrument.map_note(note);
			// If the sample given back from that is valid, use that in the note change
			let sample = if (1..=samples.len()).contains(&sample_index) {
				samples[sample_index - 1].clone()
			} else {
				self.sample.clone()
			};
			// If that resulted in a valid sample, grab and apply its fine tune and play speed
			if let Some(sample) = &sample {
				self.fine_tune = sample.fine_tune();
				self.c4_speed = sample.c4_speed();
			}
			// Update the note to play with the mapped note, and make use of the sample selected
			note = mapped_note;
			sample
		// Otherwise clone the current sample for the channel
		} else {
			self.sample.clone()
		};
		// If the note is one of the specials
		let sample = if note >= 128 {
			// If it's note off or this is not an Impulse Tracker module
			if note == 0xff || mix_state.module_type != ModuleType::It {
				self.note_off();
			} else {
				// Otherwise apply a note fade
				self.flags |= ChannelFlags::NoteFade;
			}

			// If it's note cut
			if note == 0xfe {
				// Apply a note fade to ramp the volume to 0
				self.flags |= ChannelFlags::NoteFade | ChannelFlags::FastVolumeRamp;
				// If this is not an Impulse Tracker module or there are instruments
				if mix_state.module_type != ModuleType::It || mix_state.has_instruments {
					self.raw_volume = 0;
				}
				self.fade_out_volume = 0;
			}
			// Nothing more to do for specials
			return;
		}
		// If we have a valid sample, unpack it so we can use it
		else if let Some(sample) = sample {
			sample
		}
		// If there's no valid sample on the channel, we're also now done
		else {
			return;
		};
		// Apply bounds on the note and store it to the channel
		let note = note.clamp(1, 132);
		self.note = note;
		// Reset the new sample value if we're not doing portamento or
		// this is a Scream Tracker 3 or Impulse Tracker module
		if !handle_portamento || matches!(mix_state.module_type, ModuleType::S3m | ModuleType::It) {
			self.new_sample = 0;
		}
		// Calculate the period for this note
		let period = self.period_from_note(mix_state, note);
		// If that resulted in a valid period value
		if period != 0 {
			// If we're not handling portamento or the channel's period was not valid
			if !handle_portamento || self.period == 0 {
				// Store the calculated period to the channel
				self.period = period;
			}
			// Store this period as the portamento target too
			self.portamento_target = period;
			// If we're not handling portamento, or the sample length was invalid on something other than
			// a Scream Tracker 3 module
			if !handle_portamento || (self.length == 0 && mix_state.module_type != ModuleType::S3m) {
				// Setup new sample parameters
				self.sample = Some(sample.clone());
				self.new_sample_data = sample_data[sample.data_index()].clone();
				self.length = sample.length() as u32;
				self.flags &= !(ChannelFlags::Loop | ChannelFlags::PingPongLoop);
				// Unpack and apply sample looping to the channel
				if sample.is_sustain_looped() {
					self.flags |= ChannelFlags::Loop | ChannelFlags::SustainLoop;
					self.loop_start = sample.sustain_loop_begin();
					self.loop_end = sample.sustain_loop_end();
					if sample.is_bidi_looped() {
						self.flags |= ChannelFlags::PingPongLoop;
					}
				} else if sample.is_looped() {
					self.flags |= ChannelFlags::Loop;
					let loop_start = sample.loop_begin();
					if loop_start < self.length {
						self.loop_start = loop_start;
					} else {
						self.loop_start = self.length;
					}
					self.loop_end = sample.loop_end();
				} else {
					self.loop_start = 0;
					self.loop_end = self.length;
				}
				// Reset the playback position counters using an existing start offset
				self.position_high = (self.sample_offset as u32) << 8;
				self.position_low = 0;
				// And re-bound the playback position in the sample's actual length
				if self.position_high > self.length {
					self.position_high = self.length;
				}
				// Reset vibrato and tremolo position information
				if self.vibrato_type < 4 {
					// If this is an impulse tracker module using old effects, the start position is 16 instead
					if mix_state.module_type == ModuleType::It &&
						mix_state.header_flags.contains(HeaderFlags::OldITEffects)
					{
						self.vibrato_position = 16;
					} else {
						self.vibrato_position = 0;
					}
				}
				if self.tremolo_type < 4 {
					self.tremolo_position = 0;
				}
			}
		} else {
			// Otherwise, reset that we should be handling portamento
			handle_portamento = false;
		}
		// If we're not doing portamento, or this is not an Impulse Tracker module, or there's note fade requested
		// with the fade out volume set to 0
		if !handle_portamento ||
			mix_state.module_type != ModuleType::It ||
			(self.flags.contains(ChannelFlags::NoteFade) && self.fade_out_volume == 0)
		{
			// If this is an impulse tracker module w/ fade to 0
			if mix_state.module_type == ModuleType::It &&
				self.flags.contains(ChannelFlags::NoteFade) &&
				self.fade_out_volume == 0
			{
				// Reset the envelope positions
				self.envelop_volume_position = 0;
				self.envelop_panning_position = 0;
				self.envelop_pitch_position = 0;
				// Reset auto-vibrato, and turn of note fade, resetting the fade volume
				self.auto_vibrato_depth = 0;
				self.auto_vibrato_position = 0;
				self.flags &= !ChannelFlags::NoteFade;
				self.fade_out_volume = u16::MAX;
			} else if !handle_portamento {
				// Otherwise, as we're not handling portamento, turn off note fade and reset the fade volume
				self.flags &= !ChannelFlags::NoteFade;
				self.fade_out_volume = u16::MAX;
			}
		}
		// Finally, unmark the channel for note off and if we're really actually not handling portamento
		self.flags &= !ChannelFlags::NoteOff;
		if !handle_portamento {
			// Define a volume ramp to 0 with no tremor
			self.flags |= ChannelFlags::FastVolumeRamp;
			self.tremor_tick = 0;
			self.left_volume = 0;
			self.right_volume = 0;
		}
	}

	pub fn volume_envelope_position(&self) -> u16
	{
		self.envelop_volume_position
	}

	pub fn calculate_weighting(&self) -> Option<u32>
	{
		// Start with the current output volume for the channel
		let mut weight = self.raw_volume as u32;
		// If this channel is already faded to silent, pick it
		if self.fade_out_volume == 0 {
			return None;
		}
		// Otherwise, if a note fade is in effect, take that into account
		if self.flags.contains(ChannelFlags::NoteFade) {
			weight *= self.fade_out_volume as u32;
		} else {
			// If there's no note fade, multply the weight up by the max fade volume
			weight <<= 16;
		}
		// Next, if there's no loop in effect, half the weighting
		if !self.flags.contains(ChannelFlags::Loop) {
			weight >>= 1;
		}
		// That concludes weight calculation
		Some(weight)
	}

	fn handle_new_note_action(
		&mut self,
		mix_state: &mut MixState<'a>,
		samples: &[Option<Rc<dyn Sample + 'a>>],
		instruments: &[Rc<dyn Instrument + 'a>],
		instrument: u8,
		note: u8,
	)
	{
		if !(1..=128).contains(&note) {
			return;
		}
		// If not an Impulse Tracker module, or we have no actual instruments, always cut on NNA
		if mix_state.module_type != ModuleType::It || !mix_state.has_instruments {
			// If the channel is already silent and we don't have instruments, we're done
			if self.length == 0 || self.left_volume == 0 || self.raw_volume == 0 || !mix_state.has_instruments {
				return;
			}
			// Otherwise, clone the channel and set the clone up for fading the note out, resetting this channel's state
			let mut channel = self.clone();
			channel.flags &=
				!(ChannelFlags::Vibrato | ChannelFlags::Tremolo | ChannelFlags::Panbrello | ChannelFlags::Portamento);
			channel.row_effect = Effect::None;
			channel.fade_out_volume = 0;
			channel.flags |= ChannelFlags::NoteFade | ChannelFlags::FastVolumeRamp;
			mix_state.nna_channel = Some(channel);
			self.length = 0;
			self.position_high = 0;
			self.position_low = 0;
			self.dc_offset_left = 0;
			self.dc_offset_right = 0;
			self.left_volume = 0;
			self.right_volume = 0;
			return;
		}
		// If the instrument is not valid, we're also done
		if instrument == 0 || instrument as usize >= instruments.len() {
			return;
		}
		// Extract the instrument being used and its associated sample
		let instrument = instruments[instrument as usize - 1].clone();
		let _sample = if (1..=128).contains(&note) {
			// Map the note being played to get the proper note and sample index
			let (_mapped_note, sample_index) = instrument.map_note(note);
			// note = mapped_note;
			// Use the sample index to look up the sample to use
			if sample_index == 0 {
				None
			} else {
				samples[sample_index - 1].clone()
			}
		} else {
			None
		};

		// If there's a valid sample playing with non-zero volume
		if self.raw_volume != 0 && self.length != 0 {
			// Clone this channel and see what needs to happen on the clone to properly handle the new note
			let mut channel = self.clone();
			channel.flags &=
				!(ChannelFlags::Vibrato | ChannelFlags::Tremolo | ChannelFlags::Panbrello | ChannelFlags::Portamento);
			channel.row_effect = Effect::None;
			// Dispatch the new note action
			match instrument.new_note_action() {
				NewNoteAction::NoteOff => channel.note_off(),
				NewNoteAction::NoteCut => {
					channel.fade_out_volume = 0;
					channel.flags |= ChannelFlags::NoteFade;
				},
				NewNoteAction::NoteFade => channel.flags |= ChannelFlags::NoteFade,
				NewNoteAction::Continue => {},
			}
			// The continue NNA is implicitly done by the channel duplication, so only cull already silent samples
			if channel.raw_volume == 0 {
				channel.fade_out_volume = 0;
				channel.flags |= ChannelFlags::NoteFade | ChannelFlags::FastVolumeRamp;
			}
			// Now we've got the old note handled, clean up so this channel can be used for the new note
			mix_state.nna_channel = Some(channel);
			self.length = 0;
			self.position_high = 0;
			self.position_low = 0;
			self.dc_offset_left = 0;
			self.dc_offset_right = 0;
		}
	}

	fn sample_change(
		&mut self,
		mix_state: &MixState,
		samples: &[Option<Rc<dyn Sample + 'a>>],
		instruments: &[Rc<dyn Instrument + 'a>],
		sample_data: &[SampleAllocation],
		sample_index: usize,
		handle_portamento: bool,
	)
	{
		// Clear the new sample value
		self.new_sample = 0;
		// Bounds check the sample index
		if (mix_state.has_instruments && sample_index > instruments.len()) ||
			(!mix_state.has_instruments && sample_index > samples.len())
		{
			return;
		}
		// If the module uses instruments, use them
		let instrument = if mix_state.has_instruments {
			Some(instruments[sample_index].clone())
		} else {
			None
		};
		// If we have an instrument, and a valid note, look up its sample
		let sample = if let Some(instrument) = &instrument &&
			(1..=128).contains(&self.new_note)
		{
			// Ask the instrument what acutal note and sample should be played
			let (note, sample_index) = instrument.map_note(self.new_note);
			// If the note is a note cut or note off, we're done
			if note >= 0xfe {
				return;
			}
			// Otherwise use the sample index to look up the sample to use
			if sample_index == 0 {
				None
			} else {
				samples[sample_index - 1].clone()
			}
		// Otherwise if we have instruments
		} else if mix_state.has_instruments {
			// Check this is a note cut or note off, if it is we're done
			if self.new_note >= 0xfe {
				return;
			} else {
				// Otherwise the sample is invalid
				None
			}
		// Otherwise look up the sample to use normally
		} else {
			samples[sample_index].clone()
		};
		// Grab the sample's volume, if it's a valid sample
		self.raw_volume = sample.as_ref().map(|sample| sample.volume()).unwrap_or_default();
		// Take note if the instrument changed because of the above
		let instrument_changed = self.instrument != instrument;
		if instrument_changed {
			self.instrument = instrument.clone();
		}
		// If we've a valid sample, extract the sample volume and panning from it
		if let Some(sample) = sample.as_ref() {
			// Grab the sample's volume
			self.sample_volume = sample.sample_volume();
			// If we have a valid instrument
			if let Some(instrument) = &instrument {
				// If the instrument has a volume setting, make use of it to scale the sample volume
				if instrument.has_volume() {
					self.sample_volume = ((instrument.volume() as u16 * self.sample_volume as u16) >> 6) as u8;
				}
				// And if the instrument has panning, unpack and apply that
				if instrument.is_panned() {
					self.raw_panning = instrument.panning();
				}
			}
			// If the sample itself is panned, grab that
			if sample.is_panned() {
				self.raw_panning = sample.panning();
			}
		}
		// If we don't need to do portamento, or this isn't an Impulse Tracker module, or there is no sample length
		// set or any note fade running
		if !handle_portamento ||
			mix_state.module_type != ModuleType::It ||
			self.length != 0 ||
			(self.flags.contains(ChannelFlags::NoteFade) && self.fade_out_volume == 0)
		{
			// Clean up and reset various effect tracking parameters
			self.flags |= ChannelFlags::FastVolumeRamp;
			// If this is an Impulse Tracker module that hasn't had an instrument change, has a valid instrument,
			// and isn't running a note off or note fade
			if mix_state.module_type == ModuleType::It &&
				!instrument_changed &&
				let Some(instrument) = &instrument &&
				(self.flags & (ChannelFlags::NoteOff | ChannelFlags::NoteFade)) == ChannelFlags::none()
			{
				if !instrument.envelope_carried(EnvelopeKind::Volume) {
					self.envelop_volume_position = 0;
				}
				if !instrument.envelope_carried(EnvelopeKind::Panning) {
					self.envelop_panning_position = 0;
				}
				if !instrument.envelope_carried(EnvelopeKind::Pitch) {
					self.envelop_pitch_position = 0;
				}
			// Otherwise just reset the positions fully
			} else {
				self.envelop_volume_position = 0;
				self.envelop_panning_position = 0;
				self.envelop_pitch_position = 0;
			}
			// Also reset the auto vibrato parameters
			self.auto_vibrato_depth = 0;
			self.auto_vibrato_position = 0;
		// Otherwise if we have a valid instrument with a volume envelope
		} else if let Some(instrument) = &instrument &&
			instrument.envelope_enabled(EnvelopeKind::Volume)
		{
			// Reset the volume envelope position and auto vibrato parameters
			self.envelop_volume_position = 0;
			self.auto_vibrato_depth = 0;
			self.auto_vibrato_position = 0;
		}
		// Unpack if we have a valid sample
		let sample = if let Some(sample) = sample {
			sample
		} else {
			// Reset the sample parameters and exit as we don't have a valid sample
			self.sample = None;
			self.new_sample_data = None;
			self.sample_volume = 0;
			return;
		};
		// If we're doing a portamento and the sample's the same
		if handle_portamento && Some(sample.clone()) == self.sample {
			// For Scream Tracker 3 and Impulse tracker modules, just exit
			if matches!(mix_state.module_type, ModuleType::S3m | ModuleType::It) {
				return;
			}
			// For everything else, re-setup the channel flags for looping and note effects
			self.flags &= !(ChannelFlags::NoteOff |
				ChannelFlags::NoteFade |
				ChannelFlags::Loop |
				ChannelFlags::SustainLoop |
				ChannelFlags::PingPongLoop |
				ChannelFlags::PingPongReverse);
		} else {
			// Otherwise reset channel flags for everything other than if ping-pong is currently in reverse
			self.flags &= !(ChannelFlags::NoteOff |
				ChannelFlags::NoteFade |
				ChannelFlags::Loop |
				ChannelFlags::SustainLoop |
				ChannelFlags::PingPongLoop);
			// TODO: Handle volume and panning swing..
		}
		// Mark if this sample has a loop of some kind
		if sample.is_sustain_looped() || sample.is_looped() {
			self.flags |= ChannelFlags::Loop;
		}
		// Mark then if it's a ping-pong (bidirectional) loop
		if sample.is_sustain_looped() && sample.is_bidi_looped() {
			self.flags |= ChannelFlags::PingPongLoop;
		}
		// Mark if the sample's got a sustain loop
		if sample.is_sustain_looped() {
			self.flags |= ChannelFlags::SustainLoop;
		}
		// Setup the sample on the channel
		self.length = sample.length() as u32;
		if sample.is_sustain_looped() {
			self.loop_start = sample.sustain_loop_begin();
			self.loop_end = sample.sustain_loop_end();
		} else if sample.is_looped() {
			self.loop_start = sample.loop_begin();
			self.loop_end = sample.loop_end();
		} else {
			self.loop_start = 0;
			self.loop_end = self.length;
		}
		self.c4_speed = sample.c4_speed();
		self.fine_tune = sample.fine_tune();
		// Reset the playback start position if this is because the row set a new sample
		if self.row_sample != 0 {
			self.sample_offset = 0;
		}
		self.new_sample_data = sample_data[sample.data_index()].clone();
		self.sample = Some(sample);
		// Bound the loops and lengths properly
		if self.loop_end > self.length {
			self.loop_end = self.length;
		}
		if self.length > self.loop_end {
			self.length = self.loop_end;
		}
	}

	fn period_from_note(&self, mix_state: &MixState, note: u8) -> u32
	{
		// If the note isn't a valid one, we're done
		if !(1..=240).contains(&note) {
			return 0;
		}
		// Otherwise, convert it to an index
		let note = note as usize - 1;
		// If this is an Impulse Tracker or Scream Tracker module
		if matches!(mix_state.module_type, ModuleType::It | ModuleType::S3m | ModuleType::Stm) {
			// If the module is set to use linear slides
			if mix_state.header_flags.contains(HeaderFlags::LinearSlides) {
				((S3M_PERIODS[note % 12] as u32) << 5) >> (note / 12)
			} else {
				// Otherwise, start by extracting what speed C4 should run at
				let c4_speed = if self.c4_speed == 0 {
					8363
				} else {
					self.c4_speed
				};
				// And calculate the adjustment to the note speed to return
				muldiv_u32(8363, (S3M_PERIODS[note % 12] as u32) << 5, c4_speed << (note / 12))
			}
		} else {
			// Otherwise apply Protracker MOD rules
			if self.fine_tune != 0 || !(36..108).contains(&note) {
				((MOD_TUNED_PERIODS[(self.fine_tune as usize * 12) + (note % 12)] as u32) << 5) >> (note / 12)
			} else {
				(MOD_PERIODS[note - 36] as u32) << 2
			}
		}
	}

	fn freq_from_period(&self, mix_state: &MixState, period: u32, fractional_period: i8) -> u32
	{
		// If the period value is 0, no frequency
		if period == 0 {
			return 0;
		}
		// If this is a Protracker module
		if mix_state.module_type == ModuleType::Mod {
			// Apply the special frequency conversion factor - this is period of the 50Hz CIA timer of the Amiga
			// (14187.5784) multiplied up by 1000 to preserve the fractional component as best as possible
			14187578 / period
		} else {
			// Check if we're in linear slides mode
			if mix_state.header_flags.contains(HeaderFlags::LinearSlides) {
				// If the C4 speed is 0, use the default
				let c4_speed = if self.c4_speed == 0 {
					8363
				} else {
					self.c4_speed
				};
				muldiv_u32(c4_speed, 438272, (period << 8).wrapping_add_signed(fractional_period as i32))
			} else {
				// No linear slides? use a fixed C4 speed then
				muldiv_u32(8363, 438272, (period << 8).wrapping_add_signed(fractional_period as i32))
			}
		}
	}
}

impl Default for Channel<'_>
{
	fn default() -> Self
	{
		Self {
			sample_data: None,
			new_sample_data: None,
			note: 0,
			ramp_length: 0,
			new_note: 0,
			new_sample: 0,
			loop_start: 0,
			loop_end: 0,
			length: 0,
			raw_volume: 0,
			volume: 0,
			volume_param: 0,
			sample_volume_slide: 0,
			fine_sample_volume_slide: 0,
			channel_volume: 64,
			channel_volume_slide: 0,
			sample_volume: 0,
			sample_offset: 0,
			auto_vibrato_depth: 0,
			auto_vibrato_position: 0,
			sample: None,
			instrument: None,
			fine_tune: 0,
			panning_slide: 0,
			raw_panning: 0,
			panning: 0,
			row_note: 0,
			row_sample: 0,
			row_volume_effect: VolumeEffect::None,
			row_effect: Effect::None,
			row_volume_param: 0,
			row_param: 0,
			flags: ChannelFlags::none(),
			period: 0,
			c4_speed: 0,
			position_high: 0,
			position_low: 0,
			increment: I16d16::default(),
			portamento_target: 0,
			portamento: 0,
			portamento_slide: 0,
			arpeggio: 0,
			extended_command: 0,
			tremor: 0,
			tremor_tick: 0,
			left_volume: 0,
			right_volume: 0,
			new_left_volume: 0,
			new_right_volume: 0,
			left_ramp: 0,
			right_ramp: 0,
			pattern_loop_count: 0,
			pattern_loop_start: 0,
			tremolo_depth: 0,
			tremolo_speed: 0,
			tremolo_position: 0,
			tremolo_type: 0,
			vibrato_depth: 0,
			vibrato_speed: 0,
			vibrato_position: 0,
			vibrato_type: 0,
			panbrello_depth: 0,
			panbrello_speed: 0,
			panbrello_position: 0,
			panbrello_type: 0,
			envelop_volume_position: 0,
			envelop_panning_position: 0,
			envelop_pitch_position: 0,
			fade_out_volume: 0,
			dc_offset_left: 0,
			dc_offset_right: 0,
		}
	}
}

impl I16d16
{
	pub fn as_i32(&self) -> i32
	{
		((self.high as i32) << 16) | (self.low as i32)
	}

	pub fn negate(&mut self)
	{
		let value = -self.as_i32();
		self.high = (value >> 16) as i16;
		self.low = value as u16;
	}

	pub fn reset(&mut self)
	{
		self.high = 0;
		self.low = 0;
	}
}

impl From<i32> for I16d16
{
	fn from(value: i32) -> Self
	{
		Self {
			high: (value >> 16) as i16,
			// Ignore the bottom 2 bits of the incoming value
			low: (value as u16) & !3,
		}
	}
}

fn muldiv_u32(a: u32, b: u32, c: u32) -> u32
{
	// Widen a and b and multiply
	let d = a as u64 * b as u64;
	// If the result of division would be 0, saturate instead
	if c as u64 > d {
		u32::MAX
	} else {
		// Otherwise do the division, narrowing the result
		(d / c as u64) as u32
	}
}

#[cfg(test)]
mod tests
{
	include!("tests/channel.rs");
}
