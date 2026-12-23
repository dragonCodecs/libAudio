// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use core::slice;
use std::ffi::{CStr, OsStr, c_char, c_void};
use std::fs::File;
#[cfg(not(target_family = "windows"))]
use std::os::fd::{FromRawFd, IntoRawFd};
#[cfg(target_family = "windows")]
use std::os::windows::io::{FromRawHandle, IntoRawHandle, RawHandle};
use std::ptr::{NonNull, null_mut};

use crate::formats::it::ImpulseTracker;
use crate::formats::protracker::Protracker;
use crate::formats::s3m::ScreamTracker3;
use crate::formats::sndh::{self, Sndh};
use crate::formats::stm::ScreamTracker;
use crate::formats::wav::{self, Wav};
use crate::{FileInfo, console, tracker};

#[repr(C)]
pub struct Slice<T>
{
	ptr: *const T,
	len: usize,
}

#[repr(C)]
pub struct MutSlice<T>
where
	T: Sized + Copy,
{
	ptr: *mut T,
	len: usize,
}

impl<T> Slice<T>
{
	pub fn from_slice(data: &[T]) -> Self
	{
		Self {
			ptr: data.as_ptr(),
			len: data.len(),
		}
	}

	pub fn as_slice(&self) -> &[T]
	{
		unsafe { slice::from_raw_parts(self.ptr, self.len) }
	}
}

impl<T> MutSlice<T>
where
	T: Sized + Copy,
{
	pub fn from_mut_slice(data: &mut [T]) -> Self
	{
		Self {
			ptr: data.as_mut_ptr(),
			len: data.len(),
		}
	}

	pub fn as_mut_slice(&mut self) -> &mut [T]
	{
		unsafe { slice::from_raw_parts_mut(self.ptr, self.len) }
	}
}

// Using a [`FileInfo`] pointer, extract the total run time (in seconds) of a tune
/// # Safety
/// As long as the pointer given is from one of the *_file_info calls, this is safe
#[unsafe(no_mangle)]
pub unsafe fn file_info_total_time(file_info: *mut FileInfo) -> u64
{
	let file_info = unsafe { NonNull::new_unchecked(file_info).as_ref() };
	file_info.total_time
}

// Using a [`FileInfo`] pointer, extract the bits per sample for a tune
/// # Safety
/// As long as the pointer given is from one of the *_file_info calls, this is safe
#[unsafe(no_mangle)]
pub unsafe fn file_info_bits_per_sample(file_info: *mut FileInfo) -> u8
{
	let file_info = unsafe { NonNull::new_unchecked(file_info).as_ref() };
	file_info.bits_per_sample
}

// Using a [`FileInfo`] pointer, extract the sample rate for a tune
/// # Safety
/// As long as the pointer given is from one of the *_file_info calls, this is safe
#[unsafe(no_mangle)]
pub unsafe fn file_info_sample_rate(file_info: *mut FileInfo) -> u32
{
	let file_info = unsafe { NonNull::new_unchecked(file_info).as_ref() };
	file_info.sample_rate
}

// Using a [`FileInfo`] pointer, extract the channel count for a tune
/// # Safety
/// As long as the pointer given is from one of the *_file_info calls, this is safe
#[unsafe(no_mangle)]
pub unsafe fn file_info_channels(file_info: *mut FileInfo) -> u8
{
	let file_info = unsafe { NonNull::new_unchecked(file_info).as_ref() };
	file_info.channels
}

// Using a [`FileInfo`] pointer, extract the title of the tune
/// # Safety
/// As long as the pointer given is from one of the *_file_info calls, this is safe
#[unsafe(no_mangle)]
pub unsafe fn file_info_title(file_info: *mut FileInfo) -> Slice<u8>
{
	let file_info = unsafe { NonNull::new_unchecked(file_info).as_ref() };
	Slice::from_slice(file_info.title.as_bytes())
}

// Using a [`FileInfo`] pointer, extract the artist for the tune
/// # Safety
/// As long as the pointer given is from one of the *_file_info calls, this is safe
#[unsafe(no_mangle)]
pub unsafe fn file_info_artist(file_info: *mut FileInfo) -> Slice<u8>
{
	let file_info = unsafe { NonNull::new_unchecked(file_info).as_ref() };
	Slice::from_slice(file_info.artist.as_bytes())
}

