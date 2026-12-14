// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::ops::{Add, AddAssign, Div, Mul, MulAssign};

#[derive(Clone, Copy)]
pub struct Fixed32d32
{
	i: u32,
	d: u32,
	is_negative: bool,
}

const LN2: Fixed32d32 = Fixed32d32::new_positive(0, 2977044472);

impl Fixed32d32
{
	pub const fn new_positive(i: u32, d: u32) -> Self
	{
		Self {
			i,
			d,
			is_negative: false,
		}
	}

	pub const fn from_positive(value: u32) -> Self
	{
		Self {
			i: value,
			d: 0,
			is_negative: false,
		}
	}

	pub const fn from_negative(value: u32) -> Self
	{
		Self {
			i: value,
			d: 0,
			is_negative: true,
		}
	}

	pub fn exp(&self) -> Self
	{
		// Exponentiate `self`
		let mut result = Self::from_positive(1);
		let mut x = Self::from_positive(1);
		let mut offset = 1u32;
		for bit in 1..=32 {
			offset = offset.wrapping_mul(bit);
			x *= *self;
			result += x / Self::from_positive(offset);
		}
		result
	}

	pub fn pow2(&self) -> Self
	{
		// First multiply my ln2, then expontentiate the result
		(*self * LN2).exp()
	}
}

impl Add for Fixed32d32
{
	type Output = Self;

	fn add(self, rhs: Self) -> Self
	{
		// If we're adding and the signs do not match, one side is negative and the other positive
		if self.is_negative != rhs.is_negative {
			// Convert to 64-bit signed and calculate the subtraction instead
			let mut d = self.d as i64 - rhs.d as i64;
			let mut i = self.i as i64 - rhs.i as i64;
			// Now apply a sign correction if it's us that's negative as we just did the opposite calculation
			if self.is_negative {
				d = -d;
				i = -i;
			}
			// Adjust the decimal part if it's negative now, as we want a positive decimal component
			let d_negative = d < 0;
			if d_negative {
				d += 1 << 32;
			}
			// Build the final value, handling sign extraction and conversion
			Self {
				i: if i < 0 {
					-i
				} else {
					i
				} as u32 - d_negative as u32,
				d: d as u32,
				is_negative: i < 0,
			}
		}
		// Otherwise they do match, so take the easy path
		else {
			// Add the decimal compoennts together
			let (d, overflow) = self.d.overflowing_add(rhs.d);
			// Add the integer and adjust for if the decimal overflowed, returning the resulting number
			Self {
				i: self.i + rhs.i + overflow as u32,
				d,
				is_negative: self.is_negative,
			}
		}
	}
}

impl Add<u32> for Fixed32d32
{
	type Output = Self;

	fn add(self, rhs: u32) -> Self
	{
		self + Fixed32d32::from_positive(rhs)
	}
}

impl AddAssign for Fixed32d32
{
	fn add_assign(&mut self, rhs: Self)
	{
		*self = *self + rhs;
	}
}

impl Mul for Fixed32d32
{
	type Output = Self;

	fn mul(self, rhs: Self) -> Self
	{
		// Cross-multiply upper to lower
		let e = rhs.i as u64 * self.d as u64;
		let f = self.i as u64 * rhs.d as u64;
		// Now cross-multiply the same-halves and recombine, completing the Karatsuba method multiplication
		let i = (self.i as u64 * rhs.i as u64) as u32 + (e >> 32) as u32 + (f >> 32) as u32;
		let d = ((self.d as u64 * rhs.d as u64) >> 32) as u32 + e as u32 + f as u32;
		// Finalise the result, handling the sign bit
		Self {
			i,
			d,
			is_negative: self.is_negative ^ rhs.is_negative,
		}
	}
}

impl Mul<Fixed32d32> for u32
{
	type Output = Fixed32d32;

	fn mul(self, rhs: Fixed32d32) -> Fixed32d32
	{
		Fixed32d32::from_positive(self) * rhs
	}
}

impl Mul<u32> for Fixed32d32
{
	type Output = Self;

	fn mul(self, rhs: u32) -> Self
	{
		self * Fixed32d32::from_positive(rhs)
	}
}

impl MulAssign for Fixed32d32
{
	fn mul_assign(&mut self, rhs: Self)
	{
		*self = *self * rhs;
	}
}

impl Div for Fixed32d32
{
	type Output = Self;

	fn div(self, rhs: Self) -> Self
	{
		// Reinterpret the two values as 64-bit numbers
		let mut numerator = ((self.i as u64) << 32) | self.d as u64;
		let mut denominator = ((rhs.i as u64) << 32) | rhs.d as u64;

		// If we're dividing 0, fast exit
		if numerator == 0 {
			return Self::from_positive(0);
		}

		// Otherwise compute the integer portion of the quotient
		let q_i = (numerator / denominator) as u32;
		// Adjust the numerator based on how much fractionally remains after that
		numerator -= q_i as u64 * denominator;
		// Prepare some tracking to calculate by successive aproximation the decimal portion of the quotient
		let mut q_d = 0u32;
		for bit in 0..32 {
			// If we're out of bits to consume, we're done
			if numerator == 0 || denominator == 0 {
				// Adjust the position of the value in the decimal quotient
				q_d = q_d.unbounded_shl(32 - bit);
				break;
			}
			// Otherwise shift the quotient decimal portion up and see if we've a bit to shift in
			q_d <<= 1;
			if numerator >= denominator {
				numerator -= denominator;
				q_d |= 1;
			}
			// divide the denominator by 2 for the next cycle
			denominator >>= 1;
		}

		Self {
			i: q_i,
			d: q_d << 1,
			is_negative: self.is_negative ^ rhs.is_negative,
		}
	}
}

impl Div<u32> for Fixed32d32
{
	type Output = Self;

	fn div(self, rhs: u32) -> Self
	{
		self / Self::from_positive(rhs)
	}
}

impl From<Fixed32d32> for u32
{
	fn from(value: Fixed32d32) -> Self
	{
		value.i + (value.d >> 31)
	}
}

impl From<Fixed32d32> for i32
{
	fn from(value: Fixed32d32) -> Self
	{
		let value_unsigned = u32::from(value);
		if value.is_negative {
			-(value_unsigned as i32)
		} else {
			value_unsigned as i32
		}
	}
}

#[cfg(test)]
mod tests
{
	include!("tests/fixed_point.rs");
}
