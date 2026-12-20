// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use super::LoopScanner;
use crate::FileInfo;
use crate::tracker::{Command, Effect, EffectMod, EffectS3m, Header, ModuleFile, ModuleType, Pattern, VolumeEffect};

const fn default_command() -> Command
{
	Command {
		sample: 0,
		note: 0,
		volume_effect: VolumeEffect::None,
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
					// NB: this would never happen in a real song, but we need to test both
					effect: Effect::S3MExtended(EffectS3m::Loop),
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
				// Now jump to the second pattern
				Command {
					effect: Effect::PositionJump,
					param: 2,
					..default_command()
				},
				default_command(),
				default_command(),
				default_command(),
				default_command(),
				default_command(),
				// Jump to row 0 in the next pattern
				Command {
					effect: Effect::PatternBreak,
					param: 0,
					..default_command()
				},
			]),
			Box::new([
				// Pattern loop starts, do 4 rows of 100bpm
				Command {
					effect: Effect::Tempo,
					param: 100,
					..default_command()
				},
				default_command(),
				default_command(),
				default_command(),
				// Back to 125
				Command {
					effect: Effect::Tempo,
					param: 125,
					..default_command()
				},
				// Pattern loop ends, apply a pattern delay to tweak where we land back to by 1 row
				Command {
					// NB: just as with the loop above, this is done for coverage only
					effect: Effect::S3MExtended(EffectS3m::DelayPattern),
					param: 3,
					..default_command()
				},
				// Now apply a speed change
				Command {
					effect: Effect::Speed,
					param: 5,
					..default_command()
				},
				default_command(), // Speed changes
				default_command(), // Speed changes
				// Jump to row 3
				Command {
					effect: Effect::PatternBreak,
					param: 3,
					..default_command()
				},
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
			Box::new([
				default_command(),
				default_command(),
				// Jump to row 4
				Command {
					effect: Effect::PatternBreak,
					param: 4,
					..default_command()
				},
				// Now jump back to the first pattern
				Command {
					effect: Effect::PositionJump,
					param: 0,
					..default_command()
				},
				// Try and jump back to row 2 - this would cause an infinite loop,
				// which should then get broken by the scanner by disabling the jump
				Command {
					effect: Effect::PatternBreak,
					param: 2,
					..default_command()
				},
				default_command(),
				default_command(),
				// Set the tempo to 40bmp
				Command {
					effect: Effect::Tempo,
					param: 40,
					..default_command()
				},
				// Now try and knock it down past 32
				Command {
					effect: Effect::Tempo,
					param: 0x03,
					..default_command()
				},
				// And back up
				Command {
					effect: Effect::Tempo,
					param: 0x13,
					..default_command()
				},
				// Restore it to 125
				Command {
					effect: Effect::Tempo,
					param: 125,
					..default_command()
				},
				default_command(),
				default_command(),
				default_command(),
				default_command(),
				default_command(),
			]),
			Box::new([
				default_command(),
				default_command(),
				// Jump to this pattern
				Command {
					effect: Effect::PositionJump,
					param: 2,
					..default_command()
				},
				// Jump to row 10
				Command {
					effect: Effect::PatternBreak,
					param: 10,
					..default_command()
				},
				// Jump to this pattern
				Command {
					effect: Effect::PositionJump,
					param: 2,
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
				default_command(),
				default_command(),
			]),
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
	assert_eq!(info.total_time, 9);
	// Now pick out and validate the loop-causing commands that got disabled by the scanner
	assert_eq!(file.patterns[1].as_ref().unwrap().commands[0][4], Command {
		effect: Effect::DisabledPatternBreak,
		param: 2,
		..default_command()
	});
	assert_eq!(file.patterns[1].as_ref().unwrap().commands[1][4], Command {
		effect: Effect::DisabledPositionJump,
		param: 2,
		..default_command()
	});
}