// Using a [`FileInfo`] pointer, extract the album name for the tune
/// # Safety
/// As long as the pointer given is from one of the *_file_info calls, this is safe
#[unsafe(no_mangle)]
pub unsafe fn file_info_album(file_info: *mut FileInfo) -> Slice<u8>
{
	let file_info = unsafe { NonNull::new_unchecked(file_info).as_ref() };
	Slice::from_slice(file_info.album.as_bytes())
}

// Allocate a new [`ImpulseTracker`] module loader and "leak" that pointer into C++ land
/// # Safety
/// As long as the file_name pointer given represents a valid OS-native file name, this is safe
#[unsafe(no_mangle)]
pub unsafe fn it_open_read<'a>(file_name: *const c_char) -> *mut ImpulseTracker<'a>
{
	let file_name = unsafe { CStr::from_ptr(file_name) };
	let file_name = unsafe { OsStr::from_encoded_bytes_unchecked(file_name.to_bytes()) };
	match ImpulseTracker::open_read(file_name) {
		Ok(it) => {
			let it = Box::new(it);
			Box::into_raw(it)
		},
		Err(error) => {
			console::error!("Failed to load IT file");
			console::error!("{error}");
			null_mut()
		},
	}
}

/// Consume the pointer for a [`ImpulseTracker`] allocated with `it_open_read` and deallocate it cleanly
/// # Safety
/// As long as the pointer given is from `it_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn it_drop(it: *mut ImpulseTracker<'_>)
{
	if !it.is_null() {
		let it = unsafe { Box::from_raw(it) };
		drop(it);
	}
}

/// Using the pointer from `it_open_read`, extract the associated file info
/// # Safety
/// As long as the pointer given is from `it_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn it_file_info(it: *mut ImpulseTracker<'_>) -> *const FileInfo
{
	let it = unsafe { NonNull::new_unchecked(it).as_ref() };
	it.file_info()
}

/// Using the pointer from `it_open_read`, extract the associated playback buffer slice
/// # Safety
/// As long as the pointer given is from `it_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn it_playback_buffer(it: *mut ImpulseTracker<'_>) -> Slice<u8>
{
	let it = unsafe { NonNull::new_unchecked(it).as_ref() };
	Slice::from_slice(it.playback_buffer())
}

/// Using the pointer from `it_open_read`, fill the provided buffer with data for playback
/// # Safety
/// As long as the pointer given is from `it_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn it_fill_buffer(it: *mut ImpulseTracker<'_>, buffer_ptr: *mut c_void, length: usize) -> i64
{
	let it = unsafe { NonNull::new_unchecked(it).as_mut() };
	match it.fill_buffer(unsafe { slice::from_raw_parts_mut(buffer_ptr as *mut u8, length) }) {
		Ok(filled) => filled as i64,
		Err(error) => match error {
			tracker::MixerError::EndOfFile => -1,
			_ => {
				console::error!("{error}");
				-3
			},
		},
	}
}

// Allocate a new [`Protracker`] module loader and "leak" that pointer into C++ land
/// # Safety
/// As long as the file_name pointer given represents a valid OS-native file name, this is safe
#[unsafe(no_mangle)]
pub unsafe fn mod_open_read<'a>(file_name: *const c_char) -> *mut Protracker<'a>
{
	let file_name = unsafe { CStr::from_ptr(file_name) };
	let file_name = unsafe { OsStr::from_encoded_bytes_unchecked(file_name.to_bytes()) };
	match Protracker::open_read(file_name) {
		Ok(protracker) => {
			let protracker = Box::new(protracker);
			Box::into_raw(protracker)
		},
		Err(error) => {
			console::error!("Failed to load MOD file");
			console::error!("{error}");
			null_mut()
		},
	}
}

