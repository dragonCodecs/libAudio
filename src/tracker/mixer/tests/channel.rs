// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use super::I16d16;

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
