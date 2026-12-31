// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

#[cfg(test)]
use std::fmt::Debug;
use std::fmt::Display;
use std::fs::File;
use std::rc::Rc;
use std::str::Utf8Error;
use std::{fmt, io};

use bitmask_enum::bitmask;

use self::mixer::ModuleMixer;
use self::mixer::channel::Channel;
use self::mixer::channel::frequency_tables::MOD_PERIODS;
use crate::FileInfo;

pub(crate) mod dos_charset;
mod loop_scanner;
mod mixer;

pub struct DecoderContext<'a>
{
	playback_buffer: Box<[u8]>,
	module: ModuleFile<'a>,
	file_info: FileInfo,
}

pub type SampleAllocation = Option<Rc<[u8]>>;

pub trait ModuleLoader
{
	fn load_file<'a>(file: &mut File) -> Result<ModuleFile<'a>, LoaderError>;
	fn load_header(file: &mut File) -> Result<Header, LoaderError>;
	fn load_sample<'a>(file: &mut File, data_index: usize) -> Result<Option<Rc<dyn Sample + 'a>>, LoaderError>;
	fn load_pattern(file: &mut File, channels: u8) -> Result<Option<Pattern>, LoaderError>;
	fn load_sample_data(
		file: &mut File,
		header: &Header,
		samples: &[Option<Rc<dyn Sample>>],
	) -> Result<Box<[SampleAllocation]>, LoaderError>;

	fn load_instrument<'a>(
		_file: &mut File,
		_header: &Header,
		_data_index: usize,
	) -> Result<Rc<dyn Instrument + 'a>, LoaderError>
	{
		Err(LoaderError::InvalidFile)
	}
}

