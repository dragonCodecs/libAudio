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

use crate::emulator::atari_ste::AtariSTe;
use crate::formats::sndh::{self, Sndh};
use crate::sndh::ice_decrunch::SndhDecruncher;
use crate::sndh::loader::{SndhLoader, SndhMetadata, SndhTimer};
use crate::{FileInfo, console};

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
	let sndh = unsafe { Box::from_raw(sndh) };
	drop(sndh);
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

/// Allocate a new [`SndhLoader`] and "leak" that pointer into C++ land
#[cfg(not(target_family = "windows"))]
#[unsafe(no_mangle)]
pub fn sndh_loader_new(fd: i32) -> *mut SndhLoader
{
	let mut file = unsafe { File::from_raw_fd(fd) };
	let loader = SndhLoader::new(&mut file);
	let _fd = file.into_raw_fd();
	match loader {
		Ok(loader) => {
			let loader = Box::new(loader);
			Box::into_raw(loader)
		},
		Err(error) => {
			console::error!("{error}");
			null_mut()
		},
	}
}

/// Allocate a new [`SndhLoader`] and "leak" that pointer into C++ land
#[cfg(target_family = "windows")]
#[unsafe(no_mangle)]
pub fn sndh_loader_new(fd: i32) -> *mut SndhLoader
{
	let handle = unsafe { _get_osfhandle(fd) as RawHandle };
	let mut file = unsafe { File::from_raw_handle(handle) };
	let loader = SndhLoader::new(&mut file);
	let _handle = file.into_raw_handle();
	match loader {
		Ok(loader) => {
			let loader = Box::new(loader);
			Box::into_raw(loader)
		},
		Err(error) => {
			console::error!("{error}");
			null_mut()
		},
	}
}

/// Consume the pointer for a [`SndhLoader`] allocated with `sndh_loader_new`
/// and deallocate it cleanly
/// # Safety
/// As long as the pointer given is from `sndh_loader_new`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_loader_drop(loader: *mut SndhLoader)
{
	let loader = unsafe { Box::from_raw(loader) };
	drop(loader);
}

/// Using the pointer from `sndh_loader_new`, extract the associated [`SndhDecruncher`]
/// # Safety
/// As long as the pointer given is from `sndh_loader_new`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_loader_decruncher(loader: *mut SndhLoader) -> *mut SndhDecruncher
{
	let mut loader = unsafe { NonNull::new_unchecked(loader) };
	unsafe { loader.as_mut() }.decruncher_mut() as *mut SndhDecruncher
}

/// Using the pointer from `sndh_loader_new`, extract the associated [`SndhMetadata`]
/// # Safety
/// As long as the pointer given is from `sndh_loader_new`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_loader_metadata(loader: *mut SndhLoader) -> *const SndhMetadata
{
	let loader = unsafe { NonNull::new_unchecked(loader) };
	unsafe { loader.as_ref() }.metadata() as *const SndhMetadata
}

/// Using the pointer from `sndh_loader_metadata`, extract the associated song title
/// # Safety
/// As long as the pointer given is from `sndh_loader_metadata`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_metadata_title(metadata: *mut SndhMetadata) -> Slice<u8>
{
	let metadata = unsafe { NonNull::new_unchecked(metadata) };
	Slice::from_slice(unsafe { metadata.as_ref() }.title().as_bytes())
}

/// Using the pointer from `sndh_loader_metadata`, extract the associated song artist
/// # Safety
/// As long as the pointer given is from `sndh_loader_metadata`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_metadata_artist(metadata: *mut SndhMetadata) -> Slice<u8>
{
	let metadata = unsafe { NonNull::new_unchecked(metadata) };
	Slice::from_slice(unsafe { metadata.as_ref() }.artist().as_bytes())
}

/// Using the pointer from `sndh_loader_metadata`, extract the associated song ripper
/// # Safety
/// As long as the pointer given is from `sndh_loader_metadata`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_metadata_ripper(metadata: *mut SndhMetadata) -> Slice<u8>
{
	let metadata = unsafe { NonNull::new_unchecked(metadata) };
	Slice::from_slice(unsafe { metadata.as_ref() }.ripper().as_bytes())
}

