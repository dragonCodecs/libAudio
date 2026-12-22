// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fs::File;
use std::io::Write;
use std::{fs, io};

use rand::Rng;
use rand::rand_core::UnwrapErr;
use rand::rngs::SysRng;

use super::{Error, ImpulseTracker};
use crate::tracker::LoaderError;

#[test]
fn read_it()
{
	// Create and open a test file to feed into the decoder
	let rand_suffix = UnwrapErr(SysRng).next_u64();
	let file_name = format!("read_impulse_tracker_{rand_suffix:016x}.it");
	let mut file = File::create_new(&file_name).unwrap();
	assert!(
		file.write_all(include_bytes!("impulse_tracker/dawn-keijjjo4.it"))
			.is_ok()
	);
	// Now we're done, close the file
	drop(file);
	// Set up to read the file with the decoder
	let file = ImpulseTracker::open_read(&file_name);
	// Clean up and unpack the result
	assert!(fs::remove_file(&file_name).is_ok());
	let file = file.unwrap();
	// Test the playback buffer is valid
	assert_eq!(file.playback_buffer().len(), 8192);
	// Extract the FileInfo that was created and validate it
	let info = file.file_info();
	assert_eq!(info.sample_rate, 44100);
	assert_eq!(info.bits_per_sample, 16);
	assert_eq!(info.channels, 2);
	assert_eq!(info.title, "keijjjo4");

	let mut file = File::create_new(&file_name).unwrap();
	assert!(
		file.write_all(include_bytes!("impulse_tracker/wire-sanxion.it"))
			.is_ok()
	);
	// Now we're done, close the file
	drop(file);
	// Set up to read the file with the decoder
	let file = ImpulseTracker::open_read(&file_name);
	// Clean up and unpack the result
	assert!(fs::remove_file(&file_name).is_ok());
	let file = file.unwrap();
	// Test the playback buffer is valid
	assert_eq!(file.playback_buffer().len(), 8192);
	// Extract the FileInfo that was created and validate it
	let info = file.file_info();
	assert_eq!(info.sample_rate, 44100);
	assert_eq!(info.bits_per_sample, 16);
	assert_eq!(info.channels, 2);
	assert_eq!(info.title, "Sanxion");

	let mut file = File::create_new(&file_name).unwrap();
	assert!(
		file.write_all(include_bytes!("impulse_tracker/adde-moonlight_shadow.it"))
			.is_ok()
	);
	// Now we're done, close the file
	drop(file);
	// Set up to read the file with the decoder
	let file = ImpulseTracker::open_read(&file_name);
	// Clean up and unpack the result
	assert!(fs::remove_file(&file_name).is_ok());
	let file = file.unwrap();
	// Test the playback buffer is valid
	assert_eq!(file.playback_buffer().len(), 8192);
	// Extract the FileInfo that was created and validate it
	let info = file.file_info();
	assert_eq!(info.sample_rate, 44100);
	assert_eq!(info.bits_per_sample, 16);
	assert_eq!(info.channels, 2);
	assert_eq!(info.title, "Moonlight Shadow");

	let mut file = File::create_new(&file_name).unwrap();
	assert!(
		file.write_all(include_bytes!("impulse_tracker/daverd-turn_back_time.it"))
			.is_ok()
	);
	// Now we're done, close the file
	drop(file);
	// Set up to read the file with the decoder
	let file = ImpulseTracker::open_read(&file_name);
	// Clean up and unpack the result
	assert!(fs::remove_file(&file_name).is_ok());
	let file = file.unwrap();
	// Test the playback buffer is valid
	assert_eq!(file.playback_buffer().len(), 8192);
	// Extract the FileInfo that was created and validate it
	let info = file.file_info();
	assert_eq!(info.sample_rate, 44100);
	assert_eq!(info.bits_per_sample, 16);
	assert_eq!(info.channels, 2);
	assert_eq!(info.title, "Turn Back Time");
}

#[test]
fn error_display()
{
	let error = Error::from(io::Error::new(io::ErrorKind::UnexpectedEof, "EOF"));
	assert_eq!(error.to_string(), "I/O error: EOF");
	let error = Error::from(LoaderError::from(io::Error::new(io::ErrorKind::UnexpectedEof, "EOF")));
	assert_eq!(error.to_string(), "Module loading error - I/O error: EOF");
	assert_eq!(Error::InvalidIT.to_string(), "Invalid IT file");
}