/// Consume the pointer for a [`Protracker`] allocated with `mod_open_read` and deallocate it cleanly
/// # Safety
/// As long as the pointer given is from `mod_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn mod_drop(protracker: *mut Protracker<'_>)
{
	if !protracker.is_null() {
		let protracker = unsafe { Box::from_raw(protracker) };
		drop(protracker);
	}
}

/// Using the pointer from `mod_open_read`, extract the associated file info
/// # Safety
/// As long as the pointer given is from `mod_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn mod_file_info(protracker: *mut Protracker<'_>) -> *const FileInfo
{
	let protracker = unsafe { NonNull::new_unchecked(protracker).as_ref() };
	protracker.file_info()
}

/// Using the pointer from `mod_open_read`, extract the associated playback buffer slice
/// # Safety
/// As long as the pointer given is from `mod_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn mod_playback_buffer(protracker: *mut Protracker<'_>) -> Slice<u8>
{
	let protracker = unsafe { NonNull::new_unchecked(protracker).as_ref() };
	Slice::from_slice(protracker.playback_buffer())
}

/// Using the pointer from `mod_open_read`, fill the provided buffer with data for playback
/// # Safety
/// As long as the pointer given is from `mod_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn mod_fill_buffer(protracker: *mut Protracker<'_>, buffer_ptr: *mut c_void, length: usize) -> i64
{
	let protracker = unsafe { NonNull::new_unchecked(protracker).as_mut() };
	match protracker.fill_buffer(unsafe { slice::from_raw_parts_mut(buffer_ptr as *mut u8, length) }) {
		Ok(filled) => filled as i64,
		Err(error) => match error {
			tracker::MixerError::EndOfFile => -1,
			_ => {
				console::error!("{error}");
				-3
			},
		},
	}
}

// Allocate a new [`ScreamTracker3`] module loader and "leak" that pointer into C++ land
/// # Safety
/// As long as the file_name pointer given represents a valid OS-native file name, this is safe
#[unsafe(no_mangle)]
pub unsafe fn s3m_open_read<'a>(file_name: *const c_char) -> *mut ScreamTracker3<'a>
{
	let file_name = unsafe { CStr::from_ptr(file_name) };
	let file_name = unsafe { OsStr::from_encoded_bytes_unchecked(file_name.to_bytes()) };
	match ScreamTracker3::open_read(file_name) {
		Ok(s3m) => {
			let s3m = Box::new(s3m);
			Box::into_raw(s3m)
		},
		Err(error) => {
			console::error!("Failed to load S3M file");
			console::error!("{error}");
			null_mut()
		},
	}
}

/// Consume the pointer for a [`ScreamTracker3`] allocated with `s3m_open_read` and deallocate it cleanly
/// # Safety
/// As long as the pointer given is from `s3m_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn s3m_drop(s3m: *mut ScreamTracker3<'_>)
{
	if s3m.is_null() {
		let s3m = unsafe { Box::from_raw(s3m) };
		drop(s3m);
	}
}

/// Using the pointer from `s3m_open_read`, extract the associated file info
/// # Safety
/// As long as the pointer given is from `s3m_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn s3m_file_info(s3m: *mut ScreamTracker3<'_>) -> *const FileInfo
{
	let s3m = unsafe { NonNull::new_unchecked(s3m).as_ref() };
	s3m.file_info()
}

/// Using the pointer from `s3m_open_read`, extract the associated playback buffer slice
/// # Safety
/// As long as the pointer given is from `s3m_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn s3m_playback_buffer(s3m: *mut ScreamTracker3<'_>) -> Slice<u8>
{
	let s3m = unsafe { NonNull::new_unchecked(s3m).as_ref() };
	Slice::from_slice(s3m.playback_buffer())
}

/// Using the pointer from `s3m_open_read`, fill the provided buffer with data for playback
/// # Safety
/// As long as the pointer given is from `s3m_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn s3m_fill_buffer(s3m: *mut ScreamTracker3<'_>, buffer_ptr: *mut c_void, length: usize) -> i64
{
	let s3m = unsafe { NonNull::new_unchecked(s3m).as_mut() };
	match s3m.fill_buffer(unsafe { slice::from_raw_parts_mut(buffer_ptr as *mut u8, length) }) {
		Ok(filled) => filled as i64,
		Err(error) => match error {
			tracker::MixerError::EndOfFile => -1,
			_ => {
				console::error!("{error}");
				-3
			},
		},
	}
}

