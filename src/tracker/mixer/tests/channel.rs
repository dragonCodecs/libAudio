// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::rc::Rc;
use std::slice;

use super::{Channel, ChannelFlags, I16d16, muldiv_u32};
use crate::tracker::mixer::{HeaderFlags, MixKind, MixState, ModuleType};
use crate::tracker::{
	Command, Effect, EffectMod, EffectS3m, Envelope, EnvelopeFlags, EnvelopeKind, EnvelopeNode, Header, InstrumentNew,
	InstrumentOld, NewNoteAction, Sample, SampleNative, VolumeEffect,
};

fn make_mix_state<'a>() -> MixState<'a>
{
	MixState {
		module_type: ModuleType::Mod,
		header_flags: HeaderFlags::none(),
		has_instruments: false,
		sample_rate: 44100,
		tick_count: 0,
		start_tick: 0,
		samples_to_mix: 512,
		min_period: 56,
		max_period: 7040,
		mix_channels: MixKind::Stereo,
		current_row: 0,
		speed: 6,
		tempo: 125,
		global_volume: 64,
		global_volume_slide: 0,
		pattern_delay: 0,
		frame_delay: 0,
		nna_channel: None,
	}
}

#[test]
fn increment_helper()
{
	let mut value = I16d16::from(-1);
	assert_eq!(value.high, -1);
	assert_eq!(value.low, 0xfffc);
	value.negate();
	assert_eq!(value.high, 0);
	assert_eq!(value.low, 4);
	value.reset();
	assert_eq!(value.high, 0);
	assert_eq!(value.low, 0);
	let value = I16d16::from(0x003c00c3);
	assert_eq!(value.as_i32(), 0x003c00c0);
	assert_eq!(value.high, 60);
	assert_eq!(value.low, 192);
}

#[test]
fn muldiv_helper()
{
	// (1 * 0) / 1 should give a saturated answer
	assert_eq!(muldiv_u32(1, 0, 1), u32::MAX);
	// (1 * 1) / 1 should be 1
	assert_eq!(muldiv_u32(1, 1, 1), 1);
	// (u32::MAX * u32::MAX) / u32::MAX should be u32::MAX
	assert_eq!(muldiv_u32(u32::MAX, u32::MAX, u32::MAX), u32::MAX);
	// (25 * 15) / 5 should be 75
	assert_eq!(muldiv_u32(25, 15, 5), 75);
	// (10 * 10) / 1000 should give a saturated answer
	assert_eq!(muldiv_u32(10, 10, 1000), u32::MAX);
}

#[test]
fn accessors()
{
	let mut channel = Channel::default();
	assert!(channel.is_silent());
	assert_eq!(channel.ramp_length(), 0);
	channel.set_surround_sound();
	assert_eq!(channel.flags, ChannelFlags::Surround);
	channel.left_volume = 64;
	assert!(!channel.is_silent());
	channel.right_volume = 64;
	assert!(!channel.is_silent());
	channel.left_volume = 0;
	assert!(!channel.is_silent());
	channel.right_volume = 0;
	assert!(channel.is_silent());
	channel.ramp_length = 50;
	assert_eq!(channel.ramp_length(), 50);
}

#[test]
fn update_from_command()
{
	// Test that the channel defaults to the expected state
	let mut channel = Channel::default();
	assert_eq!(channel.row_note, 0);
	assert_eq!(channel.row_sample, 0);
	assert_eq!(channel.row_volume_effect, VolumeEffect::None);
	assert_eq!(channel.row_volume_param, 0);
	assert_eq!(channel.row_effect, Effect::None);
	assert_eq!(channel.row_param, 0);
	// Build a fake header and command to use to test with
	let header = Header {
		sample_count: 2,
		..Header::default()
	};
	let mut command = Command {
		sample: 1,
		note: 60,
		volume_effect: VolumeEffect::Volume,
		volume_param: 50,
		effect: Effect::Arpeggio,
		param: 0x25,
		arpeggio_index: 0,
	};
	// Set all the flags that should be cleared in the update call
	channel.flags = ChannelFlags::Tremolo |
		ChannelFlags::Arpeggio |
		ChannelFlags::Portamento |
		ChannelFlags::Glissando |
		ChannelFlags::Tremor |
		ChannelFlags::Panbrello;
	// Update the channel from that and test everything set properly
	channel.update_from_command(&command, &header);
	assert_eq!(channel.row_note, 60);
	assert_eq!(channel.row_sample, 1);
	assert_eq!(channel.row_volume_effect, VolumeEffect::Volume);
	assert_eq!(channel.row_volume_param, 50);
	assert_eq!(channel.row_effect, Effect::Arpeggio);
	assert_eq!(channel.row_param, 0x25);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Now set the sample to something outside what the header allows
	command.sample = 5;
	channel.update_from_command(&command, &header);
	// Sample should wind up invalidated
	assert_eq!(channel.row_sample, 0);
}

#[test]
fn apply_modex_delay_sample()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::ModExtended(EffectMod::DelaySample),
		..Channel::default()
	};
	let mut position_jump = None;
	let mut break_row = None;
	let mut pattern_loop_row = None;
	assert_eq!(mix_state.start_tick, 0);
	// Start with a 3 tick delay
	channel.row_param = 3;
	channel.process_effects(
		&mut mix_state,
		&[],
		&[],
		&[],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.extended_command, 0xd3);
	assert_eq!(mix_state.start_tick, 3);
	// Then a 0 tick delay
	channel.row_param = 0;
	channel.process_effects(
		&mut mix_state,
		&[],
		&[],
		&[],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.extended_command, 0xd0);
	assert_eq!(mix_state.start_tick, 0);
}

#[test]
fn apply_modex_loop()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::ModExtended(EffectMod::Loop),
		..Channel::default()
	};
	let mut position_jump = None;
	let mut break_row = None;
	let mut pattern_loop_row = None;
	// Start by marking this row as the first row in the effect, and validate it's stored properly
	mix_state.current_row = 2;
	channel.row_param = 0;
	channel.process_effects(
		&mut mix_state,
		&[],
		&[],
		&[],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.extended_command, 0x60);
	assert_eq!(channel.pattern_loop_start, 2);
	assert_eq!(channel.pattern_loop_count, 0);
	assert_eq!(pattern_loop_row, None);
	// Now change to a row a couple down and configure it to loop 4 times
	mix_state.current_row = 4;
	channel.row_param = 3;
	channel.process_effects(
		&mut mix_state,
		&[],
		&[],
		&[],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.extended_command, 0x63);
	assert_eq!(channel.pattern_loop_start, 2);
	assert_eq!(channel.pattern_loop_count, 3);
	assert_eq!(pattern_loop_row, Some(2));
	// Now run the effect enough times for it to complete
	for count in 1..=3 {
		channel.process_effects(
			&mut mix_state,
			&[],
			&[],
			&[],
			&mut position_jump,
			&mut break_row,
			&mut pattern_loop_row,
		);
		assert_eq!(channel.extended_command, 0x63);
		assert_eq!(channel.pattern_loop_start, 2);
		assert_eq!(channel.pattern_loop_count, 3 - count);
		assert_eq!(pattern_loop_row, Some(2));
	}
	// Apply the loop once more and check we can cancel it with the reset function
	channel.process_effects(
		&mut mix_state,
		&[],
		&[],
		&[],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.pattern_loop_count, 3);
	channel.reset_pattern_loop();
	assert_eq!(channel.pattern_loop_count, 0);
}

#[test]
fn apply_modex_delay_pattern()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::ModExtended(EffectMod::DelayPattern),
		..Channel::default()
	};
	let mut position_jump = None;
	let mut break_row = None;
	let mut pattern_loop_row = None;
	assert_eq!(mix_state.pattern_delay, 0);
	// Start with a 3 row delay
	channel.row_param = 3;
	channel.process_effects(
		&mut mix_state,
		&[],
		&[],
		&[],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.extended_command, 0xe3);
	assert_eq!(mix_state.pattern_delay, 3);
	// Then a 0 row delay
	channel.row_param = 0;
	channel.process_effects(
		&mut mix_state,
		&[],
		&[],
		&[],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.extended_command, 0xe0);
	assert_eq!(mix_state.pattern_delay, 0);
}

#[test]
fn apply_arpeggio()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::Arpeggio,
		period: 1024,
		note: 60,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	assert_eq!(channel.arpeggio, 0);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Check that applying an arpeggio with a 0 parameter, on a Protracker module, doens't work
	channel.apply_effects(&mut mix_state, &[], &[], 0x00, &mut break_row, &mut position_jump);
	assert_eq!(channel.arpeggio, 0);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Now switch to Scream Tracker 3 mode and retry with the parameter preset
	mix_state.module_type = ModuleType::S3m;
	channel.arpeggio = 0x35;
	channel.apply_effects(&mut mix_state, &[], &[], 0x00, &mut break_row, &mut position_jump);
	assert_eq!(channel.arpeggio, 0x35);
	assert_eq!(channel.flags, ChannelFlags::Arpeggio);
	// Now try actually setting the arpeggio normally
	channel.flags = ChannelFlags::none();
	channel.apply_effects(&mut mix_state, &[], &[], 0x16, &mut break_row, &mut position_jump);
	assert_eq!(channel.arpeggio, 0x16);
	assert_eq!(channel.flags, ChannelFlags::Arpeggio);
}

#[test]
fn apply_portamento_up()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::PortamentoUp,
		portamento: 1,
		period: 1024,
		fade_out_volume: 64,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Verify that a portamento up with a 0 parameter is ignored in Protracker module mode
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 1);
	// Verify that the effect parameter is stored but not acted on when on-or-before the starting tick for the effect
	channel.apply_effects(&mut mix_state, &[], &[], 10, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 10);
	assert_eq!(channel.period, 1024);
	// Now try applying it again, but this time after the starting tick
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 10, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 10);
	assert_eq!(channel.period, 984);
	// Now try applying another, but this time that will take us below the minimum period allowed
	channel.period = 60;
	channel.apply_effects(&mut mix_state, &[], &[], 5, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 5);
	assert_eq!(channel.period, 56);
	// And another in Impulse Tracker mode which should also cause note fade
	mix_state.module_type = ModuleType::It;
	assert_eq!(channel.flags, ChannelFlags::none());
	assert_eq!(channel.fade_out_volume, 64);
	channel.apply_effects(&mut mix_state, &[], &[], 5, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 5);
	assert_eq!(channel.period, 56);
	assert_eq!(channel.flags, ChannelFlags::NoteFade);
	assert_eq!(channel.fade_out_volume, 0);
	// Now try one with linear slides
	mix_state.header_flags = HeaderFlags::LinearSlides;
	channel.period = 4000;
	channel.flags = ChannelFlags::none();
	channel.apply_effects(&mut mix_state, &[], &[], 2, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 2);
	assert_eq!(channel.period, 3972);
	// Switch over into Impulse Tracker mode and apply a fine portamento slide
	mix_state.header_flags = HeaderFlags::none();
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0xf0, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 0xf0);
	assert_eq!(channel.period, 3972);
	// And another that actually does something
	channel.apply_effects(&mut mix_state, &[], &[], 0xf1, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 0xf1);
	assert_eq!(channel.period, 3968);
	// Now with linear slides, re-using the effects parameters from before
	mix_state.header_flags = HeaderFlags::LinearSlides;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 0xf1);
	assert_eq!(channel.period, 3954);
	// Now try that again with an extra fine portamento slide
	mix_state.header_flags = HeaderFlags::none();
	channel.apply_effects(&mut mix_state, &[], &[], 0xe0, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 0xe0);
	assert_eq!(channel.period, 3954);
	// And another that actually does something
	channel.apply_effects(&mut mix_state, &[], &[], 0xe1, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 0xe1);
	assert_eq!(channel.period, 3953);
	// Now with linear slides, re-using the effects parameters from before
	mix_state.header_flags = HeaderFlags::LinearSlides;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 0xe1);
	assert_eq!(channel.period, 3950);
	// Apply a fine portamento that takes us below minimum and validate bounding works
	mix_state.header_flags = HeaderFlags::none();
	channel.period = 60;
	channel.apply_effects(&mut mix_state, &[], &[], 0xf8, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 0xf8);
	assert_eq!(channel.period, 56);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Same again, but for extra fine
	channel.period = 60;
	channel.apply_effects(&mut mix_state, &[], &[], 0xe8, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 0xe8);
	assert_eq!(channel.period, 56);
	assert_eq!(channel.flags, ChannelFlags::none());
}

