// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::{assert_matches, fs};

use rand::Rng;
use rand::rand_core::UnwrapErr;
use rand::rngs::SysRng;

use super::{DecoderContext, Error, Wav};
use crate::FileInfo;

#[test]
fn chunk_skipping()
{
	// Create and open a test file to feed into the decoder
	let rand_suffix = UnwrapErr(SysRng).next_u64();
	let file_name = format!("skip_to_chunk_{rand_suffix:016x}.wav");
	let mut file = File::create_new(&file_name).unwrap();
	// Start with a chunk that will be immediately found, no big deal
	assert!(file.write_all(b"fmt ").is_ok());
	// Now stick in some junk for a 0-byte chunk so there's something to skip over
	assert!(file.write_all(b"junk").is_ok());
	assert!(file.write_all(&0u32.to_le_bytes()).is_ok());
	// Followed immediately by a data chunk
	assert!(file.write_all(b"data").is_ok());
	// Finally, tag another junk chunk in for something to skip past to find EOF
	assert!(file.write_all(b"junk").is_ok());
	assert!(file.write_all(&4u32.to_le_bytes()).is_ok());

	assert!(file.rewind().is_ok());
	// Now make a context and start trying to skip chunks
	let mut ctx = DecoderContext::new(file, 24);
	// Look for a format chunk first
	assert!(ctx.skip_to_chunk(*b"fmt ").is_ok());
	// Now look for a data chunk
	assert!(ctx.skip_to_chunk(*b"data").is_ok());
	// Attempt to look for another chunk but expect it to fail as EOF happens
	assert_matches!(ctx.skip_to_chunk(*b"meow"), Err(Error::InvalidWAV));

	// Add one more chunk tag and try another read that should fail before of the EOF condition
	assert!(ctx.file.write_all(b"bark").is_ok());
	assert!(ctx.file.seek(SeekFrom::Current(-4)).is_ok());
	// Finally, try and look for a different chunk, and expect it to fail as EOF happens
	assert_matches!(ctx.skip_to_chunk(*b"meow"), Err(Error::InvalidWAV));

	// Clean up
	drop(ctx);
	assert!(fs::remove_file(&file_name).is_ok());
}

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

