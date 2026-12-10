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
	fn load_header(file: &mut File) -> Result<ModuleHeader, Error>;
	fn load_sample<'a>(file: &mut File) -> Result<Box<dyn ModuleSample + 'a>, Error>;
}

#[allow(unused)]
pub struct ModuleFile<'a>
{
	pub header: ModuleHeader,
	pub samples: Box<[Box<dyn ModuleSample + 'a>]>,
}

#[allow(unused)]
pub struct ModuleHeader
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

pub trait ModuleSample {}

#[allow(unused)]
pub struct ModuleSampleNative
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

pub enum Error
{
	Io(io::Error),
	Str(Utf8Error),
}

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

impl ModuleSample for ModuleSampleNative {}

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