#[test]
fn apply_portamento_down()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::PortamentoDown,
		portamento: 1,
		period: 1024,
		fade_out_volume: 64,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Verify that a portamento up with a 0 parameter is ignored in Protracker module mode
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 1);
	// Verify that the effect parameter is stored but not acted on when on-or-before the starting tick for the effect
	channel.apply_effects(&mut mix_state, &[], &[], 10, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 10);
	assert_eq!(channel.period, 1024);
	// Now try applying it again, but this time after the starting tick
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 10, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 10);
	assert_eq!(channel.period, 1064);
	// Now try applying another, but this time that will take us above the maximum period allowed
	channel.period = 7036;
	channel.apply_effects(&mut mix_state, &[], &[], 5, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 5);
	assert_eq!(channel.period, 7040);
	// And another in Impulse Tracker mode which should also cause note fade
	mix_state.module_type = ModuleType::It;
	assert_eq!(channel.flags, ChannelFlags::none());
	assert_eq!(channel.fade_out_volume, 64);
	channel.apply_effects(&mut mix_state, &[], &[], 5, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 5);
	assert_eq!(channel.period, 7040);
	assert_eq!(channel.flags, ChannelFlags::NoteFade);
	assert_eq!(channel.fade_out_volume, 0);
	// Now try one with linear slides
	mix_state.header_flags = HeaderFlags::LinearSlides;
	channel.period = 4000;
	channel.flags = ChannelFlags::none();
	channel.apply_effects(&mut mix_state, &[], &[], 2, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 2);
	assert_eq!(channel.period, 4029);
	// Switch over into Impulse Tracker mode and apply a fine portamento slide
	mix_state.header_flags = HeaderFlags::none();
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0xf0, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 0xf0);
	assert_eq!(channel.period, 4029);
	// And another that actually does something
	channel.apply_effects(&mut mix_state, &[], &[], 0xf1, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 0xf1);
	assert_eq!(channel.period, 4033);
	// Now with linear slides, re-using the effects parameters from before
	mix_state.header_flags = HeaderFlags::LinearSlides;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 0xf1);
	assert_eq!(channel.period, 4048);
	// Now try that again with an extra fine portamento slide
	mix_state.header_flags = HeaderFlags::none();
	channel.apply_effects(&mut mix_state, &[], &[], 0xe0, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 0xe0);
	assert_eq!(channel.period, 4048);
	// And another that actually does something
	channel.apply_effects(&mut mix_state, &[], &[], 0xe1, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 0xe1);
	assert_eq!(channel.period, 4049);
	// Now with linear slides, re-using the effects parameters from before
	mix_state.header_flags = HeaderFlags::LinearSlides;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 0xe1);
	assert_eq!(channel.period, 4053);
	// Apply a fine portamento that takes us above maximum and validate bounding works
	mix_state.header_flags = HeaderFlags::none();
	channel.period = 7036;
	channel.apply_effects(&mut mix_state, &[], &[], 0xf8, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 0xf8);
	assert_eq!(channel.period, 7040);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Same again, but for extra fine
	channel.period = 7036;
	channel.apply_effects(&mut mix_state, &[], &[], 0xe8, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento, 0xe8);
	assert_eq!(channel.period, 7040);
	assert_eq!(channel.flags, ChannelFlags::none());
}

#[test]
fn apply_tone_portamento()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::TonePortamento,
		period: 4000,
		portamento_target: 5000,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// With the channel set to portamento down, run one on the start tick and check flags are right
	assert_eq!(channel.flags, ChannelFlags::none());
	channel.apply_effects(&mut mix_state, &[], &[], 10, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento_slide, 10);
	assert_eq!(channel.period, 4000);
	assert_eq!(channel.flags, ChannelFlags::Portamento);
	// Now try again with the parameter set to 0 and check we re-use the last one's parameter,
	// but actually do it as we run on a later tick
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento_slide, 10);
	assert_eq!(channel.period, 4040);
	// Try one more but this time with fine slides enabled
	mix_state.header_flags = HeaderFlags::LinearSlides;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento_slide, 10);
	assert_eq!(channel.period, 4189);
	// Re-disable fine slides and set the target for a little less than the distance traversed
	mix_state.header_flags = HeaderFlags::none();
	channel.portamento_target = 4200;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento_slide, 10);
	assert_eq!(channel.period, 4200);
	// Now setup for portamento up, using exactly the same slide parameters as before
	mix_state.header_flags = HeaderFlags::none();
	channel.period = 4000;
	channel.portamento_target = 3000;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento_slide, 10);
	assert_eq!(channel.period, 3960);
	// Try one more but this time with fine slides enabled
	mix_state.header_flags = HeaderFlags::LinearSlides;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento_slide, 10);
	assert_eq!(channel.period, 3820);
	// Re-disable fine slides and set the target for a little less than the distance traversed
	mix_state.header_flags = HeaderFlags::none();
	channel.portamento_target = 3800;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.portamento_slide, 10);
	assert_eq!(channel.period, 3800);
}

#[test]
fn apply_vibrato()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::Vibrato,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	assert_eq!(channel.vibrato_depth, 0);
	assert_eq!(channel.vibrato_speed, 0);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Check to see if applying vibrato works
	channel.apply_effects(&mut mix_state, &[], &[], 0x63, &mut break_row, &mut position_jump);
	assert_eq!(channel.vibrato_depth, 12);
	assert_eq!(channel.vibrato_speed, 6);
	assert_eq!(channel.flags, ChannelFlags::Vibrato);
	// And check to see that trying to re-use the effect settings works
	channel.flags = ChannelFlags::none();
	channel.apply_effects(&mut mix_state, &[], &[], 0x00, &mut break_row, &mut position_jump);
	assert_eq!(channel.vibrato_depth, 12);
	assert_eq!(channel.vibrato_speed, 6);
	assert_eq!(channel.flags, ChannelFlags::Vibrato);
}

#[test]
fn apply_tone_portamento_volume()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::TonePortamentoVolume,
		raw_volume: 64,
		period: 4000,
		portamento_target: 3000,
		portamento_slide: 0x01,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Run a pure tone portamento first
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0x00, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0x00);
	assert_eq!(channel.portamento_slide, 0x01);
	assert_eq!(channel.raw_volume, 64);
	assert_eq!(channel.period, 3996);
	assert_eq!(channel.flags, ChannelFlags::Portamento);
	// Now do a volume slide one
	channel.apply_effects(&mut mix_state, &[], &[], 0x01, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0x01);
	assert_eq!(channel.portamento_slide, 0x01);
	assert_eq!(channel.raw_volume, 62);
	assert_eq!(channel.period, 3992);
	assert_eq!(channel.flags, ChannelFlags::Portamento | ChannelFlags::FastVolumeRamp);
}

#[test]
fn apply_tone_portamento_volume_up()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::TonePortamentoVolumeUp,
		raw_volume: 64,
		period: 4000,
		portamento_target: 3000,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Try running a slide w/ volume up on the starting tick and make sure it does nothing than save parameters
	channel.apply_effects(&mut mix_state, &[], &[], 0x11, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0x10);
	assert_eq!(channel.portamento_slide, 0x01);
	assert_eq!(channel.raw_volume, 64);
	assert_eq!(channel.period, 4000);
	assert_eq!(channel.flags, ChannelFlags::Portamento);
	// Now re-run the command with a 0 parameter to make sure it does recall and applies everything properly
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0x10);
	assert_eq!(channel.portamento_slide, 0x01);
	assert_eq!(channel.raw_volume, 66);
	assert_eq!(channel.period, 3996);
	assert_eq!(channel.flags, ChannelFlags::Portamento | ChannelFlags::FastVolumeRamp);
}

#[test]
fn apply_tone_portamento_volume_down()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::TonePortamentoVolumeDown,
		raw_volume: 64,
		period: 4000,
		portamento_target: 5000,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Try running a slide w/ volume up on the starting tick and make sure it does nothing than save parameters
	channel.apply_effects(&mut mix_state, &[], &[], 0x11, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0x01);
	assert_eq!(channel.portamento_slide, 0x01);
	assert_eq!(channel.raw_volume, 64);
	assert_eq!(channel.period, 4000);
	assert_eq!(channel.flags, ChannelFlags::Portamento);
	// Now re-run the command with a 0 parameter to make sure it does recall and applies everything properly
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0x01);
	assert_eq!(channel.portamento_slide, 0x01);
	assert_eq!(channel.raw_volume, 62);
	assert_eq!(channel.period, 4004);
	assert_eq!(channel.flags, ChannelFlags::Portamento | ChannelFlags::FastVolumeRamp);
}

#[test]
fn apply_vibrato_volume()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::VibratoVolume,
		raw_volume: 64,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Check that applying vibrato volume on a tick after the start tick only marks for vibrato for a 0 parameter
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 64);
	assert_eq!(channel.flags, ChannelFlags::Vibrato);
	// And that it does nothing more on the starting tick with a valid parameter
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0x01, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 64);
	assert_eq!(channel.flags, ChannelFlags::Vibrato);
	// But that it applies properly otherwise
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0x01, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 62);
	assert_eq!(channel.flags, ChannelFlags::Vibrato | ChannelFlags::FastVolumeRamp);
	channel.apply_effects(&mut mix_state, &[], &[], 0x10, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 64);
	assert_eq!(channel.flags, ChannelFlags::Vibrato | ChannelFlags::FastVolumeRamp);
}

#[test]
fn apply_tremolo()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::Tremolo,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	assert_eq!(channel.tremolo_depth, 0);
	assert_eq!(channel.tremolo_speed, 0);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Check to see if applying tremolo works
	channel.apply_effects(&mut mix_state, &[], &[], 0x63, &mut break_row, &mut position_jump);
	assert_eq!(channel.tremolo_depth, 3);
	assert_eq!(channel.tremolo_speed, 6);
	assert_eq!(channel.flags, ChannelFlags::Tremolo);
	// And check to see that trying to re-use the effect settings works
	channel.flags = ChannelFlags::none();
	channel.apply_effects(&mut mix_state, &[], &[], 0x00, &mut break_row, &mut position_jump);
	assert_eq!(channel.tremolo_depth, 3);
	assert_eq!(channel.tremolo_speed, 6);
	assert_eq!(channel.flags, ChannelFlags::Tremolo);
}

#[test]
fn apply_offset()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::Offset,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	assert_eq!(channel.position_high, 0);
	assert_eq!(channel.position_low, 0);
	// Start by trying to apply the effect with the channel not having a valid length
	channel.apply_effects(&mut mix_state, &[], &[], 0x1c, &mut break_row, &mut position_jump);
	assert_eq!(channel.position_high, 0);
	assert_eq!(channel.position_low, 0);
	// Now try with the length set to something less than the offset
	channel.length = 0x00000ca7;
	channel.apply_effects(&mut mix_state, &[], &[], 0x1c, &mut break_row, &mut position_jump);
	assert_eq!(channel.position_high, 0x00000ca7);
	assert_eq!(channel.position_low, 0);
	// Try again with the length more but with the current tick not the start tick
	channel.length = 0xcafef00d;
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0x1c, &mut break_row, &mut position_jump);
	assert_eq!(channel.position_high, 0x00000ca7);
	assert_eq!(channel.position_low, 0);
	// And finally again but this time with the length more than the offset on the start tick
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0x1c, &mut break_row, &mut position_jump);
	assert_eq!(channel.position_high, 0x00001c00);
	assert_eq!(channel.position_low, 0);
}

#[test]
fn apply_sample_volume_slide()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::VolumeSlide,
		raw_volume: 64,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Apply a volume slide down and validate it gets ignored because we're on the start tick
	channel.apply_effects(&mut mix_state, &[], &[], 0x01, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0x01);
	assert_eq!(channel.raw_volume, 64);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Try again on the second tick of the row
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0x01, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0x01);
	assert_eq!(channel.raw_volume, 62);
	assert_eq!(channel.flags, ChannelFlags::FastVolumeRamp);
	// Now do a slide up for the same
	channel.apply_effects(&mut mix_state, &[], &[], 0x10, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0x10);
	assert_eq!(channel.raw_volume, 64);
	// Next, switch into Impulse Tracker mode and apply a fine slide up
	mix_state.module_type = ModuleType::It;
	mix_state.tick_count = 0;
	channel.flags = ChannelFlags::none();
	channel.apply_effects(&mut mix_state, &[], &[], 0x1f, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0x1f);
	assert_eq!(channel.fine_sample_volume_slide, 0x01);
	assert_eq!(channel.raw_volume, 66);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Then back down
	channel.apply_effects(&mut mix_state, &[], &[], 0xf1, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0xf1);
	assert_eq!(channel.fine_sample_volume_slide, 0x01);
	assert_eq!(channel.raw_volume, 64);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Check those both get ignored after the start tick
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0x1f, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0x1f);
	assert_eq!(channel.fine_sample_volume_slide, 0x01);
	assert_eq!(channel.raw_volume, 64);
	channel.apply_effects(&mut mix_state, &[], &[], 0xf1, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0xf1);
	assert_eq!(channel.fine_sample_volume_slide, 0x01);
	assert_eq!(channel.raw_volume, 64);
	// Try to apply a 0 amount fine slide down without fast slides
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0x0f, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0x0f);
	assert_eq!(channel.raw_volume, 34);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Then re-apply it via a 0 parameter on the second tick and validate it steps by 30
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0x00, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0x0f);
	assert_eq!(channel.raw_volume, 4);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Try to apply a 0 amount fine slide up without fast slides
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0xf0, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0xf0);
	assert_eq!(channel.raw_volume, 34);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Then re-apply it via a 0 parameter on the second tick and validate it steps by 30
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0x00, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0xf0);
	assert_eq!(channel.raw_volume, 64);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Finally, switch back to Protracker mode and validate applying a neither-up-nor-down slide does nothing
	mix_state.module_type = ModuleType::Mod;
	channel.apply_effects(&mut mix_state, &[], &[], 0x11, &mut break_row, &mut position_jump);
	assert_eq!(channel.sample_volume_slide, 0x11);
	assert_eq!(channel.raw_volume, 64);
	assert_eq!(channel.flags, ChannelFlags::FastVolumeRamp);
}

