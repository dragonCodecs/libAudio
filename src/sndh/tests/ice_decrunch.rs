// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fs::File;
use std::io::{Seek, Write};
use std::{assert_matches, fs};

use rand::Rng;
use rand::rand_core::UnwrapErr;
use rand::rngs::SysRng;

use super::{Error, SndhDecruncher};

#[test]
fn metadata_extractors()
{
	// Create and open a test file to feed into the decruncher
	let rand_suffix = UnwrapErr(SysRng).next_u64();
	let file_name = format!("metadata_extractors_{rand_suffix:016x}.sndh");
	let mut file = File::create_new(&file_name).unwrap();
	assert!(file.write_all(b"SNDH").is_ok());
	assert!(file.write_all(&0xf00du16.to_be_bytes()).is_ok());
	assert!(file.write_all(b"Needs more Atari!\0\0").is_ok());
	assert!(file.write_all(b"YEAR").is_ok());
	assert!(file.write_all(&2026u16.to_be_bytes()).is_ok());
	assert!(file.write_all(b"Atari sucks?").is_ok());
	assert!(file.rewind().is_ok());
	// Now consume the contents and dispatch the now consumed file
	let decruncher = SndhDecruncher::new(&mut file);
	drop(file);
	assert!(fs::remove_file(&file_name).is_ok());
	let mut decruncher = decruncher.unwrap();

	// Ensure the start of the file is infact "SNDH"
	assert_eq!(decruncher.peek(), b'S');
	assert_eq!(decruncher.read_be_u32().unwrap(), 0x534e4448);
	// And that that follows with 0xf00d
	assert_eq!(decruncher.read_be_u16().unwrap(), 0xf00d);
	// Followed by the string "Needs more Atari!"
	assert_eq!(decruncher.read_string().unwrap(), "Needs more Atari!");
	// Check the NUL characters were properly consumed and "YEAR" now follows
	assert_eq!(decruncher.peek(), b'Y');
	let mut tag = [0; 4];
	assert!(decruncher.read_slice(&mut tag).is_ok());
	assert_eq!(tag, *b"YEAR");
	// Along with the value 2026
	assert_eq!(decruncher.read_be_u16().unwrap(), 2026);
	// Having done all that, let's now check the failure modes.. there should be an improper closure to
	// the next string (it fails to end with a NUL)
	assert_matches!(decruncher.read_string(), Err(Error::NoMoreData));
	let mut data = [0; 12];
	assert!(decruncher.read_slice(&mut data).is_ok());
	assert_eq!(data, *b"Atari sucks?");
	// All further extractors should return the no-more-data error
	assert_matches!(decruncher.read_be_u16(), Err(Error::NoMoreData));
	assert_matches!(decruncher.read_be_u32(), Err(Error::NoMoreData));
	assert_matches!(decruncher.read_slice(&mut tag), Err(Error::NoMoreData));
	assert_matches!(decruncher.read_string(), Err(Error::NoMoreData));
}

#[test]
fn decruncher()
{
	// Take the example packed file stored next to these tests and put it in a new temporary file
	let rand_suffix = UnwrapErr(SysRng).next_u64();
	let file_name = format!("decruncher_{rand_suffix:016x}.sndh");
	let mut file = File::create_new(&file_name).unwrap();
	assert!(file.write_all(include_bytes!("pack_ice.sndh")).is_ok());
	assert!(file.rewind().is_ok());
	// Now consume the contents and dispatch the now consumed file
	let decruncher = SndhDecruncher::new(&mut file);
	drop(file);
	assert!(fs::remove_file(&file_name).is_ok());
	let mut decruncher = decruncher.unwrap();
	assert_eq!(decruncher.length(), 9);
	let mut data = [0; 9];
	assert!(decruncher.read_slice(&mut data).is_ok());
	assert_eq!(data, [0x4f, 0x51, 0x00, 0x04, 0x4d, 0x00, 0x00, 0x00, 0x00]);
}