#[test]
fn decode_16b_int()
{
	// Create and open a test file to feed into the decoder
	let rand_suffix = UnwrapErr(SysRng).next_u64();
	let file_name = format!("decode_{rand_suffix:016x}.wav");
	let mut file = File::create_new(&file_name).unwrap();
	// Write out a hand encoded format header (minus its framing)
	assert!(file.write_all(&1u16.to_le_bytes()).is_ok()); // PCM
	assert!(file.write_all(&1u16.to_le_bytes()).is_ok()); // 1 channel
	assert!(file.write_all(&11025u32.to_le_bytes()).is_ok()); // 11.025kHz
	assert!(file.write_all(&22050u32.to_le_bytes()).is_ok()); // 22.05kBps
	assert!(file.write_all(&2u16.to_le_bytes()).is_ok()); // 2Bpb
	assert!(file.write_all(&16u16.to_le_bytes()).is_ok()); // 16bps
	// Write out a sequence of test data that's been selected to massage various edge cases
	assert!(
		file.write_all(&[
			0x00, 0x00, 0xff, 0x7f, 0x00, 0x80, 0x01, 0x80, 0x01, 0x00, 0x3f, 0x00, 0xfc, 0xff, 0xfe, 0xff, 0xff, 0xff,
			0x1f, 0x00, 0x0f, 0x00, 0x00, 0xf0, 0xaa, 0x55, 0x55, 0xaa, 0xf8, 0xff, 0x00, 0x00
		])
		.is_ok()
	);
	assert!(file.rewind().is_ok());
	// Now make a context with the test data and have it read the format chunk
	let mut ctx = DecoderContext::new(file, 32);
	let mut info = FileInfo::default();
	assert!(ctx.read_format(&mut info).is_ok());
	assert_eq!(info.sample_rate, 11025);
	assert_eq!(info.bits_per_sample, 16);
	assert_eq!(info.channels, 1);
	// Try and ask for some samples
	let mut buffer = [0; 32];
	assert_matches!(ctx.read_pcm_samples(&mut buffer, 32), Ok(32));
	// Now we have those sample, make sure they're the ones we expect (reading values as native integers)
	assert_eq!(u16::from_ne_bytes(*buffer[0..2].as_array::<2>().unwrap()), 0x0000);
	assert_eq!(u16::from_ne_bytes(*buffer[2..4].as_array::<2>().unwrap()), 0x7fff);
	assert_eq!(u16::from_ne_bytes(*buffer[4..6].as_array::<2>().unwrap()), 0x8000);
	assert_eq!(u16::from_ne_bytes(*buffer[6..8].as_array::<2>().unwrap()), 0x8001);
	assert_eq!(u16::from_ne_bytes(*buffer[8..10].as_array::<2>().unwrap()), 0x0001);
	assert_eq!(u16::from_ne_bytes(*buffer[10..12].as_array::<2>().unwrap()), 0x003f);
	assert_eq!(u16::from_ne_bytes(*buffer[12..14].as_array::<2>().unwrap()), 0xfffc);
	assert_eq!(u16::from_ne_bytes(*buffer[14..16].as_array::<2>().unwrap()), 0xfffe);
	assert_eq!(u16::from_ne_bytes(*buffer[16..18].as_array::<2>().unwrap()), 0xffff);
	assert_eq!(u16::from_ne_bytes(*buffer[18..20].as_array::<2>().unwrap()), 0x001f);
	assert_eq!(u16::from_ne_bytes(*buffer[20..22].as_array::<2>().unwrap()), 0x000f);
	assert_eq!(u16::from_ne_bytes(*buffer[22..24].as_array::<2>().unwrap()), 0xf000);
	assert_eq!(u16::from_ne_bytes(*buffer[24..26].as_array::<2>().unwrap()), 0x55aa);
	assert_eq!(u16::from_ne_bytes(*buffer[26..28].as_array::<2>().unwrap()), 0xaa55);
	assert_eq!(u16::from_ne_bytes(*buffer[28..30].as_array::<2>().unwrap()), 0xfff8);
	assert_eq!(u16::from_ne_bytes(*buffer[30..32].as_array::<2>().unwrap()), 0x0000);
	// Clean up
	drop(ctx);
	assert!(fs::remove_file(&file_name).is_ok());
}

