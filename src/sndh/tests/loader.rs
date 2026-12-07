// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use super::SndhTimer;

#[test]
fn timer_conversions()
{
	assert_eq!(SndhTimer::try_from(b'A').unwrap(), SndhTimer::A);
	assert_eq!(SndhTimer::try_from(b'B').unwrap(), SndhTimer::B);
	assert_eq!(SndhTimer::try_from(b'C').unwrap(), SndhTimer::C);
	assert_eq!(SndhTimer::try_from(b'D').unwrap(), SndhTimer::D);
	assert_eq!(SndhTimer::try_from(b'V').unwrap(), SndhTimer::Vbl);
	assert_eq!(SndhTimer::A.as_index(), Some(0));
	assert_eq!(SndhTimer::B.as_index(), Some(1));
	assert_eq!(SndhTimer::C.as_index(), Some(2));
	assert_eq!(SndhTimer::D.as_index(), Some(3));
	assert_eq!(SndhTimer::Vbl.as_index(), None);
}