// Allocate a new [`ScreamTracker`] module loader and "leak" that pointer into C++ land
/// # Safety
/// As long as the file_name pointer given represents a valid OS-native file name, this is safe
#[unsafe(no_mangle)]
pub unsafe fn stm_open_read<'a>(file_name: *const c_char) -> *mut ScreamTracker<'a>
{
	let file_name = unsafe { CStr::from_ptr(file_name) };
	let file_name = unsafe { OsStr::from_encoded_bytes_unchecked(file_name.to_bytes()) };
	match ScreamTracker::open_read(file_name) {
		Ok(stm) => {
			let stm = Box::new(stm);
			Box::into_raw(stm)
		},
		Err(error) => {
			console::error!("Failed to load STM file");
			console::error!("{error}");
			null_mut()
		},
	}
}

/// Consume the pointer for a [`ScreamTracker`] allocated with `stm_open_read` and deallocate it cleanly
/// # Safety
/// As long as the pointer given is from `stm_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn stm_drop(stm: *mut ScreamTracker<'_>)
{
	if !stm.is_null() {
		let stm = unsafe { Box::from_raw(stm) };
		drop(stm);
	}
}

/// Using the pointer from `stm_open_read`, extract the associated file info
/// # Safety
/// As long as the pointer given is from `stm_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn stm_file_info(stm: *mut ScreamTracker<'_>) -> *const FileInfo
{
	let stm = unsafe { NonNull::new_unchecked(stm).as_ref() };
	stm.file_info()
}

/// Using the pointer from `stm_open_read`, extract the associated playback buffer slice
/// # Safety
/// As long as the pointer given is from `stm_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn stm_playback_buffer(stm: *mut ScreamTracker<'_>) -> Slice<u8>
{
	let stm = unsafe { NonNull::new_unchecked(stm).as_ref() };
	Slice::from_slice(stm.playback_buffer())
}

/// Using the pointer from `stm_open_read`, fill the provided buffer with data for playback
/// # Safety
/// As long as the pointer given is from `stm_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn stm_fill_buffer(stm: *mut ScreamTracker<'_>, buffer_ptr: *mut c_void, length: usize) -> i64
{
	let stm = unsafe { NonNull::new_unchecked(stm).as_mut() };
	match stm.fill_buffer(unsafe { slice::from_raw_parts_mut(buffer_ptr as *mut u8, length) }) {
		Ok(filled) => filled as i64,
		Err(error) => match error {
			tracker::MixerError::EndOfFile => -1,
			_ => {
				console::error!("{error}");
				-3
			},
		},
	}
}

// Allocate a new [`Sndh`] loader and "leak" that pointer into C++ land
/// # Safety
/// As long as the file_name pointer given represents a valid OS-native file name, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_open_read<'a>(file_name: *const c_char) -> *mut Sndh<'a>
{
	let file_name = unsafe { CStr::from_ptr(file_name) };
	let file_name = unsafe { OsStr::from_encoded_bytes_unchecked(file_name.to_bytes()) };
	match Sndh::open_read(file_name) {
		Ok(sndh) => {
			let sndh = Box::new(sndh);
			Box::into_raw(sndh)
		},
		Err(error) => {
			console::error!("Failed to load SNDH file");
			console::error!("{error}");
			null_mut()
		},
	}
}

/// Consume the pointer for a [`Sndh`] allocated with `sndh_open_read` and deallocate it cleanly
/// # Safety
/// As long as the pointer given is from `sndh_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_drop(sndh: *mut Sndh<'_>)
{
	if !sndh.is_null() {
		let sndh = unsafe { Box::from_raw(sndh) };
		drop(sndh);
	}
}

/// Using the pointer from `sndh_open_read`, extract the associated file info
/// # Safety
/// As long as the pointer given is from `sndh_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_file_info(sndh: *mut Sndh<'_>) -> *const FileInfo
{
	let sndh = unsafe { NonNull::new_unchecked(sndh).as_ref() };
	sndh.file_info()
}

