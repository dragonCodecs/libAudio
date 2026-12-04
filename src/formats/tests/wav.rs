// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fs;
use std::fs::File;
use std::io::{Seek, Write};

use rand::Rng;
use rand::rand_core::UnwrapErr;
use rand::rngs::SysRng;

use super::DecoderContext;
use crate::FileInfo;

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
	assert!(file.write_all(&22050u32.to_le_bytes()).is_ok()); // 22.05Bps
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
	let result = ctx.read_pcm_samples(&mut buffer, 16);
	assert!(result.is_ok());
	if let Ok(length) = result {
		assert_eq!(length, 16);
	}
	// Now we have those sample, make sure they're the ones we expect (taking into account signed-unsigned conversion!)
	assert_eq!(buffer, [
		0x80, 0xff, 0x00, 0x01, 0x81, 0xbf, 0x7c, 0x7e, 0x7f, 0x9f, 0x8f, 0x70, 0xda, 0x25, 0x78, 0x80
	]);
	// Clean up
	drop(ctx);
	assert!(fs::remove_file(&file_name).is_ok());
}
