// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fs::File;
use std::io::Write;
use std::{assert_matches, fs, io};

use rand::Rng;
use rand::rand_core::UnwrapErr;
use rand::rngs::SysRng;

use super::{Error, Sndh};
use crate::sndh::{ice_decrunch, loader};

#[test]
fn read_sndh()
{
	// Create and open a test file to feed into the decoder
	let rand_suffix = UnwrapErr(SysRng).next_u64();
	let file_name = format!("read_sndh_{rand_suffix:016x}.sndh");
	let mut file = File::create_new(&file_name).unwrap();
	assert!(
		file.write_all(include_bytes!("../../emulator/tests/atariSTe.sndh"))
			.is_ok()
	);
	// Now we're done, close the file
	drop(file);
	// Set up to read the file with the decoder
	let file = Sndh::open_read(&file_name);
	// Clean up and unpack the result
	assert!(fs::remove_file(&file_name).is_ok());
	let mut file = file.unwrap();
	// Test the playback buffer is valid
	assert_eq!(file.playback_buffer().len(), 8192);
	// Extract the FileInfo that was created and validate it
	let info = file.file_info();
	assert_eq!(info.total_time, 2);
	assert_eq!(info.sample_rate, 48000);
	assert_eq!(info.bits_per_sample, 16);
	assert_eq!(info.channels, 1);
	// Then read out the samples and check they're okay
	let mut buffer = [0; 192000];
	assert_matches!(file.fill_buffer(&mut buffer), Ok(192000));
	// Check that trying to fill the buffer again results in an EOF error
	assert_matches!(file.fill_buffer(&mut buffer), Err(Error::EndOfFile));
}

#[test]
fn error_display()
{
	let error = Error::from(io::Error::new(io::ErrorKind::UnexpectedEof, "EOF"));
	assert_eq!(error.to_string(), "I/O error: EOF");
	assert_eq!(
		Error::from(loader::Error::InvalidSNDH).to_string(),
		"Loader error: Error loading SNDH file\nInvalid SNDH header"
	);
	assert_eq!(
		Error::from(ice_decrunch::Error::InvalidPackIceHeader).to_string(),
		"Decruncher error: Error while decrunching file - appears to be Pack Ice'd, but invalid header"
	);
	assert_eq!(Error::InvalidSNDH.to_string(), "Invalid SNDH file");
	assert_eq!(Error::InitFailure.to_string(), "Initialisation failed");
	assert_eq!(Error::EmulationFailure.to_string(), "Emulation failure while playing SNDH file");
	assert_eq!(Error::EndOfFile.to_string(), "End of SNDH file reached");
}
