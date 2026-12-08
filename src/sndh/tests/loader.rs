// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fs::File;
use std::io::{Seek, Write};
use std::str::FromStr;
use std::{assert_matches, fs};

use rand::Rng;
use rand::rand_core::UnwrapErr;
use rand::rngs::SysRng;

use super::{Error, SndhLoader, SndhTimer};
use crate::FileInfo;
use crate::sndh::ice_decrunch;

#[test]
fn load_sndh()
{
	// Write out the test data somewhere we can use it
	let rand_suffix = UnwrapErr(SysRng).next_u64();
	let file_name = format!("loader_{rand_suffix:016x}.sndh");
	let mut file = File::create_new(&file_name).unwrap();
	assert!(
		file.write_all(include_bytes!("../../emulator/tests/atariSTe.sndh"))
			.is_ok()
	);
	assert!(file.rewind().is_ok());
	// Have the loader consume it and clean up
	let loader = SndhLoader::new(&mut file);
	drop(file);
	assert!(fs::remove_file(&file_name).is_ok());
	// Extract the actually loaded data and specifically the metadata, validating it
	let loader = loader.unwrap();
	let metadata = loader.metadata();
	assert_eq!(metadata.title, "Atari STe test");
	assert_eq!(metadata.artist, "dragonmux");
	assert_eq!(metadata.ripper, "Original work");
	assert_eq!(metadata.converter, "dragonmux/libAudio 2025");
	assert_eq!(metadata.tune_count, 1);
	assert_eq!(metadata.default_tune(), 1);
	assert_eq!(metadata.timer_frequency(), 50);
	assert_eq!(metadata.year, 2025);
	assert_eq!(metadata.timer(), SndhTimer::C);
	assert_eq!(metadata.tune_times.as_ref(), &[2]);
	// Also bring the metadata into a FileInfo and validate the cross-loading process
	let mut info = FileInfo::default();
	metadata.load_file_info(&mut info);
	assert_eq!(info.title, "Atari STe test");
	assert_eq!(info.artist, "dragonmux");
	assert_eq!(info.total_time, 2);
	assert_eq!(info.bits_per_sample, 16);
	assert_eq!(info.channels, 1);

	// Now prep the same file name with new contents for the second half of this test
	let mut file = File::create_new(&file_name).unwrap();
	let contents = include_bytes!("loadSNDH.sndh");
	assert!(file.write_all(contents).is_ok());
	assert!(file.rewind().is_ok());
	// Have the loader consume it and clean up
	let loader = SndhLoader::new(&mut file);
	drop(file);
	assert!(fs::remove_file(&file_name).is_ok());
	// Extract the actually loaded data, validating it
	let mut loader = loader.unwrap();
	let metadata = loader.metadata();
	assert_eq!(metadata.tune_count, 1);
	assert_eq!(metadata.default_tune(), 2);
	assert_eq!(metadata.tune_names.as_ref(), ["bleep bloop"]);
	assert_eq!(metadata.tune_frame_counts(), [250]);
	let decruncher = loader.decruncher_mut();
	assert_eq!(decruncher.length(), 72);
	assert_eq!(decruncher.read_be_u16().unwrap(), 0x4e75);
	decruncher.seek_start();
	let mut data = [0; 72];
	assert!(decruncher.read_slice(&mut data).is_ok());
	assert_eq!(&data, contents);
}

#[test]
fn timer_conversions()
{
	assert_eq!(SndhTimer::try_from(b'A').unwrap(), SndhTimer::A);
	assert_eq!(SndhTimer::try_from(b'B').unwrap(), SndhTimer::B);
	assert_eq!(SndhTimer::try_from(b'C').unwrap(), SndhTimer::C);
	assert_eq!(SndhTimer::try_from(b'D').unwrap(), SndhTimer::D);
	assert_eq!(SndhTimer::try_from(b'V').unwrap(), SndhTimer::Vbl);
	assert_matches!(SndhTimer::try_from(b'E'), Err(Error::InvalidTimer('E')));
	assert_eq!(SndhTimer::A.as_index(), Some(0));
	assert_eq!(SndhTimer::B.as_index(), Some(1));
	assert_eq!(SndhTimer::C.as_index(), Some(2));
	assert_eq!(SndhTimer::D.as_index(), Some(3));
	assert_eq!(SndhTimer::Vbl.as_index(), None);
}

#[test]
fn errors()
{
	assert_matches!(
		Error::from(ice_decrunch::Error::NoMoreData),
		Error::Decrunch(ice_decrunch::Error::NoMoreData)
	);
	assert_eq!(
		Error::Decrunch(ice_decrunch::Error::NoMoreData).to_string(),
		"Error loading SNDH file\nError while decrunching file - decrunched data exhausted"
	);
	#[allow(invalid_from_utf8)]
	let error = str::from_utf8(&[0xe0]).unwrap_err();
	assert_matches!(Error::from(error), Error::String(_));
	assert_eq!(
		Error::String(error).to_string(),
		"Error loading SNDH file\nincomplete utf-8 byte sequence from index 0"
	);
	let error = usize::from_str("").unwrap_err();
	assert_matches!(Error::from(error.clone()), Error::IntConversion(_));
	assert_eq!(
		Error::IntConversion(error).to_string(),
		"Error loading SNDH file\ncannot parse integer from empty string"
	);
	assert_eq!(Error::InvalidSNDH.to_string(), "Error loading SNDH file\nInvalid SNDH header");
	assert_eq!(
		Error::InvalidTimer('E').to_string(),
		"Error loading SNDH file\nInvalid timer specified: 'E'"
	);
}
