// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::ffi::FromBytesUntilNulError;
use std::fmt::Display;
use std::fs::File;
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

pub struct ModuleFile
{
	header: ModuleHeader,
}

pub struct ModuleHeader
{
	name: String,
	remark: String,
	orders: Box<[u8]>,
	panning: Box<[u16]>,
}

pub enum Error
{
	Io(io::Error),
	CString(FromBytesUntilNulError),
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

impl ModuleHeader
{
	pub fn new(name: String, remark: String, orders: Box<[u8]>, panning: Box<[u16]>) -> Self
	{
		Self {
			name,
			remark,
			orders,
			panning,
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

impl From<FromBytesUntilNulError> for Error
{
	fn from(error: FromBytesUntilNulError) -> Self
	{
		Self::CString(error)
	}
}

impl Display for Error
{
	fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result
	{
		match self {
			Self::Io(error) => write!(fmt, "I/O error: {error}"),
			Self::CString(error) => write!(fmt, "String conversion error: {error}"),
		}
	}
}