pub struct ModuleFile<'a>
{
	module_type: ModuleType,
	header: Header,
	samples: Box<[Option<Rc<dyn Sample + 'a>>]>,
	patterns: Box<[Option<Pattern>]>,
	#[allow(unused)]
	instruments: Box<[Rc<dyn Instrument + 'a>]>,
	sample_data: Box<[Option<Rc<[u8]>>]>,

	// Mixer data
	mix_sample_rate: u32,
	mix_bits_per_sample: u8,
	tick_count: u32,
	start_tick: u32,
	samples_to_mix: usize,
	min_period: u32,
	max_period: u32,
	mix_channels: MixKind,
	current_row: u16,
	next_row: u16,
	rows_in_pattern: u16,
	speed: u8,
	tempo: u8,
	pattern: u16,
	current_order: u16,
	next_order: u16,
	#[allow(unused)]
	rows_per_beat: u32,
	samples_per_tick: u32,
	channels: Box<[Channel<'a>]>,
	active_mixer_channels: usize,
	mixer_channels: Box<[usize]>,

	global_volume: u16,
	global_volume_slide: u8,
	pattern_delay: u8,
	frame_delay: u8,
	mix_buffer: Box<[i32]>,
	dc_offset_left: i32,
	dc_offset_right: i32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ModuleType
{
	Mod,
	S3m,
	Stm,
	#[allow(unused)]
	Aon,
	#[allow(unused)]
	FC1x,
	It,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MixKind
{
	Mono,
	Stereo,
}

pub struct Header
{
	// Common fields
	pub name: String,
	#[allow(unused)]
	pub remark: String,
	pub sample_count: u16,
	pub instrument_count: u16,
	pub pattern_count: u16,
	pub channels: u8,
	pub orders: Box<[u8]>,
	pub panning: Option<Box<[u16]>>,
	pub flags: HeaderFlags,
	#[allow(unused)]
	pub creation_version: u16,
	#[allow(unused)]
	pub format_version: u16,
	// Offsets to where the sample headers and pattern data is in the file
	pub instrument_offsets: Option<Box<[u32]>>,
	pub sample_offsets: Option<Box<[u32]>>,
	pub pattern_offsets: Option<Box<[u32]>>,

	// MOD/AON
	#[allow(unused)]
	pub restart_pos: u8,

	// S3M
	#[allow(unused)]
	pub file_type: u8,
	pub global_volume: u8,
	pub initial_speed: u8,
	pub initial_tempo: u8,
	#[allow(unused)]
	pub master_volume: u8,
	pub channel_settings: [u8; 32],

	// IT
	#[allow(unused)]
	pub panning_separation: u8,
	pub volumes: [u8; 64],
	#[allow(unused)]
	pub pan_surround: [bool; 64],
}

#[bitmask(u8)]
pub enum HeaderFlags
{
	AmigaSlides = 1 << 0,
	AmigaLimits = 1 << 1,
	FastSlides = 1 << 2,
	LinearSlides = 1 << 3,
	OldITEffects = 1 << 4,
}

pub trait Instrument
{
	#[allow(unused)]
	#[must_use]
	fn data_index(&self) -> usize;
	#[must_use]
	fn fade_out(&self) -> u16;
	#[must_use]
	fn envelope_enabled(&self, kind: EnvelopeKind) -> bool;
	#[must_use]
	fn envelope_looped(&self, kind: EnvelopeKind) -> bool;
	#[must_use]
	fn envelope_carried(&self, kind: EnvelopeKind) -> bool;
	#[must_use]
	fn envelope_for(&self, kind: EnvelopeKind) -> &Envelope;
	#[must_use]
	fn is_panned(&self) -> bool;
	#[must_use]
	fn has_volume(&self) -> bool;
	#[must_use]
	fn panning(&self) -> u16;
	#[must_use]
	fn volume(&self) -> u8;
	#[must_use]
	fn new_note_action(&self) -> NewNoteAction;
	#[must_use]
	fn pitch_panning_seperation(&self) -> u8;
	#[must_use]
	fn pitch_panning_center_note(&self) -> u8;

	#[must_use]
	fn sample_mapping(&self) -> &[u8; 240];

	#[must_use]
	fn map_note(&self, note: u8) -> (u8, usize)
	{
		// If the note is a note off or note cut, they have special meaning, return already
		if note >= 254 {
			(note, 0)
		// Else if the note is out of range, return an invalid note and sample
		} else if !(1..=120).contains(&note) {
			(250, 0)
		// Otherwise map the note based on the mapping data
		} else {
			let entry = (note as usize - 1) << 1;
			let sample_mapping = self.sample_mapping();
			let mapped_note = sample_mapping[entry];
			let mapped_sample = sample_mapping[entry + 1] as usize;
			// If the resulting note is out of bounds, map it to the invalid note
			if (128..254).contains(&mapped_note) {
				(250, mapped_sample)
			// Otherwise if we got a valid mapping, turn the note into our internal format
			} else if mapped_note < 128 {
				(mapped_note + 1, mapped_sample)
			// Note off and note cut need to be returned as-is
			} else {
				(mapped_note, mapped_sample)
			}
		}
	}
}

#[derive(Clone, Copy)]
#[repr(u8)]
pub enum NewNoteAction
{
	NoteCut = 0,
	Continue = 1,
	NoteOff = 2,
	NoteFade = 3,
}

pub struct InstrumentOld
{
	pub data_index: usize,
	#[allow(unused)]
	pub file_name: String,
	pub fade_out: u16,
	pub new_note_action: NewNoteAction,
	pub dnc: u8,
	#[allow(unused)]
	pub tracker_version: u16,
	#[allow(unused)]
	pub sample_count: u8,
	#[allow(unused)]
	pub name: String,
	pub sample_mapping: [u8; 240],
	pub envelope: Envelope,
}

#[cfg_attr(test, derive(Clone))]
pub struct InstrumentNew
{
	pub data_index: usize,
	#[allow(unused)]
	pub file_name: String,
	pub new_note_action: NewNoteAction,
	pub dct: u8,
	pub dca: u8,
	pub fade_out: u16,
	pub pitch_panning_seperation: u8,
	pub pitch_panning_center_note: u8,
	pub volume: u8,
	pub panning: u8,
	#[allow(unused)]
	pub random_volume: u8,
	#[allow(unused)]
	pub random_panning: u8,
	#[allow(unused)]
	pub tracker_version: u16,
	#[allow(unused)]
	pub sample_count: u8,
	#[allow(unused)]
	pub name: String,
	pub sample_mapping: [u8; 240],
	pub envelopes: [Envelope; 3],
}

#[cfg_attr(test, derive(Clone, Default))]
pub struct Envelope
{
	#[allow(unused)]
	pub envelope_type: EnvelopeKind,
	pub flags: EnvelopeFlags,
	pub node_count: u8,
	pub loop_begin: u8,
	pub loop_end: u8,
	pub sustain_loop_begin: u8,
	pub sustain_loop_end: u8,
	pub nodes: [EnvelopeNode; 25],
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Default))]
#[repr(usize)]
pub enum EnvelopeKind
{
	#[cfg_attr(test, default)]
	Volume,
	Panning,
	Pitch,
}

#[bitmask(u8)]
pub enum EnvelopeFlags
{
	Enabled = 1 << 0,
	Loop = 1 << 1,
	SustainLoop = 1 << 2,
	Carried = 1 << 3,
	AsFilterEnvelope = 1 << 7,
}

#[derive(Default, Clone, Copy)]
pub struct EnvelopeNode
{
	pub value: u8,
	pub tick: u16,
}

pub trait Sample
{
	#[must_use]
	fn sample_type(&self) -> SampleType;
	#[must_use]
	fn data_index(&self) -> usize;
	#[must_use]
	fn length(&self) -> usize;
	#[must_use]
	fn loop_begin(&self) -> u32;
	#[must_use]
	fn loop_end(&self) -> u32;
	#[must_use]
	fn sustain_loop_begin(&self) -> u32;
	#[must_use]
	fn sustain_loop_end(&self) -> u32;
	#[must_use]
	fn fine_tune(&self) -> u8;
	#[must_use]
	fn c4_speed(&self) -> u32;
	#[must_use]
	fn volume(&self) -> u8;
	#[must_use]
	fn sample_volume(&self) -> u8;
	#[must_use]
	fn vibrato_speed(&self) -> u8;
	#[must_use]
	fn vibrato_depth(&self) -> u8;
	#[must_use]
	fn vibrato_type(&self) -> u8;
	#[must_use]
	fn vibrato_rate(&self) -> u8;
	#[must_use]
	fn panning(&self) -> u16;

	// These 4 are for loader use only
	#[must_use]
	fn data_offset(&self) -> u32;
	#[must_use]
	fn packing(&self) -> u8;
	#[must_use]
	fn is_present(&self) -> bool;
	#[must_use]
	fn is_compressed(&self) -> bool;

	#[must_use]
	fn is_16_bit(&self) -> bool;
	#[must_use]
	fn is_stereo(&self) -> bool;
	#[must_use]
	fn is_looped(&self) -> bool;
	#[must_use]
	fn is_sustain_looped(&self) -> bool;
	#[must_use]
	fn is_bidi_looped(&self) -> bool;
	#[must_use]
	fn is_panned(&self) -> bool;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SampleType
{
	Native(u8),
	#[allow(unused)]
	Adlib(u8),
}

#[cfg_attr(test, derive(Clone))]
pub struct SampleNative
{
	pub sample_type: u8,
	pub data_index: usize,
	#[allow(unused)]
	pub name: String,
	pub length: u32,
	pub fine_tune: u8,
	pub volume: u8,
	pub instrument_volume: u8,
	pub loop_start: u32,
	pub loop_end: u32,
	#[allow(unused)]
	pub file_name: String,
	pub sample_offset: u32,
	pub packing: u8,
	pub flags: SampleFlags,
	pub c4_speed: u32,
	pub default_panning: u8,
	pub sustain_loop_begin: u32,
	pub sustain_loop_end: u32,
	pub vibrato_speed: u8,
	pub vibrato_depth: u8,
	pub vibrato_type: u8,
	pub vibrato_rate: u8,
}

#[bitmask(u8)]
pub enum SampleFlags
{
	Loop = 1 << 0,
	Stereo = 1 << 1,
	Sample16Bit = 1 << 2,
	PingPongLoop = 1 << 3,
	LReverse = 1 << 4,
	SustainLoop = 1 << 5,

	// For loader use only
	Compressed = 1 << 6,
	Present = 1 << 7,
}

pub struct Pattern
{
	pub commands: Box<[Box<[Command]>]>,
	pub rows: u16,
}

#[derive(Default, Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub struct Command
{
	sample: u8,
	note: u8,
	volume_effect: VolumeEffect,
	volume_param: u8,
	effect: Effect,
	param: u8,
	#[allow(unused)]
	arpeggio_index: u8,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum VolumeEffect
{
	#[default]
	None,
	Volume,
	Panning,
	FineVolumeUp,
	FineVolumeDown,
	VolumeSlideUp,
	VolumeSlideDown,
	PortamentoUp,
	PortamentoDown,
	TonePortamento,
	Vibrato,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Effect
{
	#[default]
	None,
	Arpeggio,
	PortamentoUp,
	PortamentoDown,
	TonePortamento,
	Vibrato,
	TonePortamentoVolume,
	VibratoVolume,
	Tremolo,
	Offset,
	VolumeSlide,
	PositionJump,
	PatternBreak,
	Speed,
	ModExtended(EffectMod),
	S3MExtended(EffectS3m),
	Retrigger,
	Tempo,
	Volume,
	Panning,
	FineVibrato,
	ChannelVolume,
	ChannelVolumeSlide,
	Tremor,
	PanningSlide,
	GlobalVolume,
	GlobalVolumeSlide,
	Panbrello,
	#[allow(unused)]
	TonePortamentoVolumeUp,
	#[allow(unused)]
	TonePortamentoVolumeDown,
	DisabledPositionJump,
	DisabledPatternBreak,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
#[repr(u8)]
pub enum EffectMod
{
	Filter,
	FinePortamentoUp,
	FinePortamentoDown,
	Glissando,
	VibratoWaveform,
	Finetune,
	Loop,
	TremeloWaveform,
	Unused,
	Retrigger,
	FineVolumeUp,
	FineVolumeDown,
	Cut,
	DelaySample,
	DelayPattern,
	InvertLoop,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
#[repr(u8)]
pub enum EffectS3m
{
	Filter,
	Glissando,
	Finetune,
	VibratoWaveform,
	TremeloWaveform,
	PanningWaveform,
	FrameDelay,
	Envelope,
	Panning,
	ChannelEffect,
	Offset,
	Loop,
	NoteCut,
	DelaySample,
	DelayPattern,
	// FunkRepeat?
}

#[cfg_attr(test, derive(Debug))]
pub enum LoaderError
{
	Io(io::Error),
	Str(Utf8Error),
	InvalidFile,
}

pub enum MixerError
{
	EndOfFile,
	InsufficientBufferSpace,
}

const MIX_BUFFER_SIZE: usize = 512;

impl DecoderContext<'_>
{
	pub fn new_for<Module: ModuleLoader>(mut file: File) -> Result<Self, LoaderError>
	{
		let mut module = Module::load_file(&mut file)?;
		let mut file_info = module.build_file_info();
		module.init_mixer(&mut file_info);
		Ok(Self {
			playback_buffer: unsafe { Box::new_zeroed_slice(8192).assume_init() },
			module,
			file_info,
		})
	}

	pub fn playback_buffer(&self) -> &[u8]
	{
		&self.playback_buffer
	}

	pub fn file_info(&self) -> &FileInfo
	{
		&self.file_info
	}

	pub fn fill_buffer(&mut self, buffer: &mut [u8]) -> Result<usize, MixerError>
	{
		self.module.mix(buffer)
	}
}

impl<'a> ModuleFile<'a>
{
	#[allow(clippy::too_many_arguments)]
	pub fn new(
		module_type: ModuleType,
		header: Header,
		samples: Box<[Option<Rc<dyn Sample + 'a>>]>,
		patterns: Box<[Option<Pattern>]>,
		instruments: Box<[Rc<dyn Instrument + 'a>]>,
		sample_data: Box<[Option<Rc<[u8]>>]>,
		min_period: u32,
		max_period: u32,
	) -> Self
	{
		Self {
			module_type,
			header,
			samples,
			patterns,
			instruments,
			sample_data,

			mix_sample_rate: 0,
			mix_bits_per_sample: 0,
			tick_count: 0,
			start_tick: 0,
			samples_to_mix: 0,
			min_period,
			max_period,
			mix_channels: MixKind::Mono,
			current_row: 0,
			next_row: 0,
			rows_in_pattern: 0,
			speed: 0,
			tempo: 0,
			pattern: 0,
			current_order: 0,
			next_order: 0,
			rows_per_beat: 0,
			samples_per_tick: 0,
			channels: Box::default(),
			active_mixer_channels: 0,
			mixer_channels: Box::default(),

			global_volume: 0,
			global_volume_slide: 0,
			pattern_delay: 0,
			frame_delay: 0,
			// * 2 because 2 channels, and the size is the per-channel size
			mix_buffer: unsafe { Box::new_zeroed_slice(MIX_BUFFER_SIZE * 2).assume_init() },
			dc_offset_left: 0,
			dc_offset_right: 0,
		}
	}

	pub fn build_file_info(&self) -> FileInfo
	{
		let mut info = FileInfo {
			sample_rate: 44100,
			bits_per_sample: 16,
			// XXX: This is not right for all module file formats, but close enough for the sec
			channels: 2,
			..FileInfo::default()
		};
		if !self.header.name.is_empty() {
			info.title = self.header.name.clone();
		}
		info
	}
}

impl MixKind
{
	pub fn new(info: &FileInfo) -> Self
	{
		if info.channels == 1 {
			Self::Mono
		} else {
			Self::Stereo
		}
	}

	pub fn as_usize(&self) -> usize
	{
		match self {
			Self::Mono => 1,
			Self::Stereo => 2,
		}
	}

	pub fn as_u16(&self) -> u16
	{
		self.as_usize() as u16
	}
}

impl Default for Header
{
	fn default() -> Self
	{
		Self {
			name: "".to_owned(),
			remark: "".to_owned(),
			sample_count: 0,
			instrument_count: 0,
			pattern_count: 0,
			channels: 0,
			orders: Box::default(),
			panning: None,
			flags: HeaderFlags::none(),
			creation_version: 0,
			format_version: 0,
			instrument_offsets: None,
			sample_offsets: None,
			pattern_offsets: None,

			restart_pos: 255,

			file_type: 0,
			global_volume: 64,
			initial_speed: 6,
			initial_tempo: 125,
			master_volume: 64,
			channel_settings: [0; 32],

			panning_separation: 128,
			volumes: [64; 64],
			pan_surround: [false; 64],
		}
	}
}

impl<'a> PartialEq for dyn Instrument + 'a
{
	fn eq(&self, other: &Self) -> bool
	{
		self.data_index() == other.data_index()
	}
}

impl Eq for dyn Instrument {}

impl Instrument for InstrumentOld
{
	fn data_index(&self) -> usize
	{
		self.data_index
	}

	fn fade_out(&self) -> u16
	{
		self.fade_out
	}

	fn envelope_enabled(&self, kind: EnvelopeKind) -> bool
	{
		match kind {
			EnvelopeKind::Volume => self.envelope.is_enabled(),
			_ => false,
		}
	}

	fn envelope_looped(&self, kind: EnvelopeKind) -> bool
	{
		match kind {
			EnvelopeKind::Volume => self.envelope.is_looped(),
			_ => false,
		}
	}

	fn envelope_carried(&self, kind: EnvelopeKind) -> bool
	{
		match kind {
			EnvelopeKind::Volume => self.envelope.is_carried(),
			_ => false,
		}
	}

	fn envelope_for(&self, kind: EnvelopeKind) -> &Envelope
	{
		match kind {
			EnvelopeKind::Volume => &self.envelope,
			_ => panic!("Instrument doesn't support non-volume envelopes"),
		}
	}

	fn is_panned(&self) -> bool
	{
		false
	}

	fn has_volume(&self) -> bool
	{
		false
	}

	fn panning(&self) -> u16
	{
		0
	}

	fn volume(&self) -> u8
	{
		0
	}

	fn new_note_action(&self) -> NewNoteAction
	{
		self.new_note_action
	}

	fn pitch_panning_seperation(&self) -> u8
	{
		0
	}

	fn pitch_panning_center_note(&self) -> u8
	{
		0
	}

	fn sample_mapping(&self) -> &[u8; 240]
	{
		&self.sample_mapping
	}
}

impl Instrument for InstrumentNew
{
	fn data_index(&self) -> usize
	{
		self.data_index
	}

	fn fade_out(&self) -> u16
	{
		self.fade_out
	}

	fn envelope_enabled(&self, kind: EnvelopeKind) -> bool
	{
		self.envelopes[kind as usize].is_enabled()
	}

	fn envelope_looped(&self, kind: EnvelopeKind) -> bool
	{
		self.envelopes[kind as usize].is_looped()
	}

	fn envelope_carried(&self, kind: EnvelopeKind) -> bool
	{
		self.envelopes[kind as usize].is_carried()
	}

	fn envelope_for(&self, kind: EnvelopeKind) -> &Envelope
	{
		&self.envelopes[kind as usize]
	}

	fn is_panned(&self) -> bool
	{
		(self.panning & 128) == 0
	}

	fn has_volume(&self) -> bool
	{
		true
	}

	fn panning(&self) -> u16
	{
		(self.panning as u16).clamp(0, 64) << 2
	}

	fn volume(&self) -> u8
	{
		self.volume
	}

	fn new_note_action(&self) -> NewNoteAction
	{
		self.new_note_action
	}

	fn pitch_panning_seperation(&self) -> u8
	{
		self.pitch_panning_seperation
	}

	fn pitch_panning_center_note(&self) -> u8
	{
		self.pitch_panning_center_note
	}

	fn sample_mapping(&self) -> &[u8; 240]
	{
		&self.sample_mapping
	}
}

impl Envelope
{
	#[must_use]
	fn is_enabled(&self) -> bool
	{
		self.flags.contains(EnvelopeFlags::Enabled)
	}

	#[must_use]
	fn is_looped(&self) -> bool
	{
		self.flags.contains(EnvelopeFlags::Loop)
	}

	#[must_use]
	fn is_sustain_looped(&self) -> bool
	{
		self.flags.contains(EnvelopeFlags::SustainLoop)
	}

	#[must_use]
	fn is_carried(&self) -> bool
	{
		self.flags.contains(EnvelopeFlags::Carried)
	}

	#[must_use]
	fn use_as_filter(&self) -> bool
	{
		self.flags.contains(EnvelopeFlags::AsFilterEnvelope)
	}

	#[must_use]
	fn has_nodes(&self) -> bool
	{
		self.node_count != 0
	}

	#[must_use]
	fn is_at_end(&self, current_tick: u16) -> bool
	{
		current_tick > self.last_tick()
	}

	#[must_use]
	fn is_zero_loop(&self) -> bool
	{
		self.loop_begin == self.loop_end
	}

	#[must_use]
	fn loop_begin(&self) -> u16
	{
		self.nodes[self.loop_begin as usize].tick
	}

	#[must_use]
	fn loop_end(&self) -> u16
	{
		self.nodes[self.loop_end as usize].tick
	}

	#[must_use]
	fn sustain_loop_begin(&self) -> u16
	{
		self.nodes[self.sustain_loop_begin as usize].tick
	}

	#[must_use]
	fn sustain_loop_end(&self) -> u16
	{
		self.nodes[self.sustain_loop_end as usize].tick
	}

	#[must_use]
	fn last_tick(&self) -> u16
	{
		self.nodes[self.node_count as usize - 1].tick
	}

	#[must_use]
	fn apply(&self, current_tick: u16) -> u8
	{
		// Find the first node who's tick value is less than or equal the current tick,
		// falling back to the final node in the envelope otherwise
		let mut index = self.node_count as usize - 1;
		for node in 0..self.node_count as usize - 1 {
			if current_tick < self.nodes[node].tick {
				index = node;
				break;
			}
		}
		// If the current tick winds up being past the last node inspected's tick value, return its value as-is
		if current_tick >= self.nodes[index].tick {
			return self.nodes[index].value;
		}
		// Otherwise if the index is non-zero, grab the previous node to set up a LERP
		let node1 = if index != 0 {
			self.nodes[index - 1]
		} else {
			// When the index is 0, fabricate a node to use that's all 0'd
			EnvelopeNode::default()
		};
		let node2 = self.nodes[index];
		// If the second node comes after the first time-wise and the currrent tick comes after the first node
		if node2.tick > node1.tick && current_tick > node1.tick {
			// Calculate the distance between the current tick and the nodes to apply as a LERP
			let mut value = current_tick as i32 - node1.tick as i32;
			value *= (node2.value as i16 - node1.value as i16) as i32;
			let tick_distance = node2.tick - node1.tick;
			node1.value.strict_add_signed((value / tick_distance as i32) as i8)
		// Otherwise just use the first node's value
		} else {
			node1.value
		}
	}
}

#[cfg(test)]
impl Default for EnvelopeFlags
{
	fn default() -> Self
	{
		EnvelopeFlags::none()
	}
}

impl<'a> PartialEq for dyn Sample + 'a
{
	fn eq(&self, other: &Self) -> bool
	{
		self.data_index() == other.data_index()
	}
}

impl Eq for dyn Sample {}

#[cfg(test)]
impl<'a> Debug for dyn Sample + 'a
{
	fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result
	{
		fmt.debug_struct("Sample")
			.field("data_index", &self.data_index())
			.field("length", &self.length())
			.field("loop_begin", &self.loop_begin())
			.field("loop_end", &self.loop_end())
			.field("sustain_loop_begin", &self.sustain_loop_begin())
			.field("sustain_loop_end", &self.sustain_loop_end())
			.field("fine_tune", &self.fine_tune())
			.field("c4_speed", &self.c4_speed())
			.field("volume", &self.volume())
			.field("sample_volume", &self.sample_volume())
			.field("vibrato_speed", &self.vibrato_speed())
			.field("vibrato_depth", &self.vibrato_depth())
			.field("vibrato_type", &self.vibrato_type())
			.field("vibrato_rate", &self.vibrato_rate())
			.field("panning", &self.panning())
			.finish()
	}
}

impl Sample for SampleNative
{
	fn sample_type(&self) -> SampleType
	{
		SampleType::Native(self.sample_type)
	}

	fn data_index(&self) -> usize
	{
		self.data_index
	}

	fn length(&self) -> usize
	{
		self.length as usize
	}

	fn loop_begin(&self) -> u32
	{
		self.loop_start
	}

	fn loop_end(&self) -> u32
	{
		self.loop_end
	}

	fn sustain_loop_begin(&self) -> u32
	{
		self.sustain_loop_begin
	}

	fn sustain_loop_end(&self) -> u32
	{
		self.sustain_loop_end
	}

	fn fine_tune(&self) -> u8
	{
		self.fine_tune
	}

	fn c4_speed(&self) -> u32
	{
		self.c4_speed
	}

	fn volume(&self) -> u8
	{
		self.volume
	}

	fn sample_volume(&self) -> u8
	{
		self.instrument_volume
	}

	fn vibrato_speed(&self) -> u8
	{
		self.vibrato_speed
	}

	fn vibrato_depth(&self) -> u8
	{
		self.vibrato_depth
	}

	fn vibrato_type(&self) -> u8
	{
		self.vibrato_type
	}

	fn vibrato_rate(&self) -> u8
	{
		self.vibrato_rate
	}

	fn panning(&self) -> u16
	{
		((self.default_panning & 0x7f) as u16) << 2
	}

	fn data_offset(&self) -> u32
	{
		self.sample_offset
	}

	fn packing(&self) -> u8
	{
		self.packing
	}

	fn is_compressed(&self) -> bool
	{
		self.flags.contains(SampleFlags::Compressed)
	}

	fn is_present(&self) -> bool
	{
		self.flags.contains(SampleFlags::Present)
	}

	fn is_16_bit(&self) -> bool
	{
		self.flags.contains(SampleFlags::Sample16Bit)
	}

	fn is_stereo(&self) -> bool
	{
		self.flags.contains(SampleFlags::Stereo)
	}

	fn is_looped(&self) -> bool
	{
		self.flags.contains(SampleFlags::Loop)
	}

	fn is_sustain_looped(&self) -> bool
	{
		self.flags.contains(SampleFlags::SustainLoop)
	}

	fn is_bidi_looped(&self) -> bool
	{
		self.flags.contains(SampleFlags::PingPongLoop)
	}

	fn is_panned(&self) -> bool
	{
		(self.default_panning & 0x80) != 0
	}
}

impl Default for SampleNative
{
	fn default() -> Self
	{
		SampleNative {
			sample_type: 0,
			data_index: usize::MAX,
			name: "".to_owned(),
			length: 0,
			fine_tune: 0,
			volume: 0,
			instrument_volume: 0,
			loop_start: 0,
			loop_end: 0,
			file_name: "".to_owned(),
			sample_offset: 0,
			packing: 0,
			flags: SampleFlags::none(),
			c4_speed: 8363,
			default_panning: 0,
			sustain_loop_begin: 0,
			sustain_loop_end: 0,
			vibrato_speed: 0,
			vibrato_depth: 0,
			vibrato_type: 0,
			vibrato_rate: 0,
		}
	}
}

impl Command
{
	pub fn from_mod_data(data: [u8; 4]) -> Self
	{
		let (effect, param) = Self::translate_mod_effect(data[2] & 0x0f, data[3]);
		Self {
			sample: (data[0] & 0xf0) | (data[2] >> 4),
			note: Self::mod_period_to_note_index(((data[0] as u16 & 0x0f) << 8) | data[1] as u16),
			volume_effect: VolumeEffect::None,
			volume_param: 0,
			effect,
			param,
			arpeggio_index: 0,
		}
	}

	pub fn from_stm_data(note: u8, params: [u8; 3]) -> Self
	{
		// Convert the note to our internal representation
		let note = Self::translate_stm_note(note);
		// Extract the volume portion of the first parameter byte, and the rest of it from the second
		let volume = (params[0] & 0x07) + ((params[1] >> 1) & !0x07);
		let (volume_effect, volume_param) = if volume <= 64 {
			(VolumeEffect::Volume, volume)
		} else {
			(VolumeEffect::None, 0)
		};
		// Extract the sample to use
		let sample = params[0] >> 3;
		// Then extract the effect nibble and convert that with its parameter
		let (effect, param) = Self::translate_stm_effect(params[1] & 0x0f, params[2]);
		// Finally,build the completed command
		Self {
			sample,
			note,
			volume_effect,
			volume_param,
			effect,
			param,
			arpeggio_index: 0,
		}
	}

	pub fn from_s3m_data(note: u8, sample: u8, volume: Option<u8>, effect: u8, param: u8) -> Self
	{
		// Decode the S3M style note into our internal representation
		let note = Self::translate_s3m_note(note);
		// If the volume was provided, then decode into a valid volume or panning command
		let (volume_effect, volume_param) = if let Some(volume) = volume {
			if (128..=192).contains(&volume) {
				(VolumeEffect::Panning, volume - 128)
			} else {
				(VolumeEffect::Volume, volume.clamp(0, 64))
			}
		} else {
			(VolumeEffect::None, 0)
		};
		// Finally, decode and convert the effect data and parameter
		let (effect, param) = Self::translate_s3m_effect(effect, param);

		Self {
			sample,
			note,
			volume_effect,
			volume_param,
			effect,
			param,
			arpeggio_index: 0,
		}
	}

	pub fn from_it_data(
		control_mask: u8,
		note: u8,
		sample: u8,
		volume_effect: u8,
		effect: u8,
		param: u8,
		last_command: &mut Self,
	) -> Self
	{
		let note = Self::translate_it_note(control_mask, note, last_command);
		let sample = Self::translate_it_sample(control_mask, sample, last_command);
		let (volume_effect, volume_param) = Self::translate_it_volume_effect(control_mask, volume_effect, last_command);
		let (effect, param) = Self::translate_it_effect(control_mask, effect, param, last_command);

		Self {
			sample,
			note,
			volume_effect,
			volume_param,
			effect,
			param,
			arpeggio_index: 0,
		}
	}

	fn mod_period_to_note_index(period: u16) -> u8
	{
		// Simple case - if there is no note duration, return the nothing "note"
		if period == 0 {
			return 0;
		}
		// Set up the bounds for the following binary search
		let mut min = 0;
		let mut max = 59;
		while min < max {
			// Compute the next index to look at
			let index = min + ((max - min) / 2);
			if MOD_PERIODS[index] < period {
				// We landed too low, so see if that's because of an inexact match
				if index > 0 {
					let distance1 = period.wrapping_sub(MOD_PERIODS[index]);
					let distance2 = (MOD_PERIODS[index - 1] as i32 - period as i32).unsigned_abs() as u16;
					// If the first distance is less than the second, it's an inexact match
					if distance1 < distance2 {
						return 37 + index as u8;
					}
				}
				// Otherwise adjust the upper bound of the search to look for longer periods
				max = index - 1;
			} else if MOD_PERIODS[index] > period {
				// We landed too high, so see if that's because of an inexact match
				if index < 59 {
					let distance1 = MOD_PERIODS[index].wrapping_sub(period);
					let distance2 = (period as i32 - MOD_PERIODS[index + 1] as i32).unsigned_abs() as u16;
					// If the first distance is less than the second, it's an inexact match
					if distance1 < distance2 {
						return 37 + index as u8;
					}
				}
				// Otherwise adjust the lower bound of the search to look for shorter periods
				min = index + 1;
			} else {
				// We got an exact match, early return with it
				return 37 + index as u8;
			}
		}
		// If we found an inexact index match, return that, otherwise return the nothing "note"
		if min == max {
			37 + min as u8
		} else {
			0
		}
	}

	fn translate_stm_note(note: u8) -> u8
	{
		// Convert special notes first
		if note > 250 {
			// If this is some kind of note off, keep it, otherwise convert to a dead note
			if note == 254 || note == 252 {
				254
			} else {
				0
			}
		} else {
			// For all other notes, extract the octave and pitch it's to play at
			let octave = (note & 0xf0) >> 4;
			let pitch = note & 0x0f;
			// And, having applied modulo 12 to the pitch, convert it to our internal note representation
			37 + (octave * 12) + (pitch % 12)
		}
	}

	fn translate_s3m_note(note: u8) -> u8
	{
		// If this is a normal note
		if note < 0xf0 {
			// Extract the octave and pitch it's to play at and reconstruct in our internal representation
			let octave = note >> 4;
			let pitch = note & 0x0f;
			pitch + (12 * octave) + 13
		// If it's an empty note, map to our no-op note
		} else if note == 0xff {
			0
		// Otherwise it'll be a special such as Key Off, keep as-is
		} else {
			note
		}
	}

	fn translate_it_note(control_mask: u8, note: u8, last_command: &mut Self) -> u8
	{
		// Select if we are being given a new note
		if (control_mask & (1 << 0)) != 0 {
			// Convert the note parameter to our internal representation
			let note = if note < 0x80 {
				note + 1
			} else {
				note
			};

			last_command.note = note;
			note
		// Have an existing one to re-use
		} else if (control_mask & (1 << 4)) != 0 {
			last_command.note
		// Or don't have any note at all to play
		} else {
			0
		}
	}

	fn translate_it_sample(control_mask: u8, sample: u8, last_command: &mut Self) -> u8
	{
		// Select if we are being given a new sample
		if (control_mask & (1 << 1)) != 0 {
			last_command.sample = sample;
			sample
		// Have an existing one to re-use
		} else if (control_mask & (1 << 5)) != 0 {
			last_command.sample
		// Or don't have sample note at all to play
		} else {
			0
		}
	}

	fn translate_it_volume_effect(control_mask: u8, volume_effect: u8, last_command: &mut Self) -> (VolumeEffect, u8)
	{
		// Select if we are being given a new volume/panning effect command
		if (control_mask & (1 << 2)) != 0 {
			// Convert the effect value to our internal representation
			let (volume_effect, volume_param) = match volume_effect {
				0..=64 => (VolumeEffect::Volume, volume_effect),
				65..=74 => (VolumeEffect::FineVolumeUp, volume_effect - 65),
				75..=84 => (VolumeEffect::FineVolumeDown, volume_effect - 75),
				85..=94 => (VolumeEffect::VolumeSlideUp, volume_effect - 85),
				95..=104 => (VolumeEffect::VolumeSlideDown, volume_effect - 95),
				105..=114 => (VolumeEffect::PortamentoDown, volume_effect - 105),
				115..=124 => (VolumeEffect::PortamentoUp, volume_effect - 115),
				128..=192 => (VolumeEffect::Panning, volume_effect - 128),
				193..=202 => (VolumeEffect::TonePortamento, volume_effect - 193),
				203..=212 => (VolumeEffect::Vibrato, volume_effect - 203),
				_ => (VolumeEffect::None, volume_effect),
			};

			last_command.volume_effect = volume_effect;
			last_command.volume_param = volume_param;
			(volume_effect, volume_param)
		// Have an existing one to re-use
		} else if (control_mask & (1 << 6)) != 0 {
			(last_command.volume_effect, last_command.volume_param)
		// Or have no effect to apply at all
		} else {
			(VolumeEffect::None, 0)
		}
	}

	fn translate_mod_effect(command: u8, param: u8) -> (Effect, u8)
	{
		match command {
			0 => (
				if param == 0 {
					Effect::None
				} else {
					Effect::Arpeggio
				},
				param,
			),
			1 => (Effect::PortamentoUp, param),
			2 => (Effect::PortamentoDown, param),
			3 => (Effect::TonePortamento, param),
			4 => (Effect::Vibrato, param),
			5 => (Effect::TonePortamentoVolume, param),
			6 => (Effect::VibratoVolume, param),
			7 => (Effect::Tremolo, param),
			8 => (Effect::Panning, param),
			9 => (Effect::Offset, param),
			10 => (Effect::VolumeSlide, param),
			11 => (Effect::PositionJump, param),
			12 => (Effect::Volume, param),
			// Unpack the pattern break target as it's stored in BCD
			13 => (Effect::PatternBreak, ((param >> 4) * 10) + (param & 0x0f)),
			14 => (Effect::ModExtended(param.into()), param & 0x0f),
			// Speed rules (as per http://www.aes.id.au/modformat.html)
			// param == 0 => param = 1
			// param <= 32 => Speed = NewSpeed (TPR)
			// param > 32 => Tempo = NewSpeed (BPM)
			15 => {
				let effect = if param <= 32 {
					Effect::Speed
				} else {
					Effect::Tempo
				};
				let param = if param == 0 {
					1
				} else {
					param
				};
				(effect, param)
			},
			_ => unreachable!(),
		}
	}

	fn translate_stm_effect(command: u8, param: u8) -> (Effect, u8)
	{
		match command {
			1 => (Effect::Speed, param >> 4),
			2 => (Effect::PositionJump, param),
			// Unpack the pattern break target as it's stored in BCD
			3 => (Effect::PatternBreak, ((param >> 4) * 10) + (param & 0x0f)),
			4 => (Effect::VolumeSlide, param),
			5 => (Effect::PortamentoDown, param),
			6 => (Effect::PortamentoUp, param),
			7 => (Effect::TonePortamento, param),
			8 => (Effect::Vibrato, param),
			9 => (Effect::Tremor, param),
			10 => (Effect::Arpeggio, param),
			11 => (Effect::VibratoVolume, param),
			12 => (Effect::TonePortamentoVolume, param),
			_ => (Effect::None, 0),
		}
	}

	fn translate_s3m_effect(command: u8, param: u8) -> (Effect, u8)
	{
		match command {
			// If it's part of the base original STM command set, dispatch to the STM effect translator
			2..=12 => Self::translate_stm_effect(command, param),
			1 => (Effect::Speed, param),
			13 => (Effect::ChannelVolume, param),
			14 => (Effect::ChannelVolumeSlide, param),
			15 => (Effect::Offset, param),
			16 => (Effect::PanningSlide, param),
			17 => (Effect::Retrigger, param),
			18 => (Effect::Tremolo, param),
			19 => (Effect::S3MExtended(param.into()), param & 0x0f),
			20 => (Effect::Tempo, param),
			21 => (Effect::FineVibrato, param),
			22 => (Effect::GlobalVolume, param),
			23 => (Effect::GlobalVolumeSlide, param),
			24 => (Effect::Panning, param),
			25 => (Effect::Panbrello, param),
			_ => (Effect::None, 0),
		}
	}

	fn translate_it_effect(control_mask: u8, command: u8, param: u8, last_command: &mut Self) -> (Effect, u8)
	{
		// Select if we are being given a new effect command
		if (control_mask & (1 << 3)) != 0 {
			// Translate the effect to our internal representation
			let (effect, param) = if command < 26 {
				let (effect, new_param) = Self::translate_s3m_effect(command, param);
				// Unlike in S3M, pattern breaks have their target encoded raw
				if effect == Effect::PatternBreak {
					(effect, param)
				} else {
					(effect, new_param)
				}
			} else {
				(Effect::None, 0)
			};

			last_command.effect = effect;
			last_command.param = param;
			(effect, param)
		// Have an existing one to re-use
		} else if (control_mask & (1 << 7)) != 0 {
			(last_command.effect, last_command.param)
		// Or don't have sample note at all to play
		} else {
			(Effect::None, 0)
		}
	}

	pub fn disable_effect(&mut self)
	{
		match self.effect {
			// If this is a pattern break or position jump, map it to the disabled versions of those
			Effect::PositionJump => self.effect = Effect::DisabledPositionJump,
			Effect::PatternBreak => self.effect = Effect::DisabledPatternBreak,
			// Do nothing for everything else
			_ => {},
		}
	}
}

impl Effect
{
	pub fn reencode_extended(&self) -> u8
	{
		match self {
			// If it's a MOD or S3M extended command, convert it back to a u8,
			Effect::ModExtended(command) => (*command as u8) << 4,
			Effect::S3MExtended(command) => (*command as u8) << 4,
			// for everything else, resolve it to a do-nothing
			_ => 0,
		}
	}
}

impl From<u8> for EffectMod
{
	fn from(param: u8) -> Self
	{
		match param & 0xf0 {
			0x00 => Self::Filter,
			0x10 => Self::FinePortamentoUp,
			0x20 => Self::FinePortamentoDown,
			0x30 => Self::Glissando,
			0x40 => Self::VibratoWaveform,
			0x50 => Self::Finetune,
			0x60 => Self::Loop,
			0x70 => Self::TremeloWaveform,
			0x80 => Self::Unused,
			0x90 => Self::Retrigger,
			0xa0 => Self::FineVolumeUp,
			0xb0 => Self::FineVolumeDown,
			0xc0 => Self::Cut,
			0xd0 => Self::DelaySample,
			0xe0 => Self::DelayPattern,
			0xf0 => Self::InvertLoop,
			_ => unreachable!(),
		}
	}
}

impl From<u8> for EffectS3m
{
	fn from(param: u8) -> Self
	{
		match param & 0xf0 {
			0x00 => Self::Filter,
			0x10 => Self::Glissando,
			0x20 => Self::Finetune,
			0x30 => Self::VibratoWaveform,
			0x40 => Self::TremeloWaveform,
			0x50 => Self::PanningWaveform,
			0x60 => Self::FrameDelay,
			0x70 => Self::Envelope,
			0x80 => Self::Panning,
			0x90 => Self::ChannelEffect,
			0xa0 => Self::Offset,
			0xb0 => Self::Loop,
			0xc0 => Self::NoteCut,
			0xd0 => Self::DelaySample,
			0xe0 => Self::DelayPattern,
			// 0xf0 => Self::FunkRepeat,
			0xf0 => unimplemented!(),
			_ => unreachable!(),
		}
	}
}

impl From<io::Error> for LoaderError
{
	fn from(error: io::Error) -> Self
	{
		Self::Io(error)
	}
}

impl From<Utf8Error> for LoaderError
{
	fn from(error: Utf8Error) -> Self
	{
		Self::Str(error)
	}
}

impl Display for LoaderError
{
	fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result
	{
		match self {
			Self::Io(error) => write!(fmt, "I/O error: {error}"),
			Self::Str(error) => write!(fmt, "String conversion error: {error}"),
			LoaderError::InvalidFile => write!(fmt, "Invalid module file"),
		}
	}
}

impl Display for MixerError
{
	fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result
	{
		match self {
			MixerError::EndOfFile => write!(fmt, "End of module file reached"),
			MixerError::InsufficientBufferSpace => write!(fmt, "Insufficient space in provided buffer"),
		}
	}
}

#[cfg(test)]
mod tests
{
	include!("tests/tracker.rs");
}