/// Using the pointer from `sndh_loader_metadata`, extract the associated song converter
/// # Safety
/// As long as the pointer given is from `sndh_loader_metadata`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_metadata_converter(metadata: *mut SndhMetadata) -> Slice<u8>
{
	let metadata = unsafe { NonNull::new_unchecked(metadata) };
	Slice::from_slice(unsafe { metadata.as_ref() }.converter().as_bytes())
}

/// Using the pointer from `sndh_loader_metadata`, extract the associated song tune count
/// # Safety
/// As long as the pointer given is from `sndh_loader_metadata`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_metadata_tune_count(metadata: *mut SndhMetadata) -> u8
{
	let metadata = unsafe { NonNull::new_unchecked(metadata) };
	unsafe { metadata.as_ref() }.tune_count()
}

/// Using the pointer from `sndh_loader_metadata`, extract the associated song default tune
/// # Safety
/// As long as the pointer given is from `sndh_loader_metadata`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_metadata_default_tune(metadata: *mut SndhMetadata) -> u8
{
	let metadata = unsafe { NonNull::new_unchecked(metadata) };
	unsafe { metadata.as_ref() }.default_tune()
}

/// Using the pointer from `sndh_loader_metadata`, extract the associated song timer frequency
/// # Safety
/// As long as the pointer given is from `sndh_loader_metadata`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_metadata_timer_frequency(metadata: *mut SndhMetadata) -> u16
{
	let metadata = unsafe { NonNull::new_unchecked(metadata) };
	unsafe { metadata.as_ref() }.timer_frequency()
}

/// Using the pointer from `sndh_loader_metadata`, extract the associated song year
/// # Safety
/// As long as the pointer given is from `sndh_loader_metadata`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_metadata_year(metadata: *mut SndhMetadata) -> u32
{
	let metadata = unsafe { NonNull::new_unchecked(metadata) };
	unsafe { metadata.as_ref() }.year()
}

/// Using the pointer from `sndh_loader_metadata`, extract the associated song timer
/// # Safety
/// As long as the pointer given is from `sndh_loader_metadata`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_metadata_timer(metadata: *mut SndhMetadata) -> SndhTimer
{
	let metadata = unsafe { NonNull::new_unchecked(metadata) };
	unsafe { metadata.as_ref() }.timer()
}

/// Using the pointer from `sndh_loader_metadata`, extract the associated song tune times
/// # Safety
/// As long as the pointer given is from `sndh_loader_metadata`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_metadata_tune_times(metadata: *mut SndhMetadata) -> Slice<u16>
{
	let metadata = unsafe { NonNull::new_unchecked(metadata) };
	Slice::from_slice(unsafe { metadata.as_ref() }.tune_times())
}

/// Using the pointer from `sndh_loader_metadata`, extract the associated song frame counts
/// # Safety
/// As long as the pointer given is from `sndh_loader_metadata`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_metadata_tune_frame_counts(metadata: *mut SndhMetadata) -> Slice<u32>
{
	let metadata = unsafe { NonNull::new_unchecked(metadata) };
	Slice::from_slice(unsafe { metadata.as_ref() }.tune_frame_counts())
}

/// Using the pointer from `sndh_loader_metadata`, extract the associated song tune names count
/// # Safety
/// As long as the pointer given is from `sndh_loader_metadata`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_metadata_tune_names_count(metadata: *mut SndhMetadata) -> usize
{
	let metadata = unsafe { NonNull::new_unchecked(metadata) };
	unsafe { metadata.as_ref() }.tune_names().len()
}

/// Using the pointer from `sndh_loader_metadata`, extract the associated song tune names count
/// # Safety
/// As long as the pointer given is from `sndh_loader_metadata`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn sndh_metadata_tune_name(metadata: *mut SndhMetadata, index: usize) -> Slice<u8>
{
	let metadata = unsafe { NonNull::new_unchecked(metadata) };
	Slice::from_slice(unsafe { metadata.as_ref() }.tune_names()[index].as_bytes())
}

/// Allocate a new [`AtariSTe`] and "leak" that pointer into C++ land
#[unsafe(no_mangle)]
pub fn atari_ste_new<'a>() -> *mut AtariSTe<'a>
{
	let atari_ste = Box::new(AtariSTe::new());
	Box::into_raw(atari_ste)
}

