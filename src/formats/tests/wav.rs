// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::{assert_matches, fs};

use rand::Rng;
use rand::rand_core::UnwrapErr;
use rand::rngs::SysRng;

use super::{DecoderContext, Error};
use crate::FileInfo;

#[test]
fn bad_format()
{
	// Create and open a test file to feed into the decoder
	let rand_suffix = UnwrapErr(SysRng).next_u64();
	let file_name = format!("bad_format_{rand_suffix:016x}.wav");
	let mut file = File::create_new(&file_name).unwrap();
	// Write out a few variations of bad format header (minus the framing)
	assert!(file.write_all(&2u16.to_le_bytes()).is_ok()); // ADPCM
	assert!(file.write_all(&0u16.to_le_bytes()).is_ok()); // 0 channels
	assert!(file.write_all(&44100u32.to_le_bytes()).is_ok()); // 44.1kHz
	assert!(file.write_all(&88200u32.to_le_bytes()).is_ok()); // 88.2kBps
	assert!(file.write_all(&2u16.to_le_bytes()).is_ok()); // 2Bpb
	assert!(file.write_all(&16u16.to_le_bytes()).is_ok()); // 16Bps
	// ..
	assert!(file.write_all(&9u16.to_le_bytes()).is_ok()); // DRM
	assert!(file.write_all(&2u16.to_le_bytes()).is_ok()); // 2 channels
	assert!(file.write_all(&44100u32.to_le_bytes()).is_ok()); // 44.1kHz
	assert!(file.write_all(&88200u32.to_le_bytes()).is_ok()); // 88.2kBps
	assert!(file.write_all(&2u16.to_le_bytes()).is_ok()); // 2Bpb
	assert!(file.write_all(&32u16.to_le_bytes()).is_ok()); // 32Bps
	// ..
	assert!(file.write_all(&1u16.to_le_bytes()).is_ok()); // PCM
	assert!(file.write_all(&1024u16.to_le_bytes()).is_ok()); // 1024 channels
	assert!(file.write_all(&44100u32.to_le_bytes()).is_ok()); // 44.1kHz
	assert!(file.write_all(&88200u32.to_le_bytes()).is_ok()); // 88.2kBps
	assert!(file.write_all(&2u16.to_le_bytes()).is_ok()); // 2Bpb
	assert!(file.write_all(&16u16.to_le_bytes()).is_ok()); // 16Bps
	// ..
	assert!(file.write_all(&3u16.to_le_bytes()).is_ok()); // IEEE Float
	assert!(file.write_all(&2u16.to_le_bytes()).is_ok()); // 2 channels
	assert!(file.write_all(&44100u32.to_le_bytes()).is_ok()); // 44.1kHz
	assert!(file.write_all(&88200u32.to_le_bytes()).is_ok()); // 88.2kBps
	assert!(file.write_all(&2u16.to_le_bytes()).is_ok()); // 2Bpb
	assert!(file.write_all(&0u16.to_le_bytes()).is_ok()); // 0Bps
	// ..
	assert!(file.write_all(&3u16.to_le_bytes()).is_ok()); // IEEE Float
	assert!(file.write_all(&2u16.to_le_bytes()).is_ok()); // 2 channels
	assert!(file.write_all(&44100u32.to_le_bytes()).is_ok()); // 44.1kHz
	assert!(file.write_all(&88200u32.to_le_bytes()).is_ok()); // 88.2kBps
	assert!(file.write_all(&2u16.to_le_bytes()).is_ok()); // 2Bpb
	assert!(file.write_all(&12u16.to_le_bytes()).is_ok()); // 12Bps

	assert!(file.rewind().is_ok());
	// Now make a context and start trying to read headers
	let mut ctx = DecoderContext::new(file, 0);
	let mut info = FileInfo::default();
	// First header should bomb from the invalid channel count w/ FileInfo left untouched
	// (it just happens that 16-bit samples is the default for FileInfo)
	assert_matches!(ctx.read_format(&mut info), Err(Error::InvalidWAV));
	assert_eq!(info, FileInfo::default());
	assert_eq!(ctx.bits_per_sample, 16);
	assert!(ctx.file.seek(SeekFrom::Start(16)).is_ok());
	// Second header should bomb from the unsupported format w/ FileInfo left untouched
	assert_matches!(ctx.read_format(&mut info), Err(Error::InvalidWAV));
	assert_eq!(info, FileInfo::default());
	assert_eq!(ctx.bits_per_sample, 16);
	assert!(ctx.file.seek(SeekFrom::Start(32)).is_ok());
	// Third header should bomb from the channel count being too large w/ FileInfo left untouched
	assert_matches!(ctx.read_format(&mut info), Err(Error::InvalidWAV));
	assert_eq!(info, FileInfo::default());
	assert_eq!(ctx.bits_per_sample, 16);
	assert!(ctx.file.seek(SeekFrom::Start(48)).is_ok());
	// Fourth header should bomb from the invalid bits per sample w/ FileInfo left untouched
	assert_matches!(ctx.read_format(&mut info), Err(Error::InvalidWAV));
	assert_eq!(info, FileInfo::default());
	assert_eq!(ctx.bits_per_sample, 0);
	assert!(ctx.file.seek(SeekFrom::Start(64)).is_ok());
	// Fifth header should bomb from the bits per sample being non-multiple-8 w/ FileInfo left untouched
	assert_matches!(ctx.read_format(&mut info), Err(Error::InvalidWAV));
	assert_eq!(info, FileInfo::default());
	assert_eq!(ctx.bits_per_sample, 12);

	// Clean up
	drop(ctx);
	assert!(fs::remove_file(&file_name).is_ok());
}

