// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fs;
use std::fs::File;
use std::io::{Seek, Write};

use rand::Rng;
use rand::rand_core::UnwrapErr;
use rand::rngs::SysRng;

use super::SndhDecruncher;

#[test]
fn metadata_extractors()
{
	// Create and open a test file to feed into the decruncher
	let rand_suffix = UnwrapErr(SysRng).next_u64();
	let file_name = format!("metadata_extractors_{rand_suffix:016x}.sndh");
	let mut file = File::create_new(&file_name).unwrap();
	assert!(file.write_all(b"SNDH").is_ok());

	assert!(file.rewind().is_ok());
	// Now consume the contents and dispatch the now consumed file
	let decruncher = SndhDecruncher::new(&mut file);
	drop(file);
	assert!(fs::remove_file(&file_name).is_ok());
	let mut decruncher = decruncher.unwrap();

	// Ensure the start of the file is infact "SNDH"
	assert_eq!(decruncher.peek(), b'S');
	assert_eq!(decruncher.read_be_u32().unwrap(), 0x534e4448);
}