#[test]
fn apply_channel_volume_slide()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::ChannelVolumeSlide,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Start by trying to apply a slide down on the first tick
	channel.apply_effects(&mut mix_state, &[], &[], 0xf1, &mut break_row, &mut position_jump);
	assert_eq!(channel.channel_volume_slide, 0xf1);
	assert_eq!(channel.channel_volume, 63);
	// Then on the second tick using parameter recall, validating it does nothing
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0x00, &mut break_row, &mut position_jump);
	assert_eq!(channel.channel_volume_slide, 0xf1);
	assert_eq!(channel.channel_volume, 63);
	// Then back up, same setup
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0x1f, &mut break_row, &mut position_jump);
	assert_eq!(channel.channel_volume_slide, 0x1f);
	assert_eq!(channel.channel_volume, 64);
	// And second tick using parameter recall, validating it does nothing
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0x00, &mut break_row, &mut position_jump);
	assert_eq!(channel.channel_volume_slide, 0x1f);
	assert_eq!(channel.channel_volume, 64);
	// Check normal slides work - does nothing on first tick, works after
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0x01, &mut break_row, &mut position_jump);
	assert_eq!(channel.channel_volume_slide, 0x01);
	assert_eq!(channel.channel_volume, 64);
	channel.apply_effects(&mut mix_state, &[], &[], 0x10, &mut break_row, &mut position_jump);
	assert_eq!(channel.channel_volume_slide, 0x10);
	assert_eq!(channel.channel_volume, 64);
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0x01, &mut break_row, &mut position_jump);
	assert_eq!(channel.channel_volume_slide, 0x01);
	assert_eq!(channel.channel_volume, 63);
	channel.apply_effects(&mut mix_state, &[], &[], 0x10, &mut break_row, &mut position_jump);
	assert_eq!(channel.channel_volume_slide, 0x10);
	assert_eq!(channel.channel_volume, 64);
	// Test what happens if we try to go over the max channel volume
	channel.apply_effects(&mut mix_state, &[], &[], 0x10, &mut break_row, &mut position_jump);
	assert_eq!(channel.channel_volume_slide, 0x10);
	assert_eq!(channel.channel_volume, 64);
	// And below the minimum
	channel.channel_volume = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0x01, &mut break_row, &mut position_jump);
	assert_eq!(channel.channel_volume_slide, 0x01);
	assert_eq!(channel.channel_volume, 0);
}

#[test]
fn apply_global_volume_slide()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::GlobalVolumeSlide,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Start by trying to apply a slide down on the first tick
	channel.apply_effects(&mut mix_state, &[], &[], 0xf1, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.global_volume_slide, 0xf1);
	assert_eq!(mix_state.global_volume, 63);
	// Then on the second tick using parameter recall, validating it does nothing
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0x00, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.global_volume_slide, 0xf1);
	assert_eq!(mix_state.global_volume, 63);
	// Then back up, same setup
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0x1f, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.global_volume_slide, 0x1f);
	assert_eq!(mix_state.global_volume, 64);
	// And second tick using parameter recall, validating it does nothing
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0x00, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.global_volume_slide, 0x1f);
	assert_eq!(mix_state.global_volume, 64);
	// Check normal slides work - does nothing on first tick, works after
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0x01, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.global_volume_slide, 0x01);
	assert_eq!(mix_state.global_volume, 64);
	channel.apply_effects(&mut mix_state, &[], &[], 0x10, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.global_volume_slide, 0x10);
	assert_eq!(mix_state.global_volume, 64);
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0x01, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.global_volume_slide, 0x01);
	assert_eq!(mix_state.global_volume, 63);
	channel.apply_effects(&mut mix_state, &[], &[], 0x10, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.global_volume_slide, 0x10);
	assert_eq!(mix_state.global_volume, 64);
	// Test what happens if we try to go over the max channel volume
	mix_state.global_volume = 128;
	channel.apply_effects(&mut mix_state, &[], &[], 0x10, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.global_volume_slide, 0x10);
	assert_eq!(mix_state.global_volume, 128);
	// And below the minimum
	mix_state.global_volume = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0x01, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.global_volume_slide, 0x01);
	assert_eq!(mix_state.global_volume, 0);
}

#[test]
fn apply_position_jump()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::PositionJump,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Start by trying to apply the effect with the channel not having a valid length
	channel.apply_effects(&mut mix_state, &[], &[], 0x5a, &mut break_row, &mut position_jump);
	assert_eq!(position_jump, Some(0x5a));
}

#[test]
fn apply_pattern_break()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::PatternBreak,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Start by trying to apply the effect with the channel not having a valid length
	channel.apply_effects(&mut mix_state, &[], &[], 0x0f, &mut break_row, &mut position_jump);
	assert_eq!(break_row, Some(0x0f));
}

#[test]
fn apply_speed()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::Speed,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	assert_eq!(mix_state.speed, 6);
	// Start by trying to set the speed to 0
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.speed, 6);
	// Now adjust it up to 8
	channel.apply_effects(&mut mix_state, &[], &[], 8, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.speed, 8);
	// Try and set it to more than the max for a Protracker module
	channel.apply_effects(&mut mix_state, &[], &[], 128, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.speed, 8);
	// Now switch to Impulse Tracker mode and try again
	mix_state.module_type = ModuleType::It;
	channel.apply_effects(&mut mix_state, &[], &[], 128, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.speed, 128);
	// Scream Tracker 3 should also apply the same hightened limits
	mix_state.module_type = ModuleType::S3m;
	channel.apply_effects(&mut mix_state, &[], &[], 192, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.speed, 192);
}

#[test]
fn apply_modex_fine_portamento_up()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::ModExtended(EffectMod::FinePortamentoUp),
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Start by checking that a portamento up on a 0 period note is ignored
	channel.row_param = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.period, 0);
	// Then check that a portamento up of 0 is ignored
	channel.period = 4000;
	channel.row_param = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.period, 4000);
	// Next check that a non-zero portamento works but only on the first tick
	channel.row_param = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.period, 3996);
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.period, 3996);
	// And that trying to go below the minimum period clamps
	mix_state.tick_count = 0;
	channel.period = 60;
	channel.row_param = 15;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.period, 56);
}

#[test]
fn apply_modex_fine_portamento_down()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::ModExtended(EffectMod::FinePortamentoDown),
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Start by checking that a portamento up on a 0 period note is ignored
	channel.row_param = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.period, 0);
	// Then check that a portamento up of 0 is ignored
	channel.period = 4000;
	channel.row_param = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.period, 4000);
	// Next check that a non-zero portamento works but only on the first tick
	channel.row_param = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.period, 4004);
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.period, 4004);
	// And that trying to go below the minimum period clamps
	mix_state.tick_count = 0;
	channel.period = 7036;
	channel.row_param = 15;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.period, 7040);
}

#[test]
fn apply_modex_glissando()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::ModExtended(EffectMod::Glissando),
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Enable the glissando effect
	channel.row_param = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.flags, ChannelFlags::Glissando);
	// Provide something that's not 0 or 1 and check it's a no-op
	channel.row_param = 2;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.flags, ChannelFlags::Glissando);
	// Disable the glissando effect
	channel.row_param = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Provide something that's not 0 or 1 and check it's a no-op
	channel.row_param = 2;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.flags, ChannelFlags::none());
}

#[test]
fn apply_modex_vibrato_waveform()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::ModExtended(EffectMod::VibratoWaveform),
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Try setting the waveform to something higher than the max, checking it's set modulo
	channel.row_param = 15;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.vibrato_type, 7);
	// Try setting a normal wavform value
	channel.row_param = 4;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.vibrato_type, 4);
	// And that setting 0 works
	channel.row_param = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.vibrato_type, 0);
}

#[test]
fn apply_modex_finetune()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::ModExtended(EffectMod::Finetune),
		c4_speed: 8363,
		..Channel::default()
	};
	assert_eq!(channel.c4_speed, 8363);
	let mut break_row = None;
	let mut position_jump = None;
	// Try to set the fine tuning on the start tick and verify it works even for a 0 period note
	channel.row_param = 3;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.c4_speed, 8046);
	assert_eq!(channel.fine_tune, 3);
	assert_eq!(channel.period, 0);
	// Now try that again for a different tunning, but this time with a valid note and period
	channel.period = 4000;
	channel.note = 60;
	channel.row_param = 6;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.c4_speed, 8232);
	assert_eq!(channel.fine_tune, 6);
	assert_eq!(channel.period, 1736);
}

#[test]
fn apply_modex_tremolo_waveform()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::ModExtended(EffectMod::TremeloWaveform),
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Try setting the waveform to something higher than the max, checking it's set modulo
	channel.row_param = 15;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.tremolo_type, 7);
	// Try setting a normal wavform value
	channel.row_param = 4;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.tremolo_type, 4);
	// And that setting 0 works
	channel.row_param = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.tremolo_type, 0);
}

#[test]
fn apply_modex_fine_volume_up()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::ModExtended(EffectMod::FineVolumeUp),
		raw_volume: 116,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Check that applying no change results in.. no change..
	channel.row_param = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 116);
	// Test that applying a fine volume tweak works below the max volume
	channel.row_param = 4;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 124);
	// And that it properly saturates at max volume
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 128);
}

#[test]
fn apply_modex_fine_volume_down()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::ModExtended(EffectMod::FineVolumeDown),
		raw_volume: 12,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Check that applying no change results in.. no change..
	channel.row_param = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 12);
	// Test that applying a fine volume tweak works below the max volume
	channel.row_param = 4;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 4);
	// And that it properly saturates at max volume
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 0);
}

#[test]
fn apply_modex_cut()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::ModExtended(EffectMod::Cut),
		raw_volume: 64,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Set the cut to apply on tick 2, and verify it doesn't apply before then
	channel.row_param = 2;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 64);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Now set the tick to past it and verify it doesn't apply after
	mix_state.tick_count = 4;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 64);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Now verify it applies on the correct tick
	mix_state.tick_count = 2;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 0);
	assert_eq!(channel.flags, ChannelFlags::FastVolumeRamp);
}

#[test]
fn apply_modex_invert_loop()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::ModExtended(EffectMod::InvertLoop),
		increment: 65536.into(),
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Try to invert the loop once, make sure it's now negative
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.increment.as_i32(), -65536);
	// And again and make sure it's now positive
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.increment.as_i32(), 65536);
}

#[test]
fn apply_s3mex_glissando()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::S3MExtended(EffectS3m::Glissando),
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Enable the glissando effect
	channel.row_param = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.flags, ChannelFlags::Glissando);
	// Provide something that's not 0 or 1 and check it's a no-op
	channel.row_param = 2;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.flags, ChannelFlags::Glissando);
	// Disable the glissando effect
	channel.row_param = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Provide something that's not 0 or 1 and check it's a no-op
	channel.row_param = 2;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.flags, ChannelFlags::none());
}

#[test]
fn apply_s3mex_finetune()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::S3MExtended(EffectS3m::Finetune),
		c4_speed: 8363,
		..Channel::default()
	};
	assert_eq!(channel.c4_speed, 8363);
	let mut break_row = None;
	let mut position_jump = None;
	// Try to set the fine tuning on the start tick and verify it works even for a 0 period note
	channel.row_param = 3;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.c4_speed, 8046);
	assert_eq!(channel.fine_tune, 3);
	assert_eq!(channel.period, 0);
	// Now try that again for a different tunning, but this time with a valid note and period
	channel.period = 4000;
	channel.note = 60;
	channel.row_param = 6;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.c4_speed, 8232);
	assert_eq!(channel.fine_tune, 6);
	assert_eq!(channel.period, 1736);
}

