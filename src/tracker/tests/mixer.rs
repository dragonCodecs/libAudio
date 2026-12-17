// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use super::Clip;

#[test]
fn clip_u8()
{
	// Assert that clipping a negative value gives us the minimum
	assert_eq!(u8::MAX.clip(1, 32), 1);
	// Assert that clipping the minimum gives us the minium
	assert_eq!(1u8.clip(1, 32), 1);
	// Assert that clipping above the maximum, but not negative, gives us the maximum
	assert_eq!(64u8.clip(0, 32), 32);
	// Assert that clipping above maximum and maximally negative still gives us the minimum
	assert_eq!(128u8.clip(0, 64), 0);
	// Assert that clipping in the normal range gives us the value unchanged
	assert_eq!(32u8.clip(0, 64), 32);
}

#[test]
fn clip_u16()
{
	// Assert that clipping a negative value gives us the minimum
	assert_eq!(u16::MAX.clip(1, 256), 1);
	// Assert that clipping the minimum gives us the minium
	assert_eq!(1u16.clip(1, 32), 1);
	// Assert that clipping above the maximum, but not negative, gives us the maximum
	assert_eq!(256u16.clip(0, 128), 128);
	// Assert that clipping above maximum and maximally negative still gives us the minimum
	assert_eq!(32768u16.clip(0, 256), 0);
	// Assert that clipping in the normal range gives us the value unchanged
	assert_eq!(512u16.clip(0, 1024), 512);
}

#[test]
fn clip_u32()
{
	// Assert that clipping a negative value gives us the minimum
	assert_eq!(u32::MAX.clip(1, 65536), 1);
	// Assert that clipping the minimum gives us the minium
	assert_eq!(1u32.clip(1, 32), 1);
	// Assert that clipping above the maximum, but not negative, gives us the maximum
	assert_eq!(65536u32.clip(0, 32768), 32768);
	// Assert that clipping above maximum and maximally negative still gives us the minimum
	assert_eq!(2147483648u32.clip(0, 32768), 0);
	// Assert that clipping in the normal range gives us the value unchanged
	assert_eq!(1024u32.clip(0, 7040), 1024);
}