#[test]
fn decode_24b_int()
{
	// Create and open a test file to feed into the decoder
	let rand_suffix = UnwrapErr(SysRng).next_u64();
	let file_name = format!("decode_{rand_suffix:016x}.wav");
	let mut file = File::create_new(&file_name).unwrap();
	// Write out a hand encoded format header (minus its framing)
	assert!(file.write_all(&1u16.to_le_bytes()).is_ok()); // PCM
	assert!(file.write_all(&1u16.to_le_bytes()).is_ok()); // 1 channel
	assert!(file.write_all(&44100u32.to_le_bytes()).is_ok()); // 44.1kHz
	assert!(file.write_all(&132300u32.to_le_bytes()).is_ok()); // 132.3kBps
	assert!(file.write_all(&3u16.to_le_bytes()).is_ok()); // 3Bpb
	assert!(file.write_all(&24u16.to_le_bytes()).is_ok()); // 24bps
	// Write out a sequence of test data that's been selected to massage various edge cases
	assert!(
		file.write_all(&[
			0xff, 0x00, 0x00, 0x00, 0xff, 0x7f, 0xff, 0x00, 0x80, 0x00, 0x01, 0x80, 0xff, 0x01, 0x00, 0x00, 0x3f, 0x00,
			0xff, 0xfc, 0xff, 0x00, 0xfe, 0xff, 0xff, 0xff, 0xff, 0x00, 0x1f, 0x00, 0xff, 0x0f, 0x00, 0x00, 0x00, 0xf0,
			0xff, 0xaa, 0x55, 0x00, 0x55, 0xaa, 0xff, 0xf8, 0xff, 0x00, 0x00, 0x00
		])
		.is_ok()
	);
	assert!(file.rewind().is_ok());
	// Now make a context with the test data and have it read the format chunk
	let mut ctx = DecoderContext::new(file, 48);
	let mut info = FileInfo::default();
	assert!(ctx.read_format(&mut info).is_ok());
	assert_eq!(info.sample_rate, 44100);
	assert_eq!(info.bits_per_sample, 16);
	assert_eq!(info.channels, 1);
	// Try and ask for some samples
	let mut buffer = [0; 32];
	assert_matches!(ctx.read_pcm_samples(&mut buffer, 48), Ok(32));
	// Now we have those sample, make sure they're the ones we expect (reading values as native integers)
	assert_eq!(u16::from_ne_bytes(*buffer[0..2].as_array::<2>().unwrap()), 0x0000);
	assert_eq!(u16::from_ne_bytes(*buffer[2..4].as_array::<2>().unwrap()), 0x7fff);
	assert_eq!(u16::from_ne_bytes(*buffer[4..6].as_array::<2>().unwrap()), 0x8000);
	assert_eq!(u16::from_ne_bytes(*buffer[6..8].as_array::<2>().unwrap()), 0x8001);
	assert_eq!(u16::from_ne_bytes(*buffer[8..10].as_array::<2>().unwrap()), 0x0001);
	assert_eq!(u16::from_ne_bytes(*buffer[10..12].as_array::<2>().unwrap()), 0x003f);
	assert_eq!(u16::from_ne_bytes(*buffer[12..14].as_array::<2>().unwrap()), 0xfffc);
	assert_eq!(u16::from_ne_bytes(*buffer[14..16].as_array::<2>().unwrap()), 0xfffe);
	assert_eq!(u16::from_ne_bytes(*buffer[16..18].as_array::<2>().unwrap()), 0xffff);
	assert_eq!(u16::from_ne_bytes(*buffer[18..20].as_array::<2>().unwrap()), 0x001f);
	assert_eq!(u16::from_ne_bytes(*buffer[20..22].as_array::<2>().unwrap()), 0x000f);
	assert_eq!(u16::from_ne_bytes(*buffer[22..24].as_array::<2>().unwrap()), 0xf000);
	assert_eq!(u16::from_ne_bytes(*buffer[24..26].as_array::<2>().unwrap()), 0x55aa);
	assert_eq!(u16::from_ne_bytes(*buffer[26..28].as_array::<2>().unwrap()), 0xaa55);
	assert_eq!(u16::from_ne_bytes(*buffer[28..30].as_array::<2>().unwrap()), 0xfff8);
	assert_eq!(u16::from_ne_bytes(*buffer[30..32].as_array::<2>().unwrap()), 0x0000);
	// Clean up
	drop(ctx);
	assert!(fs::remove_file(&file_name).is_ok());
}