#[test]
fn apply_s3mex_vibrato_waveform()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::S3MExtended(EffectS3m::VibratoWaveform),
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Try setting the waveform to something higher than the max, checking it's set modulo
	channel.row_param = 15;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.vibrato_type, 7);
	// Try setting a normal wavform value
	channel.row_param = 4;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.vibrato_type, 4);
	// And that setting 0 works
	channel.row_param = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.vibrato_type, 0);
	// Now do that all again in S3M mode
	mix_state.module_type = ModuleType::S3m;
	channel.row_param = 15;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.vibrato_type, 3);
	channel.row_param = 2;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.vibrato_type, 2);
}

#[test]
fn apply_s3mex_tremolo_waveform()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::S3MExtended(EffectS3m::TremeloWaveform),
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Try setting the waveform to something higher than the max, checking it's set modulo
	channel.row_param = 15;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.tremolo_type, 7);
	// Try setting a normal wavform value
	channel.row_param = 4;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.tremolo_type, 4);
	// And that setting 0 works
	channel.row_param = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.tremolo_type, 0);
	// Now do that all again in S3M mode
	mix_state.module_type = ModuleType::S3m;
	channel.row_param = 15;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.tremolo_type, 3);
	channel.row_param = 2;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.tremolo_type, 2);
}

#[test]
fn apply_s3mex_panning_waveform()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::S3MExtended(EffectS3m::PanningWaveform),
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Try setting the waveform to something higher than the max, checking it's set modulo
	channel.row_param = 15;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.panbrello_type, 7);
	// Try setting a normal wavform value
	channel.row_param = 4;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.panbrello_type, 4);
	// And that setting 0 works
	channel.row_param = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.panbrello_type, 0);
}

#[test]
fn apply_s3mex_frame_delay()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::S3MExtended(EffectS3m::FrameDelay),
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Set up a frame delay
	channel.row_param = 15;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.frame_delay, 15);
	// Reset it back to 0
	channel.row_param = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.frame_delay, 0);
}

#[test]
fn apply_s3mex_panning()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::S3MExtended(EffectS3m::Panning),
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Check nothing happens after the start tick
	mix_state.tick_count = 1;
	channel.row_param = 8;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_panning, 0);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Set the panning hard left on the start tick
	mix_state.tick_count = 0;
	channel.row_param = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_panning, 0);
	assert_eq!(channel.flags, ChannelFlags::FastVolumeRamp);
	// Set the panning hard right
	channel.row_param = 15;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_panning, 255);
	// And back to dead center
	channel.row_param = 8;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_panning, 136);
	channel.row_param = 7;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_panning, 119);
}

#[test]
fn apply_s3mex_offset()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::S3MExtended(EffectS3m::Offset),
		row_note: 60,
		length: 215040,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Check nothing happens after the start tick
	mix_state.tick_count = 1;
	channel.row_param = 8;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.position_high, 0);
	// But that it applies with clamping on the start tick
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.position_high, 215040);
	channel.row_param = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.position_high, 65536);
	// And that the effect does nothing for a row without a valid note
	channel.row_note = 0;
	channel.row_param = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.position_high, 65536);
}

#[test]
fn apply_s3mex_note_cut()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::S3MExtended(EffectS3m::NoteCut),
		raw_volume: 64,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Set the cut to apply on tick 2, and verify it doesn't apply before then
	channel.row_param = 2;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 64);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Now set the tick to past it and verify it doesn't apply after
	mix_state.tick_count = 4;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 64);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Now verify it applies on the correct tick
	mix_state.tick_count = 2;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 0);
	assert_eq!(channel.flags, ChannelFlags::FastVolumeRamp);
}

#[test]
fn apply_s3mex_pattern_delay()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::S3MExtended(EffectS3m::DelayPattern),
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Set up a pattern delay
	channel.row_param = 15;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.pattern_delay, 15);
	// Reset it back to 0
	channel.row_param = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.pattern_delay, 0);
}

#[test]
fn apply_tempo()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::Tempo,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	assert_eq!(mix_state.tempo, 125);
	// Start by trying to reduce the tempo by nothing
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.tempo, 125);
	// Now by 10
	channel.apply_effects(&mut mix_state, &[], &[], 5, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.tempo, 115);
	// Try and increase it by nothing
	channel.apply_effects(&mut mix_state, &[], &[], 16, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.tempo, 115);
	// And again but this time by 4
	channel.apply_effects(&mut mix_state, &[], &[], 18, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.tempo, 119);
	// Directly set the tempo to 32
	channel.apply_effects(&mut mix_state, &[], &[], 32, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.tempo, 32);
	// Try and reduce it by 2 (should ping back to 32)
	channel.apply_effects(&mut mix_state, &[], &[], 2, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.tempo, 32);
	// Now directly set it to the max
	channel.apply_effects(&mut mix_state, &[], &[], 255, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.tempo, 255);
	// And try to increase it by 2 (should stay stuck at 255)
	channel.apply_effects(&mut mix_state, &[], &[], 17, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.tempo, 255);
}

#[test]
fn apply_volume()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::Volume,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	assert_eq!(channel.raw_volume, 0);
	assert_eq!(channel.flags, ChannelFlags::none());
	// First try and change the volume to something more than the max on the wrong tick
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], u8::MAX, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 0);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Then again the same, but on the right tick
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], u8::MAX, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 128);
	assert_eq!(channel.flags, ChannelFlags::FastVolumeRamp);
	// Now to something a bit more reasonable
	channel.apply_effects(&mut mix_state, &[], &[], 32, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 64);
	// Then the max
	channel.apply_effects(&mut mix_state, &[], &[], 64, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 128);
	// And finally back to 0
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_volume, 0);
}

#[test]
fn apply_channel_volume()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::ChannelVolume,
		channel_volume: 0,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	assert_eq!(channel.channel_volume, 0);
	assert_eq!(channel.flags, ChannelFlags::none());
	// First try and change the volume to something more than the max
	channel.apply_effects(&mut mix_state, &[], &[], u8::MAX, &mut break_row, &mut position_jump);
	assert_eq!(channel.channel_volume, 0);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Then the max on the wrong tick
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 64, &mut break_row, &mut position_jump);
	assert_eq!(channel.channel_volume, 0);
	assert_eq!(channel.flags, ChannelFlags::none());
	// And again, but on the right tick
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 64, &mut break_row, &mut position_jump);
	assert_eq!(channel.channel_volume, 64);
	assert_eq!(channel.flags, ChannelFlags::FastVolumeRamp);
	// Now to something a bit more reasonable
	channel.apply_effects(&mut mix_state, &[], &[], 32, &mut break_row, &mut position_jump);
	assert_eq!(channel.channel_volume, 32);
	// And finally back to 0
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.channel_volume, 0);
}

#[test]
fn apply_global_volume()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::GlobalVolume,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Start by validating that non Impulse Tracker mode requests get doubled
	channel.apply_effects(&mut mix_state, &[], &[], 32, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.global_volume, 64);
	// Now go into Impulse Tracker mode and verify they *aren't* doubled
	mix_state.module_type = ModuleType::It;
	channel.apply_effects(&mut mix_state, &[], &[], 32, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.global_volume, 32);
	// Now check that asking for more than the max, in either mode, clamps properly
	channel.apply_effects(&mut mix_state, &[], &[], 192, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.global_volume, 128);
	mix_state.module_type = ModuleType::Mod;
	channel.apply_effects(&mut mix_state, &[], &[], 96, &mut break_row, &mut position_jump);
	assert_eq!(mix_state.global_volume, 128);
}

#[test]
fn apply_panning()
{
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::Panning,
		raw_panning: 128,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Try to pan to about mid-way left first in Impulse Tracker mode
	mix_state.module_type = ModuleType::It;
	channel.apply_effects(&mut mix_state, &[], &[], 64, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_panning, 64);
	assert_eq!(channel.flags, ChannelFlags::FastVolumeRamp);
	// Try again to mid-way right but on the second tick of the row
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 192, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_panning, 64);
	// Now switch to Scream Tracker 3 mode and try again going to mid-way right
	mix_state.module_type = ModuleType::S3m;
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 96, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_panning, 192);
	// Finally check that > 128 is ignored except for the special marker for surround sound
	channel.apply_effects(&mut mix_state, &[], &[], 160, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_panning, 192);
	channel.apply_effects(&mut mix_state, &[], &[], 164, &mut break_row, &mut position_jump);
	assert_eq!(channel.raw_panning, 128);
	assert_eq!(channel.flags, ChannelFlags::Surround | ChannelFlags::FastVolumeRamp);
}

#[test]
fn apply_panning_slide()
{
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::PanningSlide,
		raw_panning: 128,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Try to slide panning a little left first on the first tick - this should do nothing
	channel.apply_effects(&mut mix_state, &[], &[], 0x01, &mut break_row, &mut position_jump);
	assert_eq!(channel.panning_slide, 0x01);
	assert_eq!(channel.raw_panning, 128);
	// Then back right on the first tick
	channel.apply_effects(&mut mix_state, &[], &[], 0x10, &mut break_row, &mut position_jump);
	assert_eq!(channel.panning_slide, 0x10);
	assert_eq!(channel.raw_panning, 128);
	// Now switch to the second tick and try all that again
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0x01, &mut break_row, &mut position_jump);
	assert_eq!(channel.panning_slide, 0x01);
	assert_eq!(channel.raw_panning, 124);
	channel.apply_effects(&mut mix_state, &[], &[], 0x10, &mut break_row, &mut position_jump);
	assert_eq!(channel.panning_slide, 0x10);
	assert_eq!(channel.raw_panning, 128);
	// Now switch into Impulse tracker mode and do a repeat as non-first-tick slides should behave identically
	mix_state.module_type = ModuleType::It;
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0x01, &mut break_row, &mut position_jump);
	assert_eq!(channel.panning_slide, 0x01);
	assert_eq!(channel.raw_panning, 128);
	mix_state.tick_count = 1;
	// Check too that parameter recall works properly
	channel.apply_effects(&mut mix_state, &[], &[], 0x00, &mut break_row, &mut position_jump);
	assert_eq!(channel.panning_slide, 0x01);
	assert_eq!(channel.raw_panning, 124);
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0x10, &mut break_row, &mut position_jump);
	assert_eq!(channel.panning_slide, 0x10);
	assert_eq!(channel.raw_panning, 124);
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 0x00, &mut break_row, &mut position_jump);
	assert_eq!(channel.panning_slide, 0x10);
	assert_eq!(channel.raw_panning, 128);
	// Now check first tick slides do nothing after the first tick
	channel.apply_effects(&mut mix_state, &[], &[], 0x1f, &mut break_row, &mut position_jump);
	assert_eq!(channel.panning_slide, 0x1f);
	assert_eq!(channel.raw_panning, 128);
	channel.apply_effects(&mut mix_state, &[], &[], 0xf1, &mut break_row, &mut position_jump);
	assert_eq!(channel.panning_slide, 0xf1);
	assert_eq!(channel.raw_panning, 128);
	// And work on the first tick
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0x1f, &mut break_row, &mut position_jump);
	assert_eq!(channel.panning_slide, 0x1f);
	assert_eq!(channel.raw_panning, 132);
	channel.apply_effects(&mut mix_state, &[], &[], 0xf1, &mut break_row, &mut position_jump);
	assert_eq!(channel.panning_slide, 0xf1);
	assert_eq!(channel.raw_panning, 128);
	// Finally, check that bounding works properly
	channel.raw_panning = 256;
	channel.apply_effects(&mut mix_state, &[], &[], 0x1f, &mut break_row, &mut position_jump);
	assert_eq!(channel.panning_slide, 0x1f);
	assert_eq!(channel.raw_panning, 256);
	channel.raw_panning = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 0xf1, &mut break_row, &mut position_jump);
	assert_eq!(channel.panning_slide, 0xf1);
	assert_eq!(channel.raw_panning, 0);
}

#[test]
fn apply_fine_vibrato()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::FineVibrato,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	assert_eq!(channel.vibrato_depth, 0);
	assert_eq!(channel.vibrato_speed, 0);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Check to see if applying fine vibrato works
	channel.apply_effects(&mut mix_state, &[], &[], 0x63, &mut break_row, &mut position_jump);
	assert_eq!(channel.vibrato_depth, 3);
	assert_eq!(channel.vibrato_speed, 6);
	assert_eq!(channel.flags, ChannelFlags::Vibrato);
	// And check to see that trying to re-use the effect settings works
	channel.flags = ChannelFlags::none();
	channel.apply_effects(&mut mix_state, &[], &[], 0x00, &mut break_row, &mut position_jump);
	assert_eq!(channel.vibrato_depth, 3);
	assert_eq!(channel.vibrato_speed, 6);
	assert_eq!(channel.flags, ChannelFlags::Vibrato);
}