/// Consume the pointer for a [`AtariSTe`] allocated with `atari_ste_new`
/// and deallocate it cleanly
/// # Safety
/// As long as the pointer given is from `atari_ste_new`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn atari_ste_drop(atari_ste: *mut AtariSTe)
{
	let atari_ste = unsafe { Box::from_raw(atari_ste) };
	drop(atari_ste);
}

/// Using the pointer from `atari_ste_new`, configure a timer
/// # Safety
/// As long as the pointer given is from `atari_ste_new`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn atari_ste_configure_timer(atari_ste: *mut AtariSTe, timer: SndhTimer, timer_frequency: u16)
{
	let mut atari_ste = unsafe { NonNull::new_unchecked(atari_ste) };
	unsafe { atari_ste.as_mut() }.configure_timer(timer, timer_frequency);
}

/// Using the pointer from `atari_ste_new`, copy SNDH data from the decruncher to the STe's RAM
/// # Safety
/// As long as the pointer given is from `atari_ste_new`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn atari_ste_copy_to_ram(atari_ste: *mut AtariSTe, decruncher: *mut SndhDecruncher) -> bool
{
	let mut atari_ste = unsafe { NonNull::new_unchecked(atari_ste) };
	let mut decruncher = unsafe { NonNull::new_unchecked(decruncher) };
	match unsafe { atari_ste.as_mut() }.copy_to_ram(unsafe { decruncher.as_mut() }) {
		Ok(()) => true,
		Err(error) => {
			console::error!("{error}");
			false
		},
	}
}

/// Using the pointer from `atari_ste_new`, init a SNDH's replayer
/// # Safety
/// As long as the pointer given is from `atari_ste_new`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn atari_ste_init(atari_ste: *mut AtariSTe, subtune: u16) -> bool
{
	let mut atari_ste = unsafe { NonNull::new_unchecked(atari_ste) };
	unsafe { atari_ste.as_mut() }.init(subtune)
}

/// Using the pointer from `atari_ste_new`, exit a SNDH's replayer
/// # Safety
/// As long as the pointer given is from `atari_ste_new`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn atari_ste_exit(atari_ste: *mut AtariSTe) -> bool
{
	let mut atari_ste = unsafe { NonNull::new_unchecked(atari_ste) };
	unsafe { atari_ste.as_mut() }.exit()
}

/// Using the pointer from `atari_ste_new`, advance the machine clock
/// # Safety
/// As long as the pointer given is from `atari_ste_new`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn atari_ste_advance_clock(atari_ste: *mut AtariSTe) -> bool
{
	let mut atari_ste = unsafe { NonNull::new_unchecked(atari_ste) };
	unsafe { atari_ste.as_mut() }.advance_clock()
}

/// Using the pointer from `atari_ste_new`, check if a new sample is ready
/// # Safety
/// As long as the pointer given is from `atari_ste_new`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn atari_ste_sample_ready(atari_ste: *mut AtariSTe) -> bool
{
	let atari_ste = unsafe { NonNull::new_unchecked(atari_ste) };
	unsafe { atari_ste.as_ref() }.sample_ready()
}

/// Using the pointer from `atari_ste_new`, cread a sample from the machine
/// # Safety
/// As long as the pointer given is from `atari_ste_new`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn atari_ste_read_sample(atari_ste: *mut AtariSTe) -> i16
{
	let mut atari_ste = unsafe { NonNull::new_unchecked(atari_ste) };
	unsafe { atari_ste.as_mut() }.read_sample()
}

/// Using the pointer from `atari_ste_new`, display the machine's CPU state
/// # Safety
/// As long as the pointer given is from `atari_ste_new`, this is safe
#[unsafe(no_mangle)]
pub unsafe fn atari_ste_display_cpu_state(atari_ste: *mut AtariSTe)
{
	let atari_ste = unsafe { NonNull::new_unchecked(atari_ste) };
	unsafe { atari_ste.as_ref() }.display_cpu_state();
}

#[cfg(target_family = "windows")]
unsafe extern "C" {
	fn _get_osfhandle(fd: i32) -> isize;
}
