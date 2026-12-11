// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fs;
use std::fs::File;
use std::io::Write;

use rand::Rng;
use rand::rand_core::UnwrapErr;
use rand::rngs::SysRng;

use super::Protracker;

#[test]
fn read_mod()
{
	// Create and open a test file to feed into the decoder
	let rand_suffix = UnwrapErr(SysRng).next_u64();
	let file_name = format!("read_protracker_{rand_suffix:016x}.mod");
	let mut file = File::create_new(&file_name).unwrap();
	assert!(file.write_all(include_bytes!("protracker/Folk'n'Storm.mod")).is_ok());
	// Now we're done, close the file
	drop(file);
	// Set up to read the file with the decoder
	let file = Protracker::open_read(&file_name);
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
	assert_eq!(info.title, "    folk'n'storm");
}