#[test]
fn apply_tremor()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::Tremor,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	// Check that setting a tremor after the first tick fails
	mix_state.tick_count = 1;
	channel.apply_effects(&mut mix_state, &[], &[], 1, &mut break_row, &mut position_jump);
	assert_eq!(channel.tremor, 0);
	assert_eq!(channel.flags, ChannelFlags::none());
	// But that setting one on the first tick does
	mix_state.tick_count = 0;
	channel.apply_effects(&mut mix_state, &[], &[], 4, &mut break_row, &mut position_jump);
	assert_eq!(channel.tremor, 4);
	assert_eq!(channel.flags, ChannelFlags::Tremor);
	// Check that a tremor with no parameter uses what's already there and sets the flag
	channel.flags = ChannelFlags::none();
	channel.apply_effects(&mut mix_state, &[], &[], 0, &mut break_row, &mut position_jump);
	assert_eq!(channel.tremor, 4);
	assert_eq!(channel.flags, ChannelFlags::Tremor);
}

#[test]
fn apply_panbrello()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_effect: Effect::Panbrello,
		..Channel::default()
	};
	let mut break_row = None;
	let mut position_jump = None;
	assert_eq!(channel.panbrello_depth, 0);
	assert_eq!(channel.panbrello_speed, 0);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Check to see if applying panbrello works
	channel.apply_effects(&mut mix_state, &[], &[], 0x63, &mut break_row, &mut position_jump);
	assert_eq!(channel.panbrello_depth, 3);
	assert_eq!(channel.panbrello_speed, 6);
	assert_eq!(channel.flags, ChannelFlags::Panbrello);
	// And check to see that trying to re-use the effect settings works
	channel.flags = ChannelFlags::none();
	channel.apply_effects(&mut mix_state, &[], &[], 0x00, &mut break_row, &mut position_jump);
	assert_eq!(channel.panbrello_depth, 3);
	assert_eq!(channel.panbrello_speed, 6);
	assert_eq!(channel.flags, ChannelFlags::Panbrello);
}

#[test]
fn apply_volume_effects()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		row_volume_effect: VolumeEffect::Volume,
		row_volume_param: 50,
		..Channel::default()
	};
	// Check that the volume parameter is properly set up from this
	channel.apply_volume_effects(&mix_state);
	assert_eq!(channel.volume_param, 50);
	// Next, set the parameter to 0 and check it's properly reconstituted applying a vibrato
	channel.volume_param = 0x23;
	channel.row_volume_effect = VolumeEffect::Vibrato;
	channel.row_volume_param = 0;
	channel.apply_volume_effects(&mix_state);
	assert_eq!(channel.flags, ChannelFlags::Vibrato);
	assert_eq!(channel.vibrato_depth, 12);
	assert_eq!(channel.vibrato_speed, 2);
	// Fine volume is only applied first tick for non-IT modules using the fine slides machinery, so check that's true
	mix_state.tick_count = 1;
	channel.flags = ChannelFlags::none();
	channel.row_volume_effect = VolumeEffect::FineVolumeUp;
	channel.row_volume_param = 5;
	channel.apply_volume_effects(&mix_state);
	assert_eq!(channel.flags, ChannelFlags::none());
	assert_eq!(channel.raw_volume, 0);
	assert_eq!(channel.fine_sample_volume_slide, 5);
	channel.row_volume_effect = VolumeEffect::FineVolumeDown;
	channel.apply_volume_effects(&mix_state);
	assert_eq!(channel.flags, ChannelFlags::none());
	assert_eq!(channel.raw_volume, 0);
	// Now try on the first tick and make sure volume ramping is set up
	mix_state.tick_count = 0;
	channel.row_volume_effect = VolumeEffect::FineVolumeUp;
	// Ensure the saved value from the last try is used in the fine volume machinery
	channel.row_volume_param = 0;
	channel.volume_param = 0;
	channel.apply_volume_effects(&mix_state);
	assert_eq!(channel.flags, ChannelFlags::FastVolumeRamp);
	assert_eq!(channel.raw_volume, 10);
	channel.flags = ChannelFlags::none();
	channel.row_volume_effect = VolumeEffect::FineVolumeDown;
	channel.apply_volume_effects(&mix_state);
	assert_eq!(channel.flags, ChannelFlags::FastVolumeRamp);
	assert_eq!(channel.raw_volume, 0);
	// Now do it again.. but this time, Impulse Tracker mode
	mix_state.module_type = ModuleType::It;
	channel.row_volume_effect = VolumeEffect::FineVolumeUp;
	channel.row_volume_param = 7;
	channel.flags = ChannelFlags::none();
	channel.apply_volume_effects(&mix_state);
	assert_eq!(channel.sample_volume_slide, 0x7f);
	assert_eq!(channel.fine_sample_volume_slide, 7);
	assert_eq!(channel.raw_volume, 14);
	assert_eq!(channel.flags, ChannelFlags::none());
	channel.row_volume_effect = VolumeEffect::FineVolumeDown;
	channel.apply_volume_effects(&mix_state);
	assert_eq!(channel.sample_volume_slide, 0xf7);
	assert_eq!(channel.fine_sample_volume_slide, 7);
	assert_eq!(channel.raw_volume, 0);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Now do normal slides in Impulse Tracker fast slides mode to check those apply okay
	mix_state.header_flags = HeaderFlags::FastSlides;
	channel.row_volume_effect = VolumeEffect::VolumeSlideUp;
	channel.row_volume_param = 3;
	channel.apply_volume_effects(&mix_state);
	assert_eq!(channel.sample_volume_slide, 0x30);
	assert_eq!(channel.raw_volume, 6);
	assert_eq!(channel.flags, ChannelFlags::none());
	channel.row_volume_effect = VolumeEffect::VolumeSlideDown;
	channel.apply_volume_effects(&mix_state);
	assert_eq!(channel.sample_volume_slide, 0x03);
	assert_eq!(channel.raw_volume, 0);
	assert_eq!(channel.flags, ChannelFlags::none());
}

fn make_sample() -> (Option<Rc<dyn Sample>>, Rc<[u8]>)
{
	let sample = Rc::new(SampleNative {
		data_index: 0,
		length: 5,
		fine_tune: 3,
		volume: 32,
		loop_start: 2,
		c4_speed: 8363,
		..SampleNative::default()
	});
	let sample_data = Rc::new([0, 64, 128, 192, 255]);
	(Some(sample), sample_data)
}

#[test]
fn sample_change_no_note()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		..Channel::default()
	};
	let mut position_jump = None;
	let mut break_row = None;
	let mut pattern_loop_row = None;
	let (sample, sample_data) = make_sample();
	// Start by checking that a new sample is not processed in on a tick other than the start tick
	mix_state.tick_count = 1;
	channel.row_sample = 1;
	channel.new_sample = 0;
	channel.process_effects(
		&mut mix_state,
		slice::from_ref(&sample),
		&[],
		&[Some(sample_data.clone())],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.row_sample, 1);
	assert_eq!(channel.new_sample, 0);
	// Now check that it's accepted on the start tick, but only to update the sample number and volume
	mix_state.tick_count = 0;
	assert_eq!(channel.raw_volume, 0);
	channel.process_effects(
		&mut mix_state,
		slice::from_ref(&sample),
		&[],
		&[Some(sample_data.clone())],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.new_sample, 1);
	assert_eq!(channel.raw_volume, 32);
	assert_eq!(channel.length, 0);
	assert_eq!(channel.loop_start, 0);
	assert_eq!(channel.loop_end, 0);
	assert_eq!(channel.c4_speed, 0);
	assert_eq!(channel.fine_tune, 0);
	assert_eq!(channel.new_sample_data, None);
	assert_eq!(channel.sample, None);
	assert!(!channel.is_active());
	// Try again, but this time in Impulse Tracker mode so the sample becomes fully applied.
	mix_state.module_type = ModuleType::It;
	channel.process_effects(
		&mut mix_state,
		slice::from_ref(&sample),
		&[],
		&[Some(sample_data.clone())],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.new_sample, 0);
	assert_eq!(channel.raw_volume, 32);
	assert_eq!(channel.length, 5);
	assert_eq!(channel.loop_start, 0);
	assert_eq!(channel.loop_end, 5);
	assert_eq!(channel.c4_speed, 8363);
	assert_eq!(channel.fine_tune, 3);
	assert_eq!(channel.new_sample_data, Some(sample_data));
	assert_eq!(channel.sample, sample);
	assert!(!channel.is_active());
}

#[test]
fn note_change()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		..Channel::default()
	};
	let mut position_jump = None;
	let mut break_row = None;
	let mut pattern_loop_row = None;
	let (sample, sample_data) = make_sample();
	// Start by checking that a new note is not processed in on a tick other than the start tick
	mix_state.tick_count = 1;
	channel.row_note = 60;
	channel.new_note = 0;
	channel.process_effects(
		&mut mix_state,
		slice::from_ref(&sample),
		&[],
		&[Some(sample_data.clone())],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.row_note, 60);
	assert_eq!(channel.new_note, 0);
	assert_eq!(channel.note, 0);
	// Now check that it's accepted on the start tick, but only to update the sample number and volume
	mix_state.tick_count = 0;
	channel.process_effects(
		&mut mix_state,
		slice::from_ref(&sample),
		&[],
		&[Some(sample_data.clone())],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.row_note, 60);
	assert_eq!(channel.new_note, 60);
	// Without a valid sample it should propagate no further
	assert_eq!(channel.note, 0);
}

#[test]
fn key_off()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		// Set up state for as though we're currently playing a note
		raw_volume: 128,
		new_note: 60,
		new_sample: 1,
		..Channel::default()
	};
	let mut position_jump = None;
	let mut break_row = None;
	let mut pattern_loop_row = None;
	let (sample, sample_data) = make_sample();
	assert_eq!(channel.raw_volume, 128);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Run the key off and check we end up with playback halted for the note
	channel.row_note = 0xff;
	channel.row_sample = 0;
	channel.process_effects(
		&mut mix_state,
		slice::from_ref(&sample),
		&[],
		&[Some(sample_data.clone())],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.row_note, 0xff);
	assert_eq!(channel.row_sample, 0);
	assert_eq!(channel.new_note, 60);
	assert_eq!(channel.new_sample, 1);
	assert_eq!(channel.raw_volume, 0);
	assert_eq!(channel.flags, ChannelFlags::FastVolumeRamp);
}

#[test]
fn note_off()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		// Set up state for as though we're currently playing a note
		raw_volume: 128,
		new_note: 60,
		new_sample: 1,
		..Channel::default()
	};
	let mut position_jump = None;
	let mut break_row = None;
	let mut pattern_loop_row = None;
	let (sample, sample_data) = make_sample();
	mix_state.module_type = ModuleType::It;
	assert_eq!(channel.raw_volume, 128);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Run the key off and check we end up with playback halted for the note
	channel.row_note = 0xff;
	channel.row_sample = 0;
	channel.process_effects(
		&mut mix_state,
		slice::from_ref(&sample),
		&[],
		&[Some(sample_data.clone())],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.row_note, 0xff);
	assert_eq!(channel.row_sample, 0);
	assert_eq!(channel.new_note, 60);
	assert_eq!(channel.new_sample, 1);
	assert_eq!(channel.raw_volume, 128);
	assert_eq!(channel.flags, ChannelFlags::NoteOff);
}

#[test]
fn note_cut()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		// Set up state for as though we're currently playing a note
		raw_volume: 128,
		new_note: 60,
		new_sample: 2,
		length: 5,
		fade_out_volume: 64,
		..Channel::default()
	};
	let mut position_jump = None;
	let mut break_row = None;
	let mut pattern_loop_row = None;
	let (sample, sample_data) = make_sample();
	assert_eq!(channel.raw_volume, 128);
	assert_eq!(channel.fade_out_volume, 64);
	assert_eq!(channel.flags, ChannelFlags::none());
	// Run the note cut and check we end up with the note cut and no longer playing
	channel.row_note = 0xfe;
	channel.row_sample = 1;
	channel.process_effects(
		&mut mix_state,
		slice::from_ref(&sample),
		&[],
		&[Some(sample_data.clone())],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.row_note, 0xfe);
	assert_eq!(channel.row_sample, 1);
	assert_eq!(channel.new_note, 60);
	assert_eq!(channel.new_sample, 1);
	assert_eq!(channel.raw_volume, 0);
	assert_eq!(channel.fade_out_volume, 0);
	assert_eq!(
		channel.flags,
		ChannelFlags::NoteOff | ChannelFlags::NoteFade | ChannelFlags::FastVolumeRamp
	);
	// Do that again, but in Impulse Tracker mode to validate the raw volume *does't* change
	mix_state.module_type = ModuleType::It;
	channel.new_sample = 2;
	channel.raw_volume = 96;
	channel.fade_out_volume = 256;
	channel.process_effects(
		&mut mix_state,
		slice::from_ref(&sample),
		&[],
		&[Some(sample_data.clone())],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.row_note, 0xfe);
	assert_eq!(channel.row_sample, 1);
	assert_eq!(channel.new_note, 60);
	assert_eq!(channel.new_sample, 1);
	assert_eq!(channel.raw_volume, 96);
	assert_eq!(channel.fade_out_volume, 0);
	assert_eq!(
		channel.flags,
		ChannelFlags::NoteOff | ChannelFlags::NoteFade | ChannelFlags::FastVolumeRamp
	);
}

