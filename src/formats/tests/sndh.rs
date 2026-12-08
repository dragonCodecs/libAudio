// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::io;

use super::Error;
use crate::sndh::{ice_decrunch, loader};

#[test]
fn error_display()
{
	let error = Error::from(io::Error::new(io::ErrorKind::UnexpectedEof, "EOF"));
	assert_eq!(error.to_string(), "I/O error: EOF");
	assert_eq!(
		Error::Loader(loader::Error::InvalidSNDH).to_string(),
		"Loader error: Error loading SNDH file\nInvalid SNDH header"
	);
	assert_eq!(
		Error::Decruncher(ice_decrunch::Error::InvalidPackIceHeader).to_string(),
		"Decruncher error: Error while decrunching file - appears to be Pack Ice'd, but invalid header"
	);
	assert_eq!(Error::InvalidSNDH.to_string(), "Invalid SNDH file");
	assert_eq!(Error::InitFailure.to_string(), "Initialisation failed");
	assert_eq!(Error::EmulationFailure.to_string(), "Emulation failure while playing SNDH file");
	assert_eq!(Error::EndOfFile.to_string(), "End of SNDH file reached");
}
