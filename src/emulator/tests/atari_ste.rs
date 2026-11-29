// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fs;
use std::fs::File;
use std::io::{Seek, Write};

use rand::Rng;
use rand::rand_core::UnwrapErr;
use rand::rngs::SysRng;

use super::AtariSTe;
use crate::sndh::ice_decrunch::SndhDecruncher;
use crate::sndh::loader::SndhTimer;

fn sndh_file(prefix: &str) -> (String, File)
{
	let rand_suffix = UnwrapErr(SysRng).next_u64();
	let file_name = format!("{prefix}_{rand_suffix:016x}.sndh");
	let mut file = File::create_new(&file_name).expect("Creating temporary file succeeds");
	assert!(file.write_all(include_bytes!("atariSTe.sndh")).is_ok());
	assert!(file.rewind().is_ok());
	(file_name, file)
}

#[test]
fn memory_map()
{
	let emulator = AtariSTe::new();
	let mut mmio = emulator.memory_map();

	// Check that the RAM is present and the GEMDOS trap handler has been configured properly
	assert_eq!(mmio.read_address::<u32>(0x000084), 0x00e00000);
	// Check the MFP is present and the vector register has been configured properly
	assert_eq!(mmio.read_address::<u8>(0xfffa17), 0x40);
	// Check the DMA DAC is present and defaulted to play 50066Hz mono
	assert_eq!(mmio.read_address::<u8>(0xff8921), 0x83);
	// Check the YM2149 is present and the mixer configured for silence
	mmio.write_address(0xff8800, 0x07u8);
	assert_eq!(mmio.read_address::<u8>(0xff8800), 0x3f);
}

#[test]
fn configure_timer()
{
	let mut emulator = AtariSTe::new();
	let mut mmio = emulator.memory_map();

	// Ask the STe to configure Timer C for 200Hz operation
	emulator.configure_timer(SndhTimer::C, 200);
	// Read back the interrupt vector address to make sure it points at the timer routine
	assert_eq!(mmio.read_address::<u32>(0x000114), 0x001008);
	// Now read back the MFP settings for Timer C to check they're correct
	assert_eq!(mmio.read_address::<u8>(0xfffa23), 192);
	assert_eq!(mmio.read_address::<u8>(0xfffa1d), 0x50);
	// Read back the settings area and make sure those values are correct
	assert_eq!(mmio.read_address::<u8>(0x001000), 64);
	assert_eq!(mmio.read_address::<u8>(0x001001), 192);
	assert_eq!(mmio.read_address::<u8>(0x001002), 0);
	assert_eq!(mmio.read_address::<u8>(0x001003), 0);

	// Turn the timer back off
	mmio.write_address(0xfffa1d, 0x00u8);

	// Now ask the STe to reconfigure Timer C for 50Hz operation
	emulator.configure_timer(SndhTimer::C, 50);
	// Read back the interrupt vector address to make sure it (still) points at the timer routine
	assert_eq!(mmio.read_address::<u32>(0x000114), 0x001008);
	// Now read back the MFP settings for Timer C to check they're correct
	assert_eq!(mmio.read_address::<u8>(0xfffa23), 245);
	assert_eq!(mmio.read_address::<u8>(0xfffa1d), 0x70);
	// Read back the settings area and make sure those values are correct
	assert_eq!(mmio.read_address::<u8>(0x001000), 200);
	assert_eq!(mmio.read_address::<u8>(0x001001), 245);
	assert_eq!(mmio.read_address::<u8>(0x001002), 152);
	assert_eq!(mmio.read_address::<u8>(0x001003), 0);
}

#[test]
fn copy_to_ram()
{
	let mut emulator = AtariSTe::new();
	let mmio = emulator.memory_map();
	let (sndh_name, mut sndh_file) = sndh_file("copy_to_ram");
	// Start by trying to read all of the SNDH data into RAM, having made sure it's valid
	let mut decruncher = SndhDecruncher::new(&mut sndh_file).expect("Valid SNDH file results in valid decrunched data");
	drop(sndh_file);
	assert!(fs::remove_file(&sndh_name).is_ok());
	assert!(emulator.copy_to_ram(&mut decruncher).is_ok());
	// Having done this, put the SNDH source data back to the start
	decruncher.seek_start();
	// And try to read each byte back out of RAM and compare it to the source file data
	for offset in 0..decruncher.length() {
		// Read the source byte from the SNDH data
		let expected_byte = {
			let mut data = [0];
			assert!(decruncher.read(&mut data).is_ok());
			data[0]
		};
		// Read the matching byte back out from memory and check it
		assert_eq!(mmio.read_address::<u8>(0x010000 + offset as u32), expected_byte);
	}
}

#[test]
fn init_and_exit()
{
	// Set the emulator up with the contents of our test SNDH file
	let mut emulator = AtariSTe::new();
	let mmio = emulator.memory_map();
	let (sndh_name, mut sndh_file) = sndh_file("init_and_exit");
	let mut decruncher = SndhDecruncher::new(&mut sndh_file).expect("Valid SNDH file results in valid decrunched data");
	drop(sndh_file);
	assert!(fs::remove_file(&sndh_name).is_ok());
	assert!(emulator.copy_to_ram(&mut decruncher).is_ok());
	drop(decruncher);
	// Try to initialised the first subtune
	assert!(emulator.init(1));
	// Now check that the area the program uses for PSG register backups is properly populated
	assert_eq!(mmio.read_address::<u8>(0x01007c), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x01007d), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x01007e), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x01007f), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x010080), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x010081), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x010082), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x010083), 0x3f);
	assert_eq!(mmio.read_address::<u8>(0x010084), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x010085), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x010086), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x010087), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x010088), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x010089), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x01008a), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x01008b), 0x00);
	// And check that the area the program uses for DMA register backups is properly populated
	assert_eq!(mmio.read_address::<u8>(0x01008c), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x01008d), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x01008e), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x01008f), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x010090), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x010091), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x010092), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x010093), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x010094), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x010095), 0x00);
	assert_eq!(mmio.read_address::<u8>(0x010096), 0x83);
	// And try and deinitialise the tune
	assert!(emulator.exit());
}