#[test]
fn decode_32b_int()
{
	// Create and open a test file to feed into the decoder
	let rand_suffix = UnwrapErr(SysRng).next_u64();
	let file_name = format!("decode_{rand_suffix:016x}.wav");
	let mut file = File::create_new(&file_name).unwrap();
	// Write out a hand encoded format header (minus its framing)
	assert!(file.write_all(&1u16.to_le_bytes()).is_ok()); // PCM
	assert!(file.write_all(&1u16.to_le_bytes()).is_ok()); // 1 channel
	assert!(file.write_all(&44100u32.to_le_bytes()).is_ok()); // 44.1kHz
	assert!(file.write_all(&176400u32.to_le_bytes()).is_ok()); // 176.4kBps
	assert!(file.write_all(&4u16.to_le_bytes()).is_ok()); // 4Bpb
	assert!(file.write_all(&32u16.to_le_bytes()).is_ok()); // 32bps
	// Write out a sequence of test data that's been selected to massage various edge cases
	assert!(
		file.write_all(&[
			0xff, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0x7f, 0xff, 0x00, 0x00, 0x80, 0x00, 0xff, 0x01, 0x80, 0xff, 0x00,
			0x01, 0x00, 0x00, 0xff, 0x3f, 0x00, 0xff, 0x00, 0xfc, 0xff, 0x00, 0xff, 0xfe, 0xff, 0xff, 0x00, 0xff, 0xff,
			0x00, 0xff, 0x1f, 0x00, 0xff, 0x00, 0x0f, 0x00, 0x00, 0xff, 0x00, 0xf0, 0xff, 0x00, 0xaa, 0x55, 0x00, 0xff,
			0x55, 0xaa, 0xff, 0x00, 0xf8, 0xff, 0x00, 0xff, 0x00, 0x00
		])
		.is_ok()
	);
	assert!(file.rewind().is_ok());
	// Now make a context with the test data and have it read the format chunk
	let mut ctx = DecoderContext::new(file, 64);
	let mut info = FileInfo::default();
	assert!(ctx.read_format(&mut info).is_ok());
	assert_eq!(info.sample_rate, 44100);
	assert_eq!(info.bits_per_sample, 16);
	assert_eq!(info.channels, 1);
	// Try and ask for some samples
	let mut buffer = [0; 32];
	assert_matches!(ctx.read_pcm_samples(&mut buffer, 64), Ok(32));
	// Now we have those sample, make sure they're the ones we expect (reading values as native integers)
	assert_eq!(u16::from_ne_bytes(*buffer[0..2].as_array::<2>().unwrap()), 0x0000);
	assert_eq!(u16::from_ne_bytes(*buffer[2..4].as_array::<2>().unwrap()), 0x7fff);
	assert_eq!(u16::from_ne_bytes(*buffer[4..6].as_array::<2>().unwrap()), 0x8000);
	assert_eq!(u16::from_ne_bytes(*buffer[6..8].as_array::<2>().unwrap()), 0x8001);
	assert_eq!(u16::from_ne_bytes(*buffer[8..10].as_array::<2>().unwrap()), 0x0001);
	assert_eq!(u16::from_ne_bytes(*buffer[10..12].as_array::<2>().unwrap()), 0x003f);
	assert_eq!(u16::from_ne_bytes(*buffer[12..14].as_array::<2>().unwrap()), 0xfffc);
	assert_eq!(u16::from_ne_bytes(*buffer[14..16].as_array::<2>().unwrap()), 0xfffe);
	assert_eq!(u16::from_ne_bytes(*buffer[16..18].as_array::<2>().unwrap()), 0xffff);
	assert_eq!(u16::from_ne_bytes(*buffer[18..20].as_array::<2>().unwrap()), 0x001f);
	assert_eq!(u16::from_ne_bytes(*buffer[20..22].as_array::<2>().unwrap()), 0x000f);
	assert_eq!(u16::from_ne_bytes(*buffer[22..24].as_array::<2>().unwrap()), 0xf000);
	assert_eq!(u16::from_ne_bytes(*buffer[24..26].as_array::<2>().unwrap()), 0x55aa);
	assert_eq!(u16::from_ne_bytes(*buffer[26..28].as_array::<2>().unwrap()), 0xaa55);
	assert_eq!(u16::from_ne_bytes(*buffer[28..30].as_array::<2>().unwrap()), 0xfff8);
	assert_eq!(u16::from_ne_bytes(*buffer[30..32].as_array::<2>().unwrap()), 0x0000);
	// Clean up
	drop(ctx);
	assert!(fs::remove_file(&file_name).is_ok());
}