#[test]
fn change_note_only()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		sample_offset: 5,
		..Channel::default()
	};
	let mut position_jump = None;
	let mut break_row = None;
	let mut pattern_loop_row = None;
	let (sample, sample_data) = make_sample();
	// Set up a new note and sample
	channel.row_note = 60;
	channel.row_sample = 1;
	channel.process_effects(
		&mut mix_state,
		slice::from_ref(&sample),
		&[],
		&[Some(sample_data.clone())],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.row_note, 60);
	assert_eq!(channel.row_sample, 1);
	assert_eq!(channel.new_note, 60);
	assert_eq!(channel.new_sample, 0);
	// Validate the sample got set up properly
	assert_eq!(channel.raw_volume, 32);
	assert_eq!(channel.length, 5);
	assert_eq!(channel.loop_start, 0);
	assert_eq!(channel.loop_end, 5);
	assert_eq!(channel.c4_speed, 8363);
	assert_eq!(channel.fine_tune, 3);
	assert_eq!(channel.sample_offset, 0);
	assert_eq!(channel.new_sample_data, Some(sample_data.clone()));
	assert_eq!(channel.sample, sample.clone());
	assert!(!channel.is_active());
	// Validate the note got set up properly
	assert_eq!(channel.note, 60);
	assert_eq!(channel.period, 1776);
	assert_eq!(channel.portamento_target, 1776);
	assert_eq!(channel.position_high, 0);
	assert_eq!(channel.position_low, 0);
	// Now  reset the row sample, and change the note _only_ w/ a stored sample offset
	channel.position_high = 5;
	channel.position_low = 0xffff;
	channel.sample_offset = 2;
	channel.row_note = 66;
	channel.row_sample = 0;
	channel.process_effects(
		&mut mix_state,
		slice::from_ref(&sample),
		&[],
		&[Some(sample_data.clone())],
		&mut position_jump,
		&mut break_row,
		&mut pattern_loop_row,
	);
	assert_eq!(channel.row_note, 66);
	assert_eq!(channel.row_sample, 0);
	assert_eq!(channel.new_note, 66);
	assert_eq!(channel.new_sample, 0);
	// Validate the sample got set up properly
	assert_eq!(channel.raw_volume, 32);
	assert_eq!(channel.length, 5);
	assert_eq!(channel.loop_start, 0);
	assert_eq!(channel.loop_end, 5);
	assert_eq!(channel.c4_speed, 8363);
	assert_eq!(channel.fine_tune, 3);
	assert_eq!(channel.sample_offset, 2);
	assert_eq!(channel.new_sample_data, Some(sample_data.clone()));
	assert_eq!(channel.sample, sample.clone());
	assert!(!channel.is_active());
	// Validate the note got set up properly
	assert_eq!(channel.note, 66);
	assert_eq!(channel.period, 1256);
	assert_eq!(channel.portamento_target, 1256);
	assert_eq!(channel.position_high, 5);
	assert_eq!(channel.position_low, 0);
}

#[test]
fn calc_tremolo()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		tremolo_depth: 4,
		tremolo_speed: 2,
		tremolo_position: 1,
		..Channel::default()
	};
	// Try and apply a tremolo on the first tick with no volume, check that does nothing
	assert_eq!(channel.apply_tremolo(&mix_state, 0), 0);
	assert_eq!(channel.tremolo_position, 1);
	// Now on the next tick with some volume and check that advances properly
	mix_state.tick_count = 1;
	assert_eq!(channel.apply_tremolo(&mix_state, 16), 3);
	assert_eq!(channel.tremolo_position, 3);
	// Now switch types and check that's happy too for each other the other 3
	channel.tremolo_type = 1;
	assert_eq!(channel.apply_tremolo(&mix_state, 16), 28);
	assert_eq!(channel.tremolo_position, 5);
	channel.tremolo_type = 2;
	assert_eq!(channel.apply_tremolo(&mix_state, 16), 31);
	assert_eq!(channel.tremolo_position, 7);
	channel.tremolo_type = 3;
	assert_eq!(channel.apply_tremolo(&mix_state, 16), -24);
	assert_eq!(channel.tremolo_position, 9);
	// Also make sure that advancement really doesn't happen before or on the start tick
	mix_state.tick_count = 0;
	assert_eq!(channel.apply_tremolo(&mix_state, 16), 5);
	assert_eq!(channel.tremolo_position, 9);
}

#[test]
fn calc_tremor()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		tremor: 0x23,
		tremor_tick: 10,
		..Channel::default()
	};
	// Check that on the first tick nothing happens outside of Scream Tracker 3 or Impulse Tracker mode
	assert_eq!(channel.apply_tremor(&mix_state, 16), 16);
	assert_eq!(channel.tremor_tick, 10);
	assert_eq!(channel.flags, ChannelFlags::FastVolumeRamp);
	// But that we process when it's Scream Tracker 3 regardless
	mix_state.module_type = ModuleType::S3m;
	assert_eq!(channel.apply_tremor(&mix_state, 16), 16);
	assert_eq!(channel.tremor_tick, 1);
	// Now step a tick, and go back into ProTracker mode to validate that operates properly
	mix_state.module_type = ModuleType::Mod;
	mix_state.tick_count = 1;
	assert_eq!(channel.apply_tremor(&mix_state, 16), 16);
	assert_eq!(channel.tremor_tick, 2);
	// Switch into Impusle tracker mode w/ new effects and check we tremor
	mix_state.module_type = ModuleType::It;
	assert_eq!(channel.apply_tremor(&mix_state, 16), 0);
	assert_eq!(channel.tremor_tick, 3);
	// But not in old effects mode
	mix_state.header_flags = HeaderFlags::OldITEffects;
	channel.tremor_tick = 2;
	assert_eq!(channel.apply_tremor(&mix_state, 16), 16);
	assert_eq!(channel.tremor_tick, 3);
}

#[test]
fn calc_note_fade()
{
	// Build our base state
	let mut channel = Channel {
		fade_out_volume: 16384,
		..Channel::default()
	};
	// Check that this does nothing when not using an instrument
	assert_eq!(channel.apply_note_fade(32), 32);
	assert_eq!(channel.fade_out_volume, 16384);
	// Build an instrument of sorts and assign it to the channel
	let instrument = Rc::new(InstrumentOld {
		data_index: 0,
		file_name: "".to_owned(),
		fade_out: 4096,
		new_note_action: NewNoteAction::NoteCut,
		dnc: 0,
		tracker_version: 0,
		sample_count: 0,
		name: "".to_owned(),
		sample_mapping: [0; 240],
		envelope: Envelope::default(),
	});
	channel.instrument = Some(instrument.clone());
	// See what happens applying that to the channel
	assert_eq!(channel.apply_note_fade(32), 4);
	assert_eq!(channel.fade_out_volume, 8192);
	// And again
	assert_eq!(channel.apply_note_fade(32), 0);
	assert_eq!(channel.fade_out_volume, 0);
	// And one last time for good measure
	assert_eq!(channel.apply_note_fade(32), 0);
	assert_eq!(channel.fade_out_volume, 0);
	// Finally, describe a new instrument that has no fade out and apply that too
	let instrument = Rc::new(InstrumentOld {
		data_index: 0,
		file_name: "".to_owned(),
		fade_out: 0,
		new_note_action: NewNoteAction::NoteCut,
		dnc: 0,
		tracker_version: 0,
		sample_count: 0,
		name: "".to_owned(),
		sample_mapping: [0; 240],
		envelope: Envelope::default(),
	});
	channel.instrument = Some(instrument.clone());
	assert_eq!(channel.apply_note_fade(32), 0);
	assert_eq!(channel.fade_out_volume, 0);
	channel.fade_out_volume = 16384;
	assert_eq!(channel.apply_note_fade(32), 32);
	assert_eq!(channel.fade_out_volume, 16384);
}

#[test]
fn calc_vibrato()
{
	// Build our base state
	let mut mix_state = make_mix_state();
	let mut channel = Channel {
		vibrato_depth: 6,
		vibrato_speed: 2,
		vibrato_position: 1,
		..Channel::default()
	};
	// Try and apply vibrato when vibrato is turned off on the channel
	assert_eq!(channel.apply_vibrato(&mix_state, 0), 0);
	assert_eq!(channel.vibrato_position, 1);
	// Try and apply a vibrato on the first tick, check that does nothing to position
	channel.flags = ChannelFlags::Vibrato;
	assert_eq!(channel.apply_vibrato(&mix_state, 1024), 1);
	assert_eq!(channel.vibrato_position, 1);
	// Now on the next tick with some volume and check that advances properly
	mix_state.tick_count = 1;
	assert_eq!(channel.apply_vibrato(&mix_state, 1024), 1);
	assert_eq!(channel.vibrato_position, 3);
	// Now switch types and check that's happy too for each other the other 3
	channel.vibrato_type = 1;
	assert_eq!(channel.apply_vibrato(&mix_state, 1024), 10);
	assert_eq!(channel.vibrato_position, 5);
	channel.vibrato_type = 2;
	assert_eq!(channel.apply_vibrato(&mix_state, 1024), 11);
	assert_eq!(channel.vibrato_position, 7);
	channel.vibrato_type = 3;
	assert_eq!(channel.apply_vibrato(&mix_state, 1024), -9);
	assert_eq!(channel.vibrato_position, 9);
	// Also make sure that advancement really doesn't happen before or on the start tick
	mix_state.tick_count = 0;
	assert_eq!(channel.apply_vibrato(&mix_state, 1024), 1);
	assert_eq!(channel.vibrato_position, 9);
	// Check we get the same results with old effects and double the depth
	mix_state.module_type = ModuleType::It;
	mix_state.header_flags = HeaderFlags::OldITEffects;
	channel.vibrato_depth = 12;
	assert_eq!(channel.apply_vibrato(&mix_state, 1024), 1);
	assert_eq!(channel.vibrato_position, 11);
	// Now try running linear slides
	mix_state.header_flags = HeaderFlags::LinearSlides;
	assert_eq!(channel.apply_vibrato(&mix_state, 1024), -14);
	assert_eq!(channel.vibrato_position, 11);
	channel.vibrato_depth = 6;
	assert_eq!(channel.apply_vibrato(&mix_state, 1024), -7);
	channel.vibrato_position = 3;
	channel.vibrato_depth = 12;
	assert_eq!(channel.apply_vibrato(&mix_state, 1024), 15);
	assert_eq!(channel.vibrato_position, 3);
	channel.vibrato_position = 0;
	channel.vibrato_depth = 6;
	assert_eq!(channel.apply_vibrato(&mix_state, 1024), 9);
	assert_eq!(channel.vibrato_position, 0);
}

