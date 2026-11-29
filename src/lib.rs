// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

#![allow(non_snake_case)]

pub mod api;
#[allow(unused)]
pub(crate) mod console;
pub(crate) mod emulator;
pub mod formats;
pub(crate) mod sndh;
#[cfg(test)]
mod fuzzing;

#[derive(Default)]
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
