// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fs;
use std::fs::File;
use std::io::{Seek, Write};

use rand::Rng;
use rand::rand_core::UnwrapErr;
use rand::rngs::SysRng;

use super::{SndhLoader, SndhTimer};

#[test]
fn load_sndh()
{
	let rand_suffix = UnwrapErr(SysRng).next_u64();
	let file_name = format!("loader_{rand_suffix:016x}.sndh");
	let mut file = File::create_new(&file_name).unwrap();
	assert!(
		file.write_all(include_bytes!("../../emulator/tests/atariSTe.sndh"))
			.is_ok()
	);
	assert!(file.rewind().is_ok());
	let loader = SndhLoader::new(&mut file);
	drop(file);
	assert!(fs::remove_file(&file_name).is_ok());
	let loader = loader.unwrap();
	let metadata = loader.metadata();
	assert_eq!(metadata.title, "Atari STe test");
	assert_eq!(metadata.artist, "dragonmux");
	assert_eq!(metadata.ripper, "Original work");
	assert_eq!(metadata.converter, "dragonmux/libAudio 2025");
	assert_eq!(metadata.year, 2025);
	assert_eq!(metadata.tune_count, 1);
	assert_eq!(metadata.default_tune(), 1);
}

#[test]
fn timer_conversions()
{
	assert_eq!(SndhTimer::try_from(b'A').unwrap(), SndhTimer::A);
	assert_eq!(SndhTimer::try_from(b'B').unwrap(), SndhTimer::B);
	assert_eq!(SndhTimer::try_from(b'C').unwrap(), SndhTimer::C);
	assert_eq!(SndhTimer::try_from(b'D').unwrap(), SndhTimer::D);
	assert_eq!(SndhTimer::try_from(b'V').unwrap(), SndhTimer::Vbl);
	assert_eq!(SndhTimer::A.as_index(), Some(0));
	assert_eq!(SndhTimer::B.as_index(), Some(1));
	assert_eq!(SndhTimer::C.as_index(), Some(2));
	assert_eq!(SndhTimer::D.as_index(), Some(3));
	assert_eq!(SndhTimer::Vbl.as_index(), None);
}