/// Using the pointer from `sndh_open_read`, extract the associated playback buffer slice
/// # Safety
/// As long as the pointer given is from `sndh_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_playback_buffer(sndh: *mut Sndh<'_>) -> Slice<u8>
{
	let sndh = unsafe { NonNull::new_unchecked(sndh).as_ref() };
	Slice::from_slice(sndh.playback_buffer())
}

/// Using the pointer from `sndh_open_read`, fill the provided buffer with data for playback
/// # Safety
/// As long as the pointer given is from `sndh_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_fill_buffer(sndh: *mut Sndh<'_>, buffer_ptr: *mut c_void, length: usize) -> i64
{
	let sndh = unsafe { NonNull::new_unchecked(sndh).as_mut() };
	match sndh.fill_buffer(unsafe { slice::from_raw_parts_mut(buffer_ptr as *mut u8, length) }) {
		Ok(filled) => filled as i64,
		Err(error) => match error {
			sndh::Error::EndOfFile => -1,
			sndh::Error::EmulationFailure => -2,
			_ => {
				console::error!("{error}");
				-3
			},
		},
	}
}

// Allocate a new [`Wav`] loader and "leak" that pointer into C++ land
/// # Safety
/// As long as the file_name pointer given represents a valid OS-native file name, this is safe
#[unsafe(no_mangle)]
pub unsafe fn wav_open_read(file_name: *const c_char) -> *mut Wav
{
	let file_name = unsafe { CStr::from_ptr(file_name) };
	let file_name = unsafe { OsStr::from_encoded_bytes_unchecked(file_name.to_bytes()) };
	match Wav::open_read(file_name) {
		Ok(wav) => {
			let wav = Box::new(wav);
			Box::into_raw(wav)
		},
		Err(error) => {
			console::error!("Failed to load WAV file");
			console::error!("{error}");
			null_mut()
		},
	}
}

/// Consume the pointer for a [`Wav`] allocated with `wav_open_read` and deallocate it cleanly
/// # Safety
/// As long as the pointer given is from `wav_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn wav_drop(wav: *mut Wav)
{
	if !wav.is_null() {
		let wav = unsafe { Box::from_raw(wav) };
		drop(wav);
	}
}

/// Using the pointer from `wav_open_read`, extract the associated file info
/// # Safety
/// As long as the pointer given is from `wav_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn wav_file_info(wav: *mut Wav) -> *const FileInfo
{
	let wav = unsafe { NonNull::new_unchecked(wav).as_ref() };
	wav.file_info()
}

/// Using the pointer from `wav_open_read`, extract the associated playback buffer slice
/// # Safety
/// As long as the pointer given is from `wav_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn wav_playback_buffer(wav: *mut Wav) -> Slice<u8>
{
	let wav = unsafe { NonNull::new_unchecked(wav).as_ref() };
	Slice::from_slice(wav.playback_buffer())
}

/// Using the pointer from `wav_open_read`, fill the provided buffer with data for playback
/// # Safety
/// As long as the pointer given is from `wav_open_read`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn wav_fill_buffer(wav: *mut Wav, buffer_ptr: *mut c_void, length: usize) -> i64
{
	let wav = unsafe { NonNull::new_unchecked(wav).as_mut() };
	match wav.fill_buffer(unsafe { slice::from_raw_parts_mut(buffer_ptr as *mut u8, length) }) {
		Ok(filled) => filled as i64,
		Err(error) => match error {
			wav::Error::EndOfFile => -1,
			_ => {
				console::error!("{error}");
				-3
			},
		},
	}
}

/// With a file descriptor from C++ land, determine if a file is a valid SNDH file
#[unsafe(no_mangle)]
pub fn is_sndh(fd: i32) -> bool
{
	#[cfg(target_family = "windows")]
	let mut file = {
		let handle = unsafe { _get_osfhandle(fd) as RawHandle };
		unsafe { File::from_raw_handle(handle) }
	};
	#[cfg(not(target_family = "windows"))]
	let mut file = unsafe { File::from_raw_fd(fd) };
	let result = Sndh::is_sndh(&mut file);
	#[cfg(target_family = "windows")]
	let _handle = file.into_raw_handle();
	#[cfg(not(target_family = "windows"))]
	let _fd = file.into_raw_fd();
	result
}