#[test]
fn calc_auto_vibrato()
{
	// Start with a channel that has no sample associated with it, and check we get no auto-vibrato
	let mut mix_state = make_mix_state();
	let mut channel = Channel::default();
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1024, 0));
	// Now build a sample of sorts that has no auto-vibrato, and assign that
	let sample = Rc::new(SampleNative::default());
	channel.sample = Some(sample.clone());
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1024, 0));
	// Now one *with* auto-vibrato
	let mut sample = Rc::new(SampleNative {
		vibrato_speed: 64,
		vibrato_depth: 4,
		vibrato_type: 1,
		vibrato_rate: 0,
		..SampleNative::default()
	});
	channel.sample = Some(sample.clone());
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1020, 0));
	assert_eq!(channel.auto_vibrato_depth, 1024);
	assert_eq!(channel.auto_vibrato_position, 64);
	// Switch into Impulse Tracker mode and see how linear slides work
	mix_state.module_type = ModuleType::It;
	channel.auto_vibrato_position = 0;
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1027, -76));
	assert_eq!(channel.auto_vibrato_depth, 1024);
	assert_eq!(channel.auto_vibrato_position, 64);
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1020, 76));
	assert_eq!(channel.auto_vibrato_depth, 1024);
	assert_eq!(channel.auto_vibrato_position, 128);
	// Switch to Scream Tracker 3 mode for simpler calculations and run the other 5 waveform types
	mix_state.module_type = ModuleType::S3m;
	channel.sample = Some({
		Rc::make_mut(&mut sample).vibrato_speed = 32;
		Rc::make_mut(&mut sample).vibrato_type = 2;
		sample.clone()
	});
	channel.auto_vibrato_position = 64;
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1027, 0));
	assert_eq!(channel.auto_vibrato_depth, 1024);
	assert_eq!(channel.auto_vibrato_position, 96);
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1020, 0));
	assert_eq!(channel.auto_vibrato_depth, 1024);
	assert_eq!(channel.auto_vibrato_position, 128);
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1021, 0));
	assert_eq!(channel.auto_vibrato_depth, 1024);
	assert_eq!(channel.auto_vibrato_position, 160);
	channel.sample = Some({
		Rc::make_mut(&mut sample).vibrato_type = 3;
		sample.clone()
	});
	channel.auto_vibrato_position = 64;
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1021, 0));
	assert_eq!(channel.auto_vibrato_depth, 1024);
	assert_eq!(channel.auto_vibrato_position, 96);
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1020, 0));
	assert_eq!(channel.auto_vibrato_depth, 1024);
	assert_eq!(channel.auto_vibrato_position, 128);
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1027, 0));
	assert_eq!(channel.auto_vibrato_depth, 1024);
	assert_eq!(channel.auto_vibrato_position, 160);
	channel.sample = Some({
		Rc::make_mut(&mut sample).vibrato_type = 4;
		sample.clone()
	});
	channel.auto_vibrato_position = 64;
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1022, 0));
	assert_eq!(channel.auto_vibrato_depth, 1024);
	assert_eq!(channel.auto_vibrato_position, 97);
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1016, 0));
	assert_eq!(channel.auto_vibrato_depth, 1024);
	assert_eq!(channel.auto_vibrato_position, 130);
	channel.sample = Some({
		Rc::make_mut(&mut sample).vibrato_type = 0;
		Rc::make_mut(&mut sample).vibrato_rate = 4;
		sample.clone()
	});
	// While testing the FT2 sine table, might as well also test the non-zero rate handling
	channel.vibrato_depth = 12;
	channel.auto_vibrato_position = 0;
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1020, 0));
	assert_eq!(channel.auto_vibrato_depth, 1280);
	assert_eq!(channel.auto_vibrato_position, 32);
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1018, 0));
	assert_eq!(channel.auto_vibrato_depth, 1536);
	assert_eq!(channel.auto_vibrato_position, 64);
	// Run that with a note off and check no depth change happens
	channel.flags = ChannelFlags::NoteOff;
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1019, 0));
	assert_eq!(channel.auto_vibrato_depth, 1536);
	assert_eq!(channel.auto_vibrato_position, 96);
	// Now switch into Impulse Tracker mode one last time to finish the depth coverage
	mix_state.module_type = ModuleType::It;
	channel.auto_vibrato_depth = 3327;
	assert_eq!(channel.apply_auto_vibrato(&mix_state, 1024), (1023, -4));
	assert_eq!(channel.auto_vibrato_depth, 3072);
	assert_eq!(channel.auto_vibrato_position, 128);
}

#[test]
fn calc_panbrello()
{
	// Build our base state
	let mut channel = Channel {
		panbrello_depth: 4,
		panbrello_speed: 8,
		panbrello_position: 4,
		panning: 128,
		..Channel::default()
	};
	// Try and apply a panbrello without the channel flag set and check it does nothing
	channel.apply_panbrello();
	assert_eq!(channel.panbrello_position, 4);
	assert_eq!(channel.panning, 128);
	// Now try with it actually enabled for the channel
	channel.flags = ChannelFlags::Panbrello;
	channel.apply_panbrello();
	assert_eq!(channel.panbrello_position, 12);
	assert_eq!(channel.panning, 134);
	// Now switch types and check that's happy too for each other the other 3
	channel.panbrello_type = 1;
	channel.apply_panbrello();
	assert_eq!(channel.panbrello_position, 20);
	assert_eq!(channel.panning, 190);
	channel.panbrello_type = 2;
	channel.apply_panbrello();
	assert_eq!(channel.panbrello_position, 28);
	assert_eq!(channel.panning, 253);
	channel.panbrello_type = 3;
	channel.apply_panbrello();
	assert_eq!(channel.panbrello_position, 36);
	assert_eq!(channel.panning, 206);
}

#[test]
fn calc_volume_envelope()
{
	// Build a mix state and channel and validate that without an instrument the volume is returned unchanged
	let mut mix_state = make_mix_state();
	let mut channel = Channel::default();
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 64);
	// Now build an "instrument" with a volume envelope
	let mut instrument = Rc::new(InstrumentNew {
		data_index: 0,
		file_name: "".to_string(),
		new_note_action: NewNoteAction::NoteCut,
		dct: 0,
		dca: 0,
		fade_out: 16384,
		pitch_panning_seperation: 0,
		pitch_panning_center_note: 0,
		volume: 0,
		panning: 64,
		random_volume: 0,
		random_panning: 0,
		tracker_version: 0,
		sample_count: 0,
		name: "".to_string(),
		sample_mapping: [0; 240],
		envelopes: [
			Envelope {
				envelope_type: EnvelopeKind::Volume,
				..Envelope::default()
			},
			Envelope::default(),
			Envelope::default(),
		],
	});
	channel.instrument = Some(instrument.clone());
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 64);
	assert_eq!(channel.envelop_volume_position, 0);
	// Now actually enable the volume envelope
	channel.instrument = {
		Rc::make_mut(&mut instrument).envelopes[0].flags = EnvelopeFlags::Enabled;
		Some(instrument.clone())
	};
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 64);
	assert_eq!(channel.envelop_volume_position, 0);
	// And also provide some nodes so it's functional
	channel.instrument = {
		let envelope = &mut Rc::make_mut(&mut instrument).envelopes[0];
		envelope.node_count = 5;
		envelope.nodes[0] = EnvelopeNode {
			value: 0,
			tick: 0,
		};
		envelope.nodes[1] = EnvelopeNode {
			value: 128,
			tick: 10,
		};
		envelope.nodes[2] = EnvelopeNode {
			value: 104,
			tick: 15,
		};
		envelope.nodes[3] = EnvelopeNode {
			value: 16,
			tick: 20,
		};
		envelope.nodes[4] = EnvelopeNode {
			value: 0,
			tick: 30,
		};
		Some(instrument.clone())
	};
	// Test applying the volume envelope over a couple key areas
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 0);
	assert_eq!(channel.envelop_volume_position, 1);
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 12);
	assert_eq!(channel.envelop_volume_position, 2);
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 25);
	assert_eq!(channel.envelop_volume_position, 3);
	channel.envelop_volume_position = 10;
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 128);
	assert_eq!(channel.envelop_volume_position, 11);
	channel.envelop_volume_position = 15;
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 104);
	assert_eq!(channel.envelop_volume_position, 16);
	// Define a loop through the last 10 ticks
	channel.instrument = {
		let envelope = &mut Rc::make_mut(&mut instrument).envelopes[0];
		envelope.flags |= EnvelopeFlags::Loop;
		envelope.loop_begin = 3;
		envelope.loop_end = 4;
		Some(instrument.clone())
	};
	// Run the last couple ticks of the loop and check it wraps properly
	channel.envelop_volume_position = 29;
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 2);
	assert_eq!(channel.envelop_volume_position, 30);
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 0);
	assert_eq!(channel.envelop_volume_position, 20);
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 16);
	assert_eq!(channel.envelop_volume_position, 21);
	// Now a 0 tick loop and check that triggers a fade-out
	channel.instrument = {
		let envelope = &mut Rc::make_mut(&mut instrument).envelopes[0];
		envelope.loop_begin = 4;
		Some(instrument.clone())
	};
	channel.fade_out_volume = 16384;
	channel.envelop_volume_position = 30;
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 0);
	assert_eq!(channel.envelop_volume_position, 30);
	assert_eq!(channel.flags, ChannelFlags::NoteFade);
	assert_eq!(channel.fade_out_volume, 0);
	// Now set up a sustain loop on node 2
	channel.instrument = {
		let envelope = &mut Rc::make_mut(&mut instrument).envelopes[0];
		envelope.flags = EnvelopeFlags::Enabled | EnvelopeFlags::SustainLoop;
		envelope.sustain_loop_begin = 2;
		envelope.sustain_loop_end = 2;
		Some(instrument.clone())
	};
	channel.flags = ChannelFlags::none();
	// Check we stay in place, looping ad-infinitum till a note off event
	channel.envelop_volume_position = 15;
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 104);
	assert_eq!(channel.envelop_volume_position, 15);
	channel.flags |= ChannelFlags::NoteOff;
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 104);
	assert_eq!(channel.envelop_volume_position, 16);
	// Now check to see how the envelope reacts to reaching the end with, and without, a note off
	// and in Impusle Tracker mode vs otherwise
	channel.instrument = {
		let envelope = &mut Rc::make_mut(&mut instrument).envelopes[0];
		envelope.flags = EnvelopeFlags::Enabled;
		Some(instrument.clone())
	};
	channel.flags = ChannelFlags::none();
	channel.fade_out_volume = 16384;
	channel.envelop_volume_position = 30;
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 0);
	assert_eq!(channel.envelop_volume_position, 30);
	assert_eq!(channel.flags, ChannelFlags::NoteFade);
	assert_eq!(channel.fade_out_volume, 0);
	channel.flags = ChannelFlags::NoteOff;
	channel.instrument = {
		let envelope = &mut Rc::make_mut(&mut instrument).envelopes[0];
		envelope.node_count = 4;
		Some(instrument.clone())
	};
	channel.fade_out_volume = 16384;
	channel.envelop_volume_position = 20;
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 16);
	assert_eq!(channel.envelop_volume_position, 20);
	assert!(channel.flags.contains(ChannelFlags::NoteFade));
	assert_eq!(channel.fade_out_volume, 16384);
	mix_state.module_type = ModuleType::It;
	channel.flags = ChannelFlags::none();
	assert_eq!(channel.apply_volume_envelope(&mix_state, 64), 16);
	assert_eq!(channel.envelop_volume_position, 20);
	assert_eq!(channel.flags, ChannelFlags::NoteFade);
	assert_eq!(channel.fade_out_volume, 16384);
}