#[test]
fn decode_8b_int()
{
	// Create and open a test file to feed into the decoder
	let rand_suffix = UnwrapErr(SysRng).next_u64();
	let file_name = format!("decode_{rand_suffix:016x}.wav");
	let mut file = File::create_new(&file_name).unwrap();
	// Write out a hand encoded format header (minus its framing)
	assert!(file.write_all(&1u16.to_le_bytes()).is_ok()); // PCM
	assert!(file.write_all(&1u16.to_le_bytes()).is_ok()); // 1 channel
	assert!(file.write_all(&22050u32.to_le_bytes()).is_ok()); // 22.05kHz
	assert!(file.write_all(&22050u32.to_le_bytes()).is_ok()); // 22.05kBps
	assert!(file.write_all(&1u16.to_le_bytes()).is_ok()); // 1Bpb
	assert!(file.write_all(&8u16.to_le_bytes()).is_ok()); // 8bps
	// Write out a sequence of test data that's been selected to massage various edge cases
	assert!(
		file.write_all(&[
			0x00, 0x7f, 0x80, 0x81, 0x01, 0x3f, 0xfc, 0xfe, 0xff, 0x1f, 0x0f, 0xf0, 0x5a, 0xa5, 0xf8, 0x00
		])
		.is_ok()
	);
	assert!(file.rewind().is_ok());
	// Now make a context with the test data and have it read the format chunk
	let mut ctx = DecoderContext::new(file, 16);
	let mut info = FileInfo::default();
	assert!(ctx.read_format(&mut info).is_ok());
	assert_eq!(info.sample_rate, 22050);
	assert_eq!(info.bits_per_sample, 8);
	assert_eq!(info.channels, 1);
	// Try and ask for some samples
	let mut buffer = [0; 16];
	assert_matches!(ctx.read_pcm_samples(&mut buffer, 16), Ok(16));
	// Now we have those sample, make sure they're the ones we expect (taking into account signed-unsigned conversion!)
	assert_eq!(buffer, [
		0x80, 0xff, 0x00, 0x01, 0x81, 0xbf, 0x7c, 0x7e, 0x7f, 0x9f, 0x8f, 0x70, 0xda, 0x25, 0x78, 0x80
	]);
	// Clean up
	drop(ctx);
	assert!(fs::remove_file(&file_name).is_ok());
}
