// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fmt::Display;
use std::fs::File;
use std::str::Utf8Error;
use std::{fmt, io};

pub struct DecoderContext
{
	pub playback_buffer: Box<[u8]>,
	pub module: ModuleFile,
}

pub trait ModuleLoader
{
	fn load_file(file: &mut File) -> Result<ModuleFile, Error>;
	fn load_header(file: &mut File) -> Result<ModuleHeader, Error>;
}

#[allow(unused)]
pub struct ModuleFile
{
	header: ModuleHeader,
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

pub enum Error
{
	Io(io::Error),
	Str(Utf8Error),
}

impl DecoderContext
{
	pub fn new_for<Module: ModuleLoader>(mut file: File) -> Result<Self, Error>
	{
		Ok(Self {
			playback_buffer: unsafe { Box::new_zeroed_slice(8192).assume_init() },
			module: Module::load_file(&mut file)?,
		})
	}
}

impl ModuleFile
{
	pub fn new(header: ModuleHeader) -> Self
	{
		Self {
			header,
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
