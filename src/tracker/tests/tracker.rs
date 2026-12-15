// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::io;

use super::{LoaderError, MixerError};

#[test]
fn loader_error()
{
	let error = LoaderError::from(io::Error::new(io::ErrorKind::UnexpectedEof, "EOF"));
	assert_eq!(error.to_string(), "I/O error: EOF");
	#[allow(invalid_from_utf8)]
	let error = str::from_utf8(&[0xe0]).unwrap_err();
	assert_eq!(
		LoaderError::from(error).to_string(),
		"String conversion error: incomplete utf-8 byte sequence from index 0"
	);
}

#[test]
fn mixer_error()
{
	assert_eq!(MixerError::EndOfFile.to_string(), "End of module file reached");
	assert_eq!(
		MixerError::InsufficientBufferSpace.to_string(),
		"Insufficient space in provided buffer"
	);
}