#[test]
fn calc_panning_envelope()
{
	// Build a channel and validate that without an instrument the panning is returned unchanged
	let mut channel = Channel {
		raw_panning: 128,
		panning: 128,
		..Channel::default()
	};
	channel.apply_panning_envelope();
	assert_eq!(channel.panning, 128);
	assert_eq!(channel.envelop_panning_position, 0);
	// Now build an "instrument" with a panning envelope
	let mut instrument = Rc::new(InstrumentNew {
		data_index: 0,
		file_name: "".to_string(),
		new_note_action: NewNoteAction::NoteCut,
		dct: 0,
		dca: 0,
		fade_out: 16384,
		pitch_panning_seperation: 0,
		pitch_panning_center_note: 0,
		volume: 0,
		panning: 64,
		random_volume: 0,
		random_panning: 0,
		tracker_version: 0,
		sample_count: 0,
		name: "".to_string(),
		sample_mapping: [0; 240],
		envelopes: [
			Envelope::default(),
			Envelope {
				envelope_type: EnvelopeKind::Panning,
				..Envelope::default()
			},
			Envelope::default(),
		],
	});
	channel.instrument = Some(instrument.clone());
	channel.apply_panning_envelope();
	assert_eq!(channel.panning, 128);
	assert_eq!(channel.envelop_panning_position, 0);
	// Now actually enable the panning envelope
	channel.instrument = {
		Rc::make_mut(&mut instrument).envelopes[1].flags = EnvelopeFlags::Enabled;
		Some(instrument.clone())
	};
	channel.apply_panning_envelope();
	assert_eq!(channel.panning, 128);
	assert_eq!(channel.envelop_panning_position, 0);
	// And also provide some nodes so it's functional
	channel.instrument = {
		let envelope = &mut Rc::make_mut(&mut instrument).envelopes[1];
		envelope.node_count = 4;
		envelope.nodes[0] = EnvelopeNode {
			value: 128,
			tick: 0,
		};
		envelope.nodes[1] = EnvelopeNode {
			value: 96,
			tick: 10,
		};
		envelope.nodes[2] = EnvelopeNode {
			value: 160,
			tick: 20,
		};
		envelope.nodes[3] = EnvelopeNode {
			value: 128,
			tick: 30,
		};
		Some(instrument.clone())
	};
	// Test applying the panning envelope over a couple key areas
	channel.apply_panning_envelope();
	assert_eq!(channel.panning, 128);
	assert_eq!(channel.envelop_panning_position, 1);
	channel.apply_panning_envelope();
	assert_eq!(channel.panning, 116);
	assert_eq!(channel.envelop_panning_position, 2);
	channel.apply_panning_envelope();
	assert_eq!(channel.panning, 104);
	assert_eq!(channel.envelop_panning_position, 3);
	channel.envelop_panning_position = 10;
	channel.apply_panning_envelope();
	assert_eq!(channel.panning, 0);
	assert_eq!(channel.envelop_panning_position, 11);
	channel.envelop_panning_position = 20;
	channel.apply_panning_envelope();
	assert_eq!(channel.panning, 256);
	assert_eq!(channel.envelop_panning_position, 21);
	// Define a loop through the envelope
	channel.instrument = {
		let envelope = &mut Rc::make_mut(&mut instrument).envelopes[1];
		envelope.flags |= EnvelopeFlags::Loop;
		envelope.loop_begin = 0;
		envelope.loop_end = 3;
		Some(instrument.clone())
	};
	// Run the last couple ticks of the loop and check it wraps properly
	channel.raw_panning = 96;
	channel.envelop_panning_position = 29;
	channel.apply_panning_envelope();
	assert_eq!(channel.panning, 108);
	assert_eq!(channel.envelop_panning_position, 30);
	channel.apply_panning_envelope();
	assert_eq!(channel.panning, 96);
	assert_eq!(channel.envelop_panning_position, 0);
	channel.apply_panning_envelope();
	assert_eq!(channel.panning, 96);
	assert_eq!(channel.envelop_panning_position, 1);
	// Now set up a sustain loop on node 2
	channel.instrument = {
		let envelope = &mut Rc::make_mut(&mut instrument).envelopes[1];
		envelope.flags = EnvelopeFlags::Enabled | EnvelopeFlags::SustainLoop;
		envelope.sustain_loop_begin = 2;
		envelope.sustain_loop_end = 2;
		Some(instrument.clone())
	};
	channel.raw_panning = 128;
	// Check we stay in place, looping ad-infinitum till a note off event
	channel.envelop_panning_position = 20;
	channel.apply_panning_envelope();
	assert_eq!(channel.panning, 256);
	assert_eq!(channel.envelop_panning_position, 20);
	channel.flags |= ChannelFlags::NoteOff;
	channel.apply_panning_envelope();
	assert_eq!(channel.panning, 256);
	assert_eq!(channel.envelop_panning_position, 21);
	// Now check to see how the envelope reacts to reaching the end
	channel.instrument = {
		let envelope = &mut Rc::make_mut(&mut instrument).envelopes[1];
		envelope.flags = EnvelopeFlags::Enabled;
		Some(instrument.clone())
	};
	channel.flags = ChannelFlags::none();
	channel.envelop_panning_position = 30;
	channel.apply_panning_envelope();
	assert_eq!(channel.panning, 128);
	assert_eq!(channel.envelop_panning_position, 30);
}

#[test]
fn calc_pitch_envelope()
{
	// Build a channel and validate that without an instrument the pitch (period) is returned unchanged
	let mut channel = Channel::default();
	assert_eq!(channel.apply_pitch_envelope(1024), 1024);
	// Now build an "instrument" with a pitch (period) envelope
	let mut instrument = Rc::new(InstrumentNew {
		data_index: 0,
		file_name: "".to_string(),
		new_note_action: NewNoteAction::NoteCut,
		dct: 0,
		dca: 0,
		fade_out: 16384,
		pitch_panning_seperation: 0,
		pitch_panning_center_note: 0,
		volume: 0,
		panning: 64,
		random_volume: 0,
		random_panning: 0,
		tracker_version: 0,
		sample_count: 0,
		name: "".to_string(),
		sample_mapping: [0; 240],
		envelopes: [Envelope::default(), Envelope::default(), Envelope {
			envelope_type: EnvelopeKind::Pitch,
			..Envelope::default()
		}],
	});
	channel.instrument = Some(instrument.clone());
	assert_eq!(channel.apply_pitch_envelope(1024), 1024);
	assert_eq!(channel.envelop_pitch_position, 0);
	// Now actually enable the pitch envelope
	channel.instrument = {
		Rc::make_mut(&mut instrument).envelopes[2].flags = EnvelopeFlags::Enabled;
		Some(instrument.clone())
	};
	assert_eq!(channel.apply_pitch_envelope(1024), 1024);
	assert_eq!(channel.envelop_pitch_position, 0);
	// And also provide some nodes so it's functional
	channel.instrument = {
		let envelope = &mut Rc::make_mut(&mut instrument).envelopes[2];
		envelope.node_count = 4;
		envelope.nodes[0] = EnvelopeNode {
			value: 128,
			tick: 0,
		};
		envelope.nodes[1] = EnvelopeNode {
			value: 96,
			tick: 10,
		};
		envelope.nodes[2] = EnvelopeNode {
			value: 160,
			tick: 20,
		};
		envelope.nodes[3] = EnvelopeNode {
			value: 128,
			tick: 30,
		};
		Some(instrument.clone())
	};
	// Test applying the pitch envelope over a couple key areas
	assert_eq!(channel.apply_pitch_envelope(1024), 1024);
	assert_eq!(channel.envelop_pitch_position, 1);
	assert_eq!(channel.apply_pitch_envelope(1024), 1117);
	assert_eq!(channel.envelop_pitch_position, 2);
	assert_eq!(channel.apply_pitch_envelope(1024), 1218);
	assert_eq!(channel.envelop_pitch_position, 3);
	channel.envelop_pitch_position = 10;
	assert_eq!(channel.apply_pitch_envelope(1024), 2572);
	assert_eq!(channel.envelop_pitch_position, 11);
	channel.envelop_pitch_position = 20;
	assert_eq!(channel.apply_pitch_envelope(1024), 408);
	assert_eq!(channel.envelop_pitch_position, 21);
	// Define a loop through the envelope
	channel.instrument = {
		let envelope = &mut Rc::make_mut(&mut instrument).envelopes[2];
		envelope.flags |= EnvelopeFlags::Loop;
		envelope.loop_begin = 0;
		envelope.loop_end = 3;
		Some(instrument.clone())
	};
	// Run the last couple ticks of the loop and check it wraps properly
	channel.envelop_pitch_position = 29;
	assert_eq!(channel.apply_pitch_envelope(1024), 913);
	assert_eq!(channel.envelop_pitch_position, 30);
	assert_eq!(channel.apply_pitch_envelope(1024), 1024);
	assert_eq!(channel.envelop_pitch_position, 0);
	assert_eq!(channel.apply_pitch_envelope(1024), 1024);
	assert_eq!(channel.envelop_pitch_position, 1);
	// Now set up a sustain loop on node 2
	channel.instrument = {
		let envelope = &mut Rc::make_mut(&mut instrument).envelopes[2];
		envelope.flags = EnvelopeFlags::Enabled | EnvelopeFlags::SustainLoop;
		envelope.sustain_loop_begin = 2;
		envelope.sustain_loop_end = 2;
		Some(instrument.clone())
	};
	// Check we stay in place, looping ad-infinitum till a note off event
	channel.envelop_pitch_position = 20;
	assert_eq!(channel.apply_pitch_envelope(1024), 408);
	assert_eq!(channel.envelop_pitch_position, 20);
	channel.flags |= ChannelFlags::NoteOff;
	assert_eq!(channel.apply_pitch_envelope(1024), 408);
	assert_eq!(channel.envelop_pitch_position, 21);
	// Now check to see how the envelope reacts to reaching the end
	channel.instrument = {
		let envelope = &mut Rc::make_mut(&mut instrument).envelopes[2];
		envelope.flags = EnvelopeFlags::Enabled;
		Some(instrument.clone())
	};
	channel.flags = ChannelFlags::none();
	channel.envelop_pitch_position = 30;
	assert_eq!(channel.apply_pitch_envelope(1024), 1024);
	assert_eq!(channel.envelop_pitch_position, 30);
}

#[test]
fn calc_sample_count()
{
	// Build a channel and check that the calculation returns 0 in some certain conditions
	let mut channel = Channel::default();
	assert_eq!(channel.calculate_sample_count(0), 0);
	assert_eq!(channel.calculate_sample_count(512), 0);
	channel.increment = I16d16 {
		high: 2,
		low: 1024,
	};
	assert_eq!(channel.calculate_sample_count(512), 0);
	// Now set up a 840 point sample on the channel
	channel.length = 840;
	channel.loop_end = 840;
	assert_eq!(channel.calculate_sample_count(512), 417);
	// Define a loop about half way down the sample
	channel.loop_start = 400;
	channel.flags = ChannelFlags::Loop;
	assert_eq!(channel.calculate_sample_count(512), 417);
	assert_eq!(channel.position_high, 0);
	// Check what happens when in the loop itself
	channel.position_high = 420;
	assert_eq!(channel.calculate_sample_count(512), 209);
	assert_eq!(channel.position_high, 420);
	// And what happens when we get to the end of the loop
	channel.position_high = 840;
	assert_eq!(channel.calculate_sample_count(512), 219);
	assert_eq!(channel.position_high, 400);
	assert_eq!(channel.increment.as_i32(), 0x00020400);
	// Now turn it into a ping-pong loop and check what happens there
	channel.position_high = 840;
	channel.position_low = 0x6c00;
	channel.flags |= ChannelFlags::PingPongLoop;
	assert_eq!(channel.calculate_sample_count(512), 219);
	assert_eq!(channel.position_high, 839);
	assert_eq!(channel.position_low, 37888);
	assert_eq!(channel.increment.as_i32(), 0xfffdfc00u32.cast_signed());
	assert!(channel.flags.contains(ChannelFlags::PingPongReverse));
	// Shuttle back to the start and make sure we do a turnaround nicely
	channel.position_high = 399;
	channel.position_low = 0;
	assert_eq!(channel.calculate_sample_count(512), 218);
	assert_eq!(channel.position_high, 401);
	assert_eq!(channel.position_low, 0);
	assert_eq!(channel.increment.as_i32(), 0x00020400);
	assert!(!channel.flags.contains(ChannelFlags::PingPongReverse));
	// Switch back out of ping-pong mode and set up a -ve traveling loop (reverse effect applied)
	// that went past the start of the loop
	channel.position_high = 399;
	channel.flags = ChannelFlags::Loop;
	channel.increment.negate();
	assert_eq!(channel.calculate_sample_count(512), 218);
	assert_eq!(channel.position_high, 401);
	assert_eq!(channel.position_low, 0);
}

#[test]
fn period_from_note()
{
	let mut mix_state = make_mix_state();
	let mut channel = Channel::default();
	// Test that invalid notes return 0 periods
	assert_eq!(channel.period_from_note(&mix_state, 0), 0);
	assert_eq!(channel.period_from_note(&mix_state, 254), 0);
	assert_eq!(channel.period_from_note(&mix_state, 255), 0);
	assert_eq!(channel.period_from_note(&mix_state, 241), 0);
	// Test what the minimum and maximum ProTracker notes give without fine tune
	assert_eq!(channel.period_from_note(&mix_state, 36), 7256);
	assert_eq!(channel.period_from_note(&mix_state, 107), 120);
	// And the extended octaves
	assert_eq!(channel.period_from_note(&mix_state, 1), 54784);
	assert_eq!(channel.period_from_note(&mix_state, 240), 0);
	assert_eq!(channel.period_from_note(&mix_state, 143), 15);
	// Now switch into Scream Tracker 3 mode and check what happens with 0 middle-C speed
	mix_state.module_type = ModuleType::S3m;
	assert_eq!(channel.period_from_note(&mix_state, 72), 907);
	// Check that standard middle-C speed gives the same result
	channel.c4_speed = 8363;
	assert_eq!(channel.period_from_note(&mix_state, 72), 907);
	// Then detuned down a little
	channel.c4_speed = 8046;
	assert_eq!(channel.period_from_note(&mix_state, 72), 942);
	// And then up a little
	channel.c4_speed = 8581;
	assert_eq!(channel.period_from_note(&mix_state, 72), 883);
	// Next enable linear slides and check those for a few different notes
	mix_state.header_flags = HeaderFlags::LinearSlides;
	assert_eq!(channel.period_from_note(&mix_state, 36), 7256);
	assert_eq!(channel.period_from_note(&mix_state, 107), 120);
	assert_eq!(channel.period_from_note(&mix_state, 1), 54784);
	assert_eq!(channel.period_from_note(&mix_state, 240), 0);
	assert_eq!(channel.period_from_note(&mix_state, 143), 15);
}
