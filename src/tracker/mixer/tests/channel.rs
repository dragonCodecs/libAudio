// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use super::{I16d16, muldiv_u32};

#[test]
fn increment_helper()
{
	let mut value = I16d16::from(-1);
	assert_eq!(value.high, -1);
	assert_eq!(value.low, 0xfffc);
	value.negate();
	assert_eq!(value.high, 0);
	assert_eq!(value.low, 4);
	value.reset();
	assert_eq!(value.high, 0);
	assert_eq!(value.low, 0);
	let value = I16d16::from(0x003c00c3);
	assert_eq!(value.as_i32(), 0x003c00c0);
	assert_eq!(value.high, 60);
	assert_eq!(value.low, 192);
}

#[test]
fn muldiv_helper()
{
	// (1 * 0) / 1 should give a saturated answer
	assert_eq!(muldiv_u32(1, 0, 1), u32::MAX);
	// (1 * 1) / 1 should be 1
	assert_eq!(muldiv_u32(1, 1, 1), 1);
	// (u32::MAX * u32::MAX) / u32::MAX should be u32::MAX
	assert_eq!(muldiv_u32(u32::MAX, u32::MAX, u32::MAX), u32::MAX);
	// (25 * 15) / 5 should be 75
	assert_eq!(muldiv_u32(25, 15, 5), 75);
	// (10 * 10) / 1000 should give a saturated answer
	assert_eq!(muldiv_u32(10, 10, 1000), u32::MAX);
}