#[test]
fn read_wav()
{
	// Create and open a test file to feed into the decoder
	let rand_suffix = UnwrapErr(SysRng).next_u64();
	let file_name = format!("read_wav_{rand_suffix:016x}.wav");
	let mut file = File::create_new(&file_name).unwrap();
	// Write in a RIFF chunk that's valid for a wave file
	assert!(file.write_all(b"RIFF").is_ok());
	// RIFF chunk encompases 68 bytes - 4 for the format tag, 24 for the format chunk, and 40 for the data chunk
	assert!(file.write_all(&68u32.to_le_bytes()).is_ok());
	assert!(file.write_all(b"WAVE").is_ok());
	// Then write in a format chunk
	assert!(file.write_all(b"fmt ").is_ok());
	assert!(file.write_all(&16u32.to_le_bytes()).is_ok()); // 16 bytes follow
	assert!(file.write_all(&1u16.to_le_bytes()).is_ok()); // PCM
	assert!(file.write_all(&1u16.to_le_bytes()).is_ok()); // 1 channel
	assert!(file.write_all(&44100u32.to_le_bytes()).is_ok()); // 44.1kHz
	assert!(file.write_all(&88200u32.to_le_bytes()).is_ok()); // 88.2kBps
	assert!(file.write_all(&2u16.to_le_bytes()).is_ok()); // 2Bpb
	assert!(file.write_all(&16u16.to_le_bytes()).is_ok()); // 16Bps
	// Finally, provide a data chunk with a small test sequence of samples
	assert!(file.write_all(b"data").is_ok());
	assert!(file.write_all(&32u32.to_le_bytes()).is_ok()); // 32 bytes follow
	assert!(
		file.write_all(&[
			0x00, 0x00, 0xff, 0x7f, 0x00, 0x80, 0x01, 0x80, 0x01, 0x00, 0x3f, 0x00, 0xfc, 0xff, 0xfe, 0xff, 0xff, 0xff,
			0x1f, 0x00, 0x0f, 0x00, 0x00, 0xf0, 0xaa, 0x55, 0x55, 0xaa, 0xf8, 0xff, 0x00, 0x00
		])
		.is_ok()
	);
	// Now we're done, close the file
	drop(file);
	// Set up to read the file with the decoder
	let file = Wav::open_read(&file_name);
	// Clean up and unpack the result
	assert!(fs::remove_file(&file_name).is_ok());
	let mut file = file.unwrap();
	// Test the playback buffer is valid
	assert_eq!(file.playback_buffer().len(), 8192);
	// Extract the FileInfo that was created and validate it
	let info = file.file_info();
	assert_eq!(info.total_time, 0);
	assert_eq!(info.sample_rate, 44100);
	assert_eq!(info.bits_per_sample, 16);
	assert_eq!(info.channels, 1);
	// Then read out the samples and check they're okay
	let mut buffer = [0; 32];
	assert_matches!(file.fill_buffer(&mut buffer), Ok(32));
	// Now we have those sample, make sure they're the ones we expect (reading values as native integers)
	assert_eq!(u16::from_ne_bytes(*buffer[0..2].as_array::<2>().unwrap()), 0x0000);
	assert_eq!(u16::from_ne_bytes(*buffer[2..4].as_array::<2>().unwrap()), 0x7fff);
	assert_eq!(u16::from_ne_bytes(*buffer[4..6].as_array::<2>().unwrap()), 0x8000);
	assert_eq!(u16::from_ne_bytes(*buffer[6..8].as_array::<2>().unwrap()), 0x8001);
	assert_eq!(u16::from_ne_bytes(*buffer[8..10].as_array::<2>().unwrap()), 0x0001);
	assert_eq!(u16::from_ne_bytes(*buffer[10..12].as_array::<2>().unwrap()), 0x003f);
	assert_eq!(u16::from_ne_bytes(*buffer[12..14].as_array::<2>().unwrap()), 0xfffc);
	assert_eq!(u16::from_ne_bytes(*buffer[14..16].as_array::<2>().unwrap()), 0xfffe);
	assert_eq!(u16::from_ne_bytes(*buffer[16..18].as_array::<2>().unwrap()), 0xffff);
	assert_eq!(u16::from_ne_bytes(*buffer[18..20].as_array::<2>().unwrap()), 0x001f);
	assert_eq!(u16::from_ne_bytes(*buffer[20..22].as_array::<2>().unwrap()), 0x000f);
	assert_eq!(u16::from_ne_bytes(*buffer[22..24].as_array::<2>().unwrap()), 0xf000);
	assert_eq!(u16::from_ne_bytes(*buffer[24..26].as_array::<2>().unwrap()), 0x55aa);
	assert_eq!(u16::from_ne_bytes(*buffer[26..28].as_array::<2>().unwrap()), 0xaa55);
	assert_eq!(u16::from_ne_bytes(*buffer[28..30].as_array::<2>().unwrap()), 0xfff8);
	assert_eq!(u16::from_ne_bytes(*buffer[30..32].as_array::<2>().unwrap()), 0x0000);
	// Check that trying to fill the buffer again results in an EOF error
	assert_matches!(file.fill_buffer(&mut buffer), Err(Error::EndOfFile));
}

#[test]
fn error_display()
{
	let error = Error::from(io::Error::new(io::ErrorKind::UnexpectedEof, "EOF"));
	assert_eq!(error.to_string(), "I/O error: EOF");
	assert_eq!(Error::InvalidWAV.to_string(), "Invalid WAV file");
	assert_eq!(Error::EndOfFile.to_string(), "End of WAV file reached");
	assert_eq!(Error::UnsupportedBitsPerSample.to_string(), "Unsupported bits per sample");
}