/// With a file descriptor from C++ land, determine if a file is a valid Impulse Tracker module file
#[unsafe(no_mangle)]
pub fn is_it(fd: i32) -> bool
{
	#[cfg(target_family = "windows")]
	let mut file = {
		let handle = unsafe { _get_osfhandle(fd) as RawHandle };
		unsafe { File::from_raw_handle(handle) }
	};
	#[cfg(not(target_family = "windows"))]
	let mut file = unsafe { File::from_raw_fd(fd) };
	let result = ImpulseTracker::is_it(&mut file);
	#[cfg(target_family = "windows")]
	let _handle = file.into_raw_handle();
	#[cfg(not(target_family = "windows"))]
	let _fd = file.into_raw_fd();
	result
}

/// With a file descriptor from C++ land, determine if a file is a valid Protracker MOD file
#[unsafe(no_mangle)]
pub fn is_mod(fd: i32) -> bool
{
	#[cfg(target_family = "windows")]
	let mut file = {
		let handle = unsafe { _get_osfhandle(fd) as RawHandle };
		unsafe { File::from_raw_handle(handle) }
	};
	#[cfg(not(target_family = "windows"))]
	let mut file = unsafe { File::from_raw_fd(fd) };
	let result = Protracker::is_mod(&mut file);
	#[cfg(target_family = "windows")]
	let _handle = file.into_raw_handle();
	#[cfg(not(target_family = "windows"))]
	let _fd = file.into_raw_fd();
	result
}

/// With a file descriptor from C++ land, determine if a file is a valid Scream Tracker 3 module file
#[unsafe(no_mangle)]
pub fn is_s3m(fd: i32) -> bool
{
	#[cfg(target_family = "windows")]
	let mut file = {
		let handle = unsafe { _get_osfhandle(fd) as RawHandle };
		unsafe { File::from_raw_handle(handle) }
	};
	#[cfg(not(target_family = "windows"))]
	let mut file = unsafe { File::from_raw_fd(fd) };
	let result = ScreamTracker3::is_s3m(&mut file);
	#[cfg(target_family = "windows")]
	let _handle = file.into_raw_handle();
	#[cfg(not(target_family = "windows"))]
	let _fd = file.into_raw_fd();
	result
}

/// With a file descriptor from C++ land, determine if a file is a valid Scream Tracker Module file
#[unsafe(no_mangle)]
pub fn is_stm(fd: i32) -> bool
{
	#[cfg(target_family = "windows")]
	let mut file = {
		let handle = unsafe { _get_osfhandle(fd) as RawHandle };
		unsafe { File::from_raw_handle(handle) }
	};
	#[cfg(not(target_family = "windows"))]
	let mut file = unsafe { File::from_raw_fd(fd) };
	let result = ScreamTracker::is_stm(&mut file);
	#[cfg(target_family = "windows")]
	let _handle = file.into_raw_handle();
	#[cfg(not(target_family = "windows"))]
	let _fd = file.into_raw_fd();
	result
}

/// With a file descriptor from C++ land, determine if a file is a valid WAV file
#[unsafe(no_mangle)]
pub fn is_wav(fd: i32) -> bool
{
	#[cfg(target_family = "windows")]
	let mut file = {
		let handle = unsafe { _get_osfhandle(fd) as RawHandle };
		unsafe { File::from_raw_handle(handle) }
	};
	#[cfg(not(target_family = "windows"))]
	let mut file = unsafe { File::from_raw_fd(fd) };
	let result = Wav::is_wav(&mut file);
	#[cfg(target_family = "windows")]
	let _handle = file.into_raw_handle();
	#[cfg(not(target_family = "windows"))]
	let _fd = file.into_raw_fd();
	result
}

#[cfg(target_family = "windows")]
unsafe extern "C" {
	fn _get_osfhandle(fd: i32) -> isize;
}
