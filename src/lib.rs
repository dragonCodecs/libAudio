// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

#![allow(non_snake_case)]

pub mod api;
#[allow(unused)]
pub(crate) mod console;
pub(crate) mod emulator;
pub mod formats;
pub(crate) mod sndh;

pub struct FileInfo
{
	pub total_time: u64,
	pub sample_rate: u32,
	pub bits_per_sample: u8,
	pub channels: u8,

	pub title: String,
	pub artist: String,
	pub album: String,
	pub remarks: Vec<String>,
}

impl Default for FileInfo
{
	fn default() -> Self
	{
		Self {
			total_time: 0,
			sample_rate: 0,
			bits_per_sample: 0,
			channels: 0,
			title: String::new(),
			artist: String::new(),
			album: String::new(),
			remarks: Vec::new(),
		}
	}
}
