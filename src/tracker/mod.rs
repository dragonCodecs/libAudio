// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fmt::Display;
use std::fs::File;
use std::str::Utf8Error;
use std::{fmt, io};

use bitmask_enum::bitmask;

pub struct DecoderContext<'a>
{
	pub playback_buffer: Box<[u8]>,
	pub module: ModuleFile<'a>,
}

pub trait ModuleLoader
{
	fn load_file<'a>(file: &mut File) -> Result<ModuleFile<'a>, Error>;
	fn load_header(file: &mut File) -> Result<Header, Error>;
	fn load_sample<'a>(file: &mut File) -> Result<Box<dyn Sample + 'a>, Error>;
	fn load_pattern(file: &mut File, channels: u8) -> Result<Pattern, Error>;
	fn load_sample_data(file: &mut File, samples: &[Box<dyn Sample>]) -> Result<Box<[Box<[u8]>]>, Error>;
}

#[allow(unused)]
pub struct ModuleFile<'a>
{
	pub header: Header,
	pub samples: Box<[Box<dyn Sample + 'a>]>,
	pub patterns: Box<[Pattern]>,
	// pub instruments: Box<[Instrument]>,
	pub sample_data: Box<[Box<[u8]>]>,
}

#[allow(unused)]
pub struct Header
{
	pub name: String,
	pub remark: String,
	pub sample_count: u16,
	pub instrument_count: u16,
	pub pattern_count: u16,
	pub channels: u8,
	pub orders: Box<[u8]>,
	pub panning: Box<[u16]>,

	// MOD/AON
	pub restart_pos: u8,
}

pub trait Sample
{
	fn length(&self) -> usize;
}

#[allow(unused)]
pub struct SampleNative
{
	pub name: String,
	pub length: u32,
	pub fine_tune: u8,
	pub volume: u8,
	pub instrument_volume: u8,
	pub loop_start: u32,
	pub loop_end: u32,
	pub file_name: String,
	pub sample_pos: u32,
	pub packing: u8,
	pub flags: SampleFlags,
	pub c4_speed: u32,
}

#[bitmask(u8)]
pub enum SampleFlags
{
	Loop = 0x01,
	Stereo = 0x02,
	Sample16Bit = 0x04,
	LPingPong = 0x08,
	LReverse = 0x10,
	SustainLoop = 0x20,
}

#[allow(unused)]
pub struct Pattern
{
	pub commands: Box<[Box<[Command]>]>,
}

#[allow(unused)]
pub struct Command
{
	sample: u8,
	note: u8,
	volume_effect: u8,
	volume_param: u8,
	effect: Effect,
	param: u8,
	arpeggio_index: u8,
}

#[allow(unused)]
pub enum Effect
{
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
	ModExtended,
	S3MExtended,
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
	TonePortamentoVolumeUp,
	TonePortamentoVolumeDown,
}

pub enum Error
{
	Io(io::Error),
	Str(Utf8Error),
}

const MOD_PERIODS: [u16; 60] = [
	1712, 1616, 1525, 1440, 1357, 1281, 1209, 1141, 1077, 1017, 961, 907, 856, 808, 762, 720, 678, 640, 604, 570, 538,
	508, 480, 453, 428, 404, 381, 360, 339, 320, 302, 285, 269, 254, 240, 226, 214, 202, 190, 180, 170, 160, 151, 143,
	135, 127, 120, 113, 107, 101, 95, 90, 85, 80, 76, 71, 67, 64, 60, 57,
];

impl DecoderContext<'_>
{
	pub fn new_for<Module: ModuleLoader>(mut file: File) -> Result<Self, Error>
	{
		Ok(Self {
			playback_buffer: unsafe { Box::new_zeroed_slice(8192).assume_init() },
			module: Module::load_file(&mut file)?,
		})
	}
}

impl Sample for SampleNative
{
	fn length(&self) -> usize
	{
		self.length as usize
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
			volume_effect: 0,
			volume_param: 0,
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
					let distance2 = MOD_PERIODS[index - 1].wrapping_sub(period);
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
					let distance2 = period.wrapping_sub(MOD_PERIODS[index + 1]);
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
			14 => (Effect::ModExtended, param),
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
}

impl From<io::Error> for Error
{
	fn from(error: io::Error) -> Self
	{
		Self::Io(error)
	}
}

impl From<Utf8Error> for Error
{
	fn from(error: Utf8Error) -> Self
	{
		Self::Str(error)
	}
}

impl Display for Error
{
	fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result
	{
		match self {
			Self::Io(error) => write!(fmt, "I/O error: {error}"),
			Self::Str(error) => write!(fmt, "String conversion error: {error}"),
		}
	}
}
