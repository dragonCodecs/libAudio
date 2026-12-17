// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::array;

use super::LoopScanner;
use crate::FileInfo;
use crate::tracker::{Command, Effect, EffectMod, Header, ModuleFile, ModuleType, Pattern};

const fn default_command() -> Command
{
	Command {
		sample: 0,
		note: 0,
		volume_effect: 0,
		volume_param: 0,
		effect: Effect::None,
		param: 0,
		arpeggio_index: 0,
	}
}

#[test]
fn loop_scanner()
{
	// Build our fake file's header
	let header = Header {
		channels: 2,
		orders: Box::new([0, 255, 1]),
		..Header::default()
	};
	// Build the two patterns
	let pattern0 = Pattern {
		commands: Box::new([
			Box::new([
				// Let's start with a simple 6 row pattern loop that repeats 4 times
				Command {
					effect: Effect::ModExtended(EffectMod::Loop),
					param: 0,
					..default_command()
				},
				default_command(),
				default_command(),
				default_command(),
				default_command(),
				Command {
					effect: Effect::ModExtended(EffectMod::Loop),
					param: 4,
					..default_command()
				},
				// Now apply a pattern delay
				Command {
					effect: Effect::ModExtended(EffectMod::DelayPattern),
					param: 1,
					..default_command()
				},
				// Now apply a speed change to compensate for the delay
				Command {
					effect: Effect::Speed,
					param: 2,
					..default_command()
				},
				// Back to full speed
				// Now apply a speed change to compensate for the delay
				Command {
					effect: Effect::Speed,
					param: 6,
					..default_command()
				},
				default_command(),
				default_command(),
				default_command(),
				default_command(),
				default_command(),
				default_command(),
				default_command(),
			]),
			Box::new([
				default_command(), // Pattern loop starts
				default_command(),
				default_command(),
				default_command(),
				default_command(),
				default_command(), // Pattern loop ends
				// Now apply a speed change
				Command {
					effect: Effect::Speed,
					param: 5,
					..default_command()
				},
				default_command(),
				default_command(),
				default_command(),
				default_command(),
				default_command(),
				default_command(),
				default_command(),
				default_command(),
				default_command(),
			]),
		]),
		rows: 16,
	};
	let pattern1 = Pattern {
		commands: Box::new([
			Box::new(array::from_fn::<Command, 16, fn(usize) -> Command>(|_| default_command())),
			Box::new(array::from_fn::<Command, 16, fn(usize) -> Command>(|_| default_command())),
		]),
		rows: 16,
	};
	// Glue everything together into a fake file
	let mut file = ModuleFile::new(
		ModuleType::Mod,
		header,
		Box::new([]),
		Box::new([Some(pattern0), Some(pattern1)]),
		Box::new([]),
		56,
		7040,
	);
	// Setup the parameters needed for the scanner
	let mut info = FileInfo {
		sample_rate: 44100,
		..FileInfo::default()
	};
	// Run the scan and validate the number of samples returned is correct
	file.loop_scan_patterns(&mut info);
	// 882 samples per tick, 6 ticks per row = 5292 samples per row
	// There are then 50 effective rows giving 264600 samples, or 6s of audio
	assert_eq!(info.total_time, 7);
}
