// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use std::fmt::{self, Display};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::mem::MaybeUninit;
use std::path::PathBuf;
use std::ptr::slice_from_raw_parts_mut;
use std::rc::Rc;
use std::slice;

use crate::FileInfo;
use crate::tracker::dos_charset::DOS_CHARSET;
use crate::tracker::{
	Command, DecoderContext, Envelope, EnvelopeFlags, EnvelopeKind, EnvelopeNode, Header, HeaderFlags, Instrument,
	InstrumentNew, InstrumentOld, LoaderError, MixerError, ModuleFile, ModuleLoader, ModuleType, NewNoteAction,
	Pattern, Sample, SampleAllocation, SampleFlags, SampleNative,
};

pub struct ImpulseTracker<'a>
{
	decoder_ctx: Box<DecoderContext<'a>>,
}

#[cfg_attr(test, derive(Debug))]
pub enum Error
{
	Io(io::Error),
	Module(LoaderError),
	InvalidIT,
}

trait SampleData: Sized
{
	fn read_packed_sample(
		file: &mut File,
		sample_data: &mut [Self],
		uses_delta_compression: bool,
	) -> Result<(), LoaderError>;
	fn convert_from_le(&mut self);
	fn convert_from_unsigned(&mut self);
	fn stereo_interleave(samples: &[Self]) -> Box<[u8]>;
}

const IT_HEADER_MAGIC: [u8; 4] = *b"IMPM";
const IT_INSTRUMENT_MAGIC: [u8; 4] = *b"IMPI";
const IT_SAMPLE_MAGIC: [u8; 4] = *b"IMPS";

impl ImpulseTracker<'_>
{
	pub fn open_read<P>(file_name: P) -> Result<Self, Error>
	where
		P: Into<PathBuf>,
	{
		// Try to open the requested file, and validate it as a valid Scream Tracker Module
		let mut file = File::open(file_name.into())?;
		if !Self::is_it(&mut file) {
			return Err(Error::InvalidIT);
		}
		// Create the decoding context from the file contents
		let ctx = Box::new(DecoderContext::new_for::<ImpulseTracker>(file)?);
		Ok(Self {
			decoder_ctx: ctx,
		})
	}

	pub fn is_it(file: &mut File) -> bool
	{
		// The first bytes in the file should be the magic number if it is an Impulse Tracker module
		let mut it_magic = [0; 4];
		if file.read_exact(&mut it_magic).is_ok() &&
			let Ok(position) = file.seek(SeekFrom::Start(0)) &&
			position == 0
		{
			it_magic == IT_HEADER_MAGIC
		} else {
			false
		}
	}

	pub fn file_info(&self) -> &FileInfo
	{
		self.decoder_ctx.file_info()
	}

	pub fn fill_buffer(&mut self, buffer: &mut [u8]) -> Result<usize, MixerError>
	{
		self.decoder_ctx.fill_buffer(buffer)
	}

	pub fn playback_buffer(&self) -> &[u8]
	{
		self.decoder_ctx.playback_buffer()
	}

	// Loads an old format instrument
	fn load_instrument_old<'a>(file: &mut File, data_index: usize) -> Result<Rc<dyn Instrument + 'a>, LoaderError>
	{
		// Read the DOS filename for this instrument
		let mut file_name = [0; 12];
		file.read_exact(&mut file_name)?;
		let end_index = file_name.iter().position(|&chr| chr == 0).unwrap_or(file_name.len());
		let file_name = str::from_utf8(&file_name[0..end_index])?;
		// The next byte should be a constant (0)
		let mut magic = [0];
		file.read_exact(&mut magic)?;
		// Now read out the instrument flags and loop information
		let mut raw_flags = [0];
		file.read_exact(&mut raw_flags)?;
		let raw_flags = raw_flags[0];
		let mut loop_begin = [0];
		file.read_exact(&mut loop_begin)?;
		let mut loop_end = [0];
		file.read_exact(&mut loop_end)?;
		let mut sustain_loop_begin = [0];
		file.read_exact(&mut sustain_loop_begin)?;
		let mut sustain_loop_end = [0];
		file.read_exact(&mut sustain_loop_end)?;
		// Read a couple bytes we don't care about next
		let mut dont_care = [0; 2];
		file.read_exact(&mut dont_care)?;
		// Next comes the fade out parameter
		let mut fade_out = [0; 2];
		file.read_exact(&mut fade_out)?;
		let fade_out = u16::from_le_bytes(fade_out);
		// Then the new note action and duplicate note check data
		let mut nna = [0];
		file.read_exact(&mut nna)?;
		let mut dnc = [0];
		file.read_exact(&mut dnc)?;
		// Next comes the tracker version used to write this instrument
		let mut tracker_version = [0; 2];
		file.read_exact(&mut tracker_version)?;
		let tracker_version = u16::from_le_bytes(tracker_version);
		// Then how many samples are associated with this instrument
		let mut sample_count = [0];
		file.read_exact(&mut sample_count)?;
		// Then we get an alignment byte followed by the instrument's name
		let mut dont_care = [0];
		file.read_exact(&mut dont_care)?;
		let mut name = [0; 26];
		file.read_exact(&mut name)?;
		let end_index = name.iter().position(|&chr| chr == 0).unwrap_or(name.len());
		// Map the name from a DOS charset name into a string
		let name = name[0..end_index]
			.iter()
			.map(|&chr| DOS_CHARSET[chr as usize])
			.collect();
		// Finally, there are then 6 don't care bytes, and the mapping table
		let mut dont_care = [0; 6];
		file.read_exact(&mut dont_care)?;
		let mut sample_mapping = [0; 240];
		file.read_exact(&mut sample_mapping)?;

		// Validate what's been read is sane and okay
		if magic[0] != 0 || nna[0] > 3 || dnc[0] > 1 {
			return Err(LoaderError::InvalidFile);
		}

		// Map the instrument flags to our internal representation
		let mut flags = EnvelopeFlags::none();
		if (raw_flags & (1 << 0)) != 0 {
			flags |= EnvelopeFlags::Enabled;
		}
		if (raw_flags & (1 << 1)) != 0 {
			flags |= EnvelopeFlags::Loop;
		}
		if (raw_flags & (1 << 2)) != 0 {
			flags |= EnvelopeFlags::SustainLoop;
		}

		Ok(Rc::new(InstrumentOld {
			data_index,
			file_name: file_name.to_owned(),
			fade_out,
			new_note_action: decode_new_note_action(nna[0]),
			dnc: dnc[0],
			tracker_version,
			sample_count: sample_count[0],
			name,
			sample_mapping,
			envelope: Envelope::read_old(
				file,
				flags,
				loop_begin[0],
				loop_end[0],
				sustain_loop_begin[0],
				sustain_loop_end[0],
			)?,
		}))
	}

	// Loads a new format instrument
	fn load_instrument_new<'a>(file: &mut File, data_index: usize) -> Result<Rc<dyn Instrument + 'a>, LoaderError>
	{
		// Read the DOS filename for this instrument
		let mut file_name = [0; 12];
		file.read_exact(&mut file_name)?;
		let end_index = file_name.iter().position(|&chr| chr == 0).unwrap_or(file_name.len());
		let file_name = str::from_utf8(&file_name[0..end_index])?;
		// The next byte should be a constant (0)
		let mut magic = [0];
		file.read_exact(&mut magic)?;
		// We now have the New Note Action
		let mut nna = [0];
		file.read_exact(&mut nna)?;
		// Next comes the duplicate check type and action
		let mut dct = [0];
		file.read_exact(&mut dct)?;
		let mut dca = [0];
		file.read_exact(&mut dca)?;
		// Next comes the fade out parameter
		let mut fade_out = [0; 2];
		file.read_exact(&mut fade_out)?;
		// Scale it so it's between 0 and 1024, isntead of 0 and 128
		let fade_out = u16::from_le_bytes(fade_out) << 6;
		// Followed by pitch-pan parameters - seperation and center note
		let mut pps = [0];
		file.read_exact(&mut pps)?;
		let mut ppc = [0];
		file.read_exact(&mut ppc)?;
		// Next is instrument volume and default panning
		let mut volume = [0];
		file.read_exact(&mut volume)?;
		let mut panning = [0];
		file.read_exact(&mut panning)?;
		// And the random variation factors for those
		let mut random_volume = [0];
		file.read_exact(&mut random_volume)?;
		let mut random_panning = [0];
		file.read_exact(&mut random_panning)?;
		// Next comes the tracker version used to write this instrument
		let mut tracker_version = [0; 2];
		file.read_exact(&mut tracker_version)?;
		let tracker_version = u16::from_le_bytes(tracker_version);
		// Then how many samples are associated with this instrument
		let mut sample_count = [0];
		file.read_exact(&mut sample_count)?;
		// Then we get an alignment byte followed by the instrument's name
		let mut dont_care = [0];
		file.read_exact(&mut dont_care)?;
		let mut name = [0; 26];
		file.read_exact(&mut name)?;
		let end_index = name.iter().position(|&chr| chr == 0).unwrap_or(name.len());
		// Map the name from a DOS charset name into a string
		let name = name[0..end_index]
			.iter()
			.map(|&chr| DOS_CHARSET[chr as usize])
			.collect();
		// Finally, there are then 6 don't care bytes, and the mapping table
		let mut dont_care = [0; 6];
		file.read_exact(&mut dont_care)?;
		let mut sample_mapping = [0; 240];
		file.read_exact(&mut sample_mapping)?;

		// Validate what's been read is sane and okay
		if magic[0] != 0 || nna[0] > 3 || dct[0] > 3 || dca[0] > 2 || volume[0] > 128 {
			return Err(LoaderError::InvalidFile);
		}

		// Now try reading the 3 envelopes that follow
		let envelopes = [
			Envelope::read_new(file, EnvelopeKind::Volume)?,
			Envelope::read_new(file, EnvelopeKind::Panning)?,
			Envelope::read_new(file, EnvelopeKind::Pitch)?,
		];

		Ok(Rc::new(InstrumentNew {
			data_index,
			file_name: file_name.to_owned(),
			new_note_action: decode_new_note_action(nna[0]),
			dct: dct[0],
			dca: dca[0],
			fade_out,
			pps: pps[0],
			ppc: ppc[0],
			volume: volume[0].clamp(0, 128),
			panning: panning[0],
			random_volume: random_volume[0],
			random_panning: random_panning[0],
			tracker_version,
			sample_count: sample_count[0],
			name,
			sample_mapping,
			envelopes,
		}))
	}

	fn read_sample_data<T>(
		file: &mut File,
		header: &Header,
		sample: &Rc<dyn Sample>,
	) -> Result<SampleAllocation, LoaderError>
	where
		T: SampleData,
	{
		// Compute the length in T's of the sample
		let length = sample.length() << sample.is_stereo() as usize;
		// If there's no sample associated with this Sample header, or it's 0 length, return a missing sample
		if !sample.is_present() || length == 0 {
			return Ok(None);
		}
		let packing_mode = sample.packing();
		// Seek to where the sample is in the file
		file.seek(SeekFrom::Start(sample.data_offset() as u64))?;
		// Allocate data for this sample and read it in
		let mut sample_data = unsafe { Box::new_zeroed_slice(length * size_of::<T>()).assume_init() };
		// If this sample is packed, we have to unpack it
		if sample.is_compressed() {
			// Get a slice to the data in the target format
			let pcm_data = unsafe { slice::from_raw_parts_mut(sample_data.as_mut_ptr() as *mut T, length) };
			// If it's from Impulse Tracker 2.15 or newer, and packing bit 2 is set, delta compression is in use
			let uses_delta_compression = header.format_version > 0x0214 && (packing_mode & (1 << 2)) != 0;
			let length = sample.length();
			// Decompress the samples and unpack them
			T::read_packed_sample(file, &mut pcm_data[0..length], uses_delta_compression)?;
			if sample.is_stereo() {
				// If this is stereo we have to do that again to get the other half of the samples
				T::read_packed_sample(file, &mut pcm_data[length..length * 2], uses_delta_compression)?;
			}
		// Otherwise, simpler route
		} else {
			maximal_read_from(file, &mut sample_data)?;
		}
		let pcm_data = unsafe { slice::from_raw_parts_mut(sample_data.as_mut_ptr() as *mut T, length) };
		// Endian convert the samples as they're stored LE on disk
		for sample in pcm_data.iter_mut() {
			sample.convert_from_le();
		}
		// If the samples are unsigned, make them signed
		if (packing_mode & (1 << 0)) == 0 {
			for sample in pcm_data.iter_mut() {
				sample.convert_from_unsigned();
			}
		}
		// Finally, if the sample is stereo, re-interleave the samples into left-right alternating format
		if sample.is_stereo() {
			sample_data = T::stereo_interleave(pcm_data);
		}
		Ok(Some(sample_data.into()))
	}

	fn bitstream_read(
		file: &mut File,
		scratch_pad: &mut [u8; 1],
		scratch_bits: &mut u8,
		bits: usize,
	) -> Result<u32, LoaderError>
	{
		// If we've been asked to read more than 0 bits, actually do so
		if bits > 0 {
			// Set up storage for the result, and loop for the number of bits requested
			let mut data = 0;
			for bit in 0..bits {
				// If we've exhausted our scratch pad, read some more data
				if *scratch_bits == 0 {
					file.read_exact(scratch_pad)?;
					*scratch_bits = 8;
				}
				// Extract out the next bit and shift it into place
				data |= ((scratch_pad[0] & 1) as u32) << bit;
				// Update the scratch tracking
				scratch_pad[0] >>= 1;
				*scratch_bits -= 1;
			}
			Ok(data)
		} else {
			Ok(0)
		}
	}
}

fn decode_new_note_action(action: u8) -> NewNoteAction
{
	match action {
		0 => NewNoteAction::NoteCut,
		1 => NewNoteAction::Continue,
		2 => NewNoteAction::NoteOff,
		3 => NewNoteAction::NoteFade,
		_ => panic!("Invalid new note action in instrument"),
	}
}

fn maximal_read_from<R: Read + ?Sized>(this: &mut R, mut buf: &mut [u8]) -> Result<(), io::Error>
{
	while !buf.is_empty() {
		match this.read(buf) {
			Ok(0) => break,
			Ok(n) => {
				buf = &mut buf[n..];
			},
			Err(ref error) if error.kind() == io::ErrorKind::Interrupted => {},
			Err(error) => return Err(error),
		}
	}
	Ok(())
}

impl ModuleLoader for ImpulseTracker<'_>
{
	fn load_file<'a>(file: &mut File) -> Result<ModuleFile<'a>, LoaderError>
	{
		// Load the file's header
		let mut header = Self::load_header(file)?;
		// If there are instruments, then get loading those using the offsets from the header and fill them out into a
		// new Box
		let instruments = if header.instrument_count != 0 {
			let instrument_offsets = header.instrument_offsets.as_ref().unwrap();
			let mut instruments = Box::new_uninit_slice(header.instrument_count as usize);

			for (index, sample) in instruments.iter_mut().enumerate() {
				file.seek(SeekFrom::Start(instrument_offsets[index] as u64))?;
				*sample = MaybeUninit::new(Self::load_instrument(file, &header, index)?);
			}
			unsafe { instruments.assume_init() }
		} else {
			Box::default()
		};
		// Load the samples in using the offsets from the header and fill them out into a new Box
		let sample_offsets = header.sample_offsets.as_ref().unwrap();
		let mut samples = Box::new_uninit_slice(header.sample_count as usize);
		for (index, sample) in samples.iter_mut().enumerate() {
			file.seek(SeekFrom::Start(sample_offsets[index] as u64))?;
			*sample = MaybeUninit::new(Self::load_sample(file, index)?);
		}
		let samples = unsafe { samples.assume_init() };

		// Calculate the actual number of channels in use and decode the panning data
		header.channels = 64;
		let panning = header.panning.as_mut().unwrap();
		for index in 0..64 {
			header.pan_surround[index] = false;
			// If the channel is switched off, mark this the last channel
			if panning[index] > 128 {
				header.channels = index as u8;
				break;
			// Otherwise if it's a normal panning value, scale it to our internal representation
			} else if panning[index] <= 64 {
				panning[index] <<= 2;
			// If it's the special marker value for surround sound, decode that
			} else if panning[index] == 100 {
				panning[index] = 128;
				header.pan_surround[index] = true;
			// Everything else marks this a bad value
			} else {
				return Err(LoaderError::InvalidFile);
			}
		}

		// Load the patterns in using the offsets from the header and fill them out into a new Box
		let pattern_offsets = header.pattern_offsets.as_ref().unwrap();
		let mut patterns = Box::new_uninit_slice(header.pattern_count as usize);
		for (index, pattern) in patterns.iter_mut().enumerate() {
			// If the pattern offset's not valid, translate it to a missing pattern
			if pattern_offsets[index] == 0 {
				*pattern = MaybeUninit::new(None);
			} else {
				file.seek(SeekFrom::Start(pattern_offsets[index] as u64))?;
				*pattern = MaybeUninit::new(Self::load_pattern(file, header.channels)?);
			}
		}
		let patterns = unsafe { patterns.assume_init() };
		// Finally load in the sample data for the samples, and set up the resulting ModuleFile
		let sample_data = Self::load_sample_data(file, &header, samples.as_ref())?;

		Ok(ModuleFile::new(
			ModuleType::It,
			header,
			samples,
			patterns,
			instruments,
			sample_data,
			8,
			61440,
		))
	}

	fn load_header(file: &mut File) -> Result<Header, LoaderError>
	{
		// Read and validate the magic number for the file
		let mut magic = [0; 4];
		file.read_exact(&mut magic)?;
		if magic != IT_HEADER_MAGIC {
			return Err(LoaderError::InvalidFile);
		}

		// Next, read out the tune name and turn it into a string
		let mut name = [0; 26];
		file.read_exact(&mut name)?;
		let end_index = name.iter().position(|&chr| chr == 0).unwrap_or(name.len());
		let name = name[0..end_index]
			.iter()
			.map(|&chr| DOS_CHARSET[chr as usize])
			.collect();
		// There are then 2 bytes we don't care about
		let mut dont_care = [0; 2];
		file.read_exact(&mut dont_care)?;
		// Read out the counts for the number of orders, instruments, samples and patterns, converting them from LE
		let mut count = [0; 2];
		file.read_exact(&mut count)?;
		let order_count = u16::from_le_bytes(count);
		file.read_exact(&mut count)?;
		let mut instrument_count = u16::from_le_bytes(count);
		file.read_exact(&mut count)?;
		let sample_count = u16::from_le_bytes(count);
		file.read_exact(&mut count)?;
		let pattern_count = u16::from_le_bytes(count);
		// Now the file versioning data - which version of Impulse Tracker it was created with and to what format spec
		let mut version = [0; 2];
		file.read_exact(&mut version)?;
		let creation_version = u16::from_le_bytes(version);
		file.read_exact(&mut version)?;
		let format_version = u16::from_le_bytes(version);
		// Next read out the header flags and discard the "special" u16
		let mut flags = [0; 2];
		file.read_exact(&mut flags)?;
		let raw_flags = u16::from_le_bytes(flags);
		file.read_exact(&mut dont_care)?;
		// Now read out the global configs
		let mut global_volume = [0];
		file.read_exact(&mut global_volume)?;
		let mut master_volume = [0];
		file.read_exact(&mut master_volume)?;
		let mut initial_speed = [0];
		file.read_exact(&mut initial_speed)?;
		let mut initial_tempo = [0];
		file.read_exact(&mut initial_tempo)?;
		// Then panning seperation info and the pitch wheel depth we don't care about
		let mut panning_separation = [0];
		file.read_exact(&mut panning_separation)?;
		let mut dont_care = [0];
		file.read_exact(&mut dont_care)?;
		// Now comes the "message length" and its offset, along with a bunch of reserved bytes
		let mut message_length = [0; 2];
		file.read_exact(&mut message_length)?;
		let message_length = u16::from_le_bytes(message_length) as usize;
		let mut message_offset = [0; 4];
		file.read_exact(&mut message_offset)?;
		let message_offset = u32::from_le_bytes(message_offset);
		let mut dont_care = [0; 4];
		file.read_exact(&mut dont_care)?;

		// Next, read in the initial channel panning values
		let mut panning = unsafe { Box::new_zeroed_slice(64).assume_init() };
		for entry in panning.iter_mut() {
			let mut value = [0];
			file.read_exact(&mut value)?;
			let value = value[0];
			// Widen the value for our internal panning representation - the conversion proper is done
			// in the control code for reading the whole file
			*entry = value as u16;
		}
		let panning = Some(panning);

		// Followed by the channel volumes
		let mut volumes = [0; 64];
		file.read_exact(&mut volumes)?;
		// Then the orders
		let mut orders = unsafe { Box::new_zeroed_slice(order_count as usize).assume_init() };
		file.read_exact(&mut orders)?;

		// Following that come 3 lots of offsets - instruments, samples and patterns
		let mut instrument_offsets = unsafe { Box::new_zeroed_slice(instrument_count as usize).assume_init() };
		for offset in instrument_offsets.iter_mut() {
			let mut instrument_offset = [0; 4];
			file.read_exact(&mut instrument_offset)?;
			*offset = u32::from_le_bytes(instrument_offset);
		}
		let mut sample_offsets = unsafe { Box::new_zeroed_slice(sample_count as usize).assume_init() };
		for offset in sample_offsets.iter_mut() {
			let mut sample_offset = [0; 4];
			file.read_exact(&mut sample_offset)?;
			*offset = u32::from_le_bytes(sample_offset);
		}
		let mut pattern_offsets = unsafe { Box::new_zeroed_slice(pattern_count as usize).assume_init() };
		for offset in pattern_offsets.iter_mut() {
			let mut pattern_offset = [0; 4];
			file.read_exact(&mut pattern_offset)?;
			*offset = u32::from_le_bytes(pattern_offset);
		}

		// Unpack the file flags
		let mut flags = HeaderFlags::none();
		// if (raw_flags & (1 << 0)) != 0 {
		// 	flags |= HeaderFlags::Stereo;
		// }
		if (raw_flags & (1 << 2)) == 0 {
			instrument_count = 0;
		}
		if (raw_flags & (1 << 3)) != 0 {
			flags |= HeaderFlags::LinearSlides;
		} else {
			flags |= HeaderFlags::AmigaSlides;
		}
		if (raw_flags & (1 << 4)) == 0 {
			flags |= HeaderFlags::OldITEffects;
		}
		// Bit 5 determines effect G and E/F linking - not currently handled.

		// Finally, if there is a message offset, seek to it and read out the message
		let remark = if message_offset != 0 {
			// Allocate memory for the string
			let mut message = unsafe { Box::new_zeroed_slice(message_length).assume_init() };
			file.seek(SeekFrom::Start(message_offset as u64))?;
			file.read_exact(&mut message)?;
			// Convert the resulting string from DOS text to Unicode and produce the result
			message.iter().map(|&chr| DOS_CHARSET[chr as usize]).collect()
		} else {
			"".to_owned()
		};

		Ok(Header {
			name,
			remark,
			sample_count,
			instrument_count,
			pattern_count,
			// The channel count will be created by the controlling code in the file reader
			orders,
			panning,
			flags,
			creation_version,
			format_version,
			instrument_offsets: Some(instrument_offsets),
			sample_offsets: Some(sample_offsets),
			pattern_offsets: Some(pattern_offsets),

			global_volume: global_volume[0],
			initial_speed: initial_speed[0],
			initial_tempo: initial_tempo[0],
			master_volume: master_volume[0],

			panning_separation: panning_separation[0],
			volumes,

			..Header::default()
		})
	}

	fn load_instrument<'a>(
		file: &mut File,
		header: &Header,
		data_index: usize,
	) -> Result<Rc<dyn Instrument + 'a>, LoaderError>
	{
		// Read and validate the magic number for the instrument
		let mut magic = [0; 4];
		file.read_exact(&mut magic)?;
		if magic != IT_INSTRUMENT_MAGIC {
			return Err(LoaderError::InvalidFile);
		}

		if header.format_version < 0x0200 {
			Self::load_instrument_old(file, data_index)
		} else {
			Self::load_instrument_new(file, data_index)
		}
	}

	fn load_sample<'a>(file: &mut File, data_index: usize) -> Result<Option<Rc<dyn Sample + 'a>>, LoaderError>
	{
		// Read and validate the magic number for the sample
		let mut magic = [0; 4];
		file.read_exact(&mut magic)?;
		if magic != IT_SAMPLE_MAGIC {
			return Err(LoaderError::InvalidFile);
		}

		// Read the DOS filename for this sample
		let mut file_name = [0; 12];
		file.read_exact(&mut file_name)?;
		let end_index = file_name.iter().position(|&chr| chr == 0).unwrap_or(file_name.len());
		let file_name = file_name[0..end_index]
			.iter()
			.map(|&chr| DOS_CHARSET[chr as usize])
			.collect();
		// The next byte should be a constant (0)
		let mut magic = [0];
		file.read_exact(&mut magic)?;
		// Then come the instrument volume, flags, and sample volume
		let mut instrument_volume = [0];
		file.read_exact(&mut instrument_volume)?;
		let mut raw_flags = [0];
		file.read_exact(&mut raw_flags)?;
		let raw_flags = raw_flags[0];
		let mut volume = [0];
		file.read_exact(&mut volume)?;
		// Next, read out the sample name and turn it into a string
		let mut name = [0; 26];
		file.read_exact(&mut name)?;
		let end_index = name.iter().position(|&chr| chr == 0).unwrap_or(name.len());
		let name = name[0..end_index]
			.iter()
			.map(|&chr| DOS_CHARSET[chr as usize])
			.collect();
		// Next comes the sample packing format byte and default panning
		let mut packing = [0];
		file.read_exact(&mut packing)?;
		let mut default_panning = [0];
		file.read_exact(&mut default_panning)?;
		// Now read the length and loop data
		let mut length = [0; 4];
		file.read_exact(&mut length)?;
		let length = u32::from_le_bytes(length);
		let mut loop_start = [0; 4];
		file.read_exact(&mut loop_start)?;
		let mut loop_start = u32::from_le_bytes(loop_start);
		let mut loop_end = [0; 4];
		file.read_exact(&mut loop_end)?;
		let mut loop_end = u32::from_le_bytes(loop_end);
		// Folowed by the middle C play speed
		let mut c4_speed = [0; 4];
		file.read_exact(&mut c4_speed)?;
		let mut c4_speed = u32::from_le_bytes(c4_speed);
		// Next comes the sustain loop data
		let mut sustain_loop_begin = [0; 4];
		file.read_exact(&mut sustain_loop_begin)?;
		let sustain_loop_begin = u32::from_le_bytes(sustain_loop_begin);
		let mut sustain_loop_end = [0; 4];
		file.read_exact(&mut sustain_loop_end)?;
		let sustain_loop_end = u32::from_le_bytes(sustain_loop_end);
		// The sample data file offset
		let mut sample_offset = [0; 4];
		file.read_exact(&mut sample_offset)?;
		let sample_offset = u32::from_le_bytes(sample_offset);
		// And finally the vibrato configuration for the sample
		let mut vibrato_speed = [0];
		file.read_exact(&mut vibrato_speed)?;
		let mut vibrato_depth = [0];
		file.read_exact(&mut vibrato_depth)?;
		let mut vibrato_rate = [0];
		file.read_exact(&mut vibrato_rate)?;
		let mut vibrato_rate = vibrato_rate[0];
		let mut vibrato_type = [0];
		file.read_exact(&mut vibrato_type)?;

		// Validate what's been read is sane and okay
		// ITTECH.TXT from Impulse Tracker 2.14v5 says VibratoType can be at most 3, however
		// we have run into several files in the wild where it is at least 4. MPT says 7 max.
		if magic[0] != 0 ||
			packing[0] > 63 ||
			vibrato_speed[0] > 64 ||
			vibrato_depth[0] > 64 ||
			vibrato_type[0] >= 8 ||
			// (vibrato_type[0] < 4 && vibrato_rate > 64) ||
			instrument_volume[0] > 64
		{
			return Err(LoaderError::InvalidFile);
		}

		// Clamp the vibrato and play speed parameters properly
		if vibrato_rate > 64 {
			vibrato_rate = 64;
		}
		vibrato_rate <<= 1;
		if c4_speed == 0 {
			c4_speed = 8363;
		} else if c4_speed < 256 {
			c4_speed = 256;
		}

		// Unpack the sample flags
		let mut flags = SampleFlags::none();
		if (raw_flags & (1 << 0)) != 0 {
			flags |= SampleFlags::Present;
		}
		if (raw_flags & (1 << 1)) != 0 {
			flags |= SampleFlags::Sample16Bit;
		}
		if (raw_flags & (1 << 2)) != 0 {
			flags |= SampleFlags::Stereo;
		}
		if (raw_flags & (1 << 3)) != 0 {
			flags |= SampleFlags::Compressed;
		}
		if (raw_flags & (1 << 4)) != 0 {
			flags |= SampleFlags::Loop;
		} else {
			loop_start = 0;
			loop_end = 0;
		}
		if (raw_flags & (1 << 5)) != 0 {
			flags |= SampleFlags::SustainLoop;
		}
		if (raw_flags & (1 << 6)) != 0 {
			flags |= SampleFlags::PingPongLoop;
		}
		if (raw_flags & (1 << 7)) != 0 {
			flags |= SampleFlags::PingPongLoop | SampleFlags::SustainLoop;
		}

		Ok(Some(Rc::new(SampleNative {
			data_index,
			name,
			length,
			volume: volume[0].clamp(0, 64) << 1,
			instrument_volume: instrument_volume[0],
			loop_start,
			loop_end,
			file_name,
			sample_offset,
			packing: packing[0],
			flags,
			c4_speed,
			default_panning: default_panning[0],
			sustain_loop_begin,
			sustain_loop_end,
			vibrato_speed: vibrato_speed[0],
			vibrato_depth: vibrato_depth[0],
			vibrato_type: vibrato_type[0],
			vibrato_rate,
			..SampleNative::default()
		})))
	}

	fn load_pattern(file: &mut File, channels: u8) -> Result<Option<Pattern>, LoaderError>
	{
		// Read out the packed length of the pattern and the number of rows it unpacks to
		let mut count = [0; 2];
		file.read_exact(&mut count)?;
		let length = u16::from_le_bytes(count);
		file.read_exact(&mut count)?;
		let rows = u16::from_le_bytes(count);
		// Then blast past the 4 padding bytes
		let mut dont_care = [0; 4];
		file.read_exact(&mut dont_care)?;

		// Allocate all the storage needed for this pattern, and mark the outer box as initialised
		let mut commands = Box::new_uninit_slice(channels as usize);
		for channel in commands.iter_mut() {
			*channel = MaybeUninit::new(Box::new_uninit_slice(rows as usize));
		}
		let mut commands = unsafe { commands.assume_init() };

		// Helper for reading bytes from the compressed pattern, without blowing past the end
		let mut read_byte = |offset: &mut u16| {
			if *offset >= length {
				Err(LoaderError::InvalidFile)
			} else {
				let mut value = [0];
				file.read_exact(&mut value)?;
				*offset += 1;
				Ok(value[0])
			}
		};

		// Now start working through the packed data, making sure not to read more than `length` bytes
		let mut offset = 0;
		let mut row = 0;
		let mut channel_mask = [0; 64];
		let mut last_command = [Command::default(); 64];
		while row < rows && offset < length {
			// Read the channel byte
			let channel_byte = read_byte(&mut offset)?;
			// If it's 0, that's the end of the row
			if channel_byte == 0 {
				row += 1;
				continue;
			}
			// Otherwise, unapck the channel number
			let channel = channel_byte & 0x7f;
			// Validate it and translate it to an index
			let channel = if channel != 0 {
				(channel as usize - 1) & 0x3f
			} else {
				0
			};
			// If the channel byte indicates there's a new mask value, grab that and store it
			if (channel_byte & 0x80) != 0 {
				channel_mask[channel] = read_byte(&mut offset)?;
			}
			let control_mask = channel_mask[channel];
			// Now for each of the mask bits, check what we need to read out starting with a note value
			let note = if (control_mask & (1 << 0)) != 0 {
				read_byte(&mut offset)?
			} else {
				0
			};
			// Then the instrument/sample to use
			let sample = if (control_mask & (1 << 1)) != 0 {
				read_byte(&mut offset)?
			} else {
				0
			};
			// Then volume/panning effect command and parameter
			let volume_effect = if (control_mask & (1 << 2)) != 0 {
				read_byte(&mut offset)?
			} else {
				0
			};
			// Finally any effect and its parameter
			let (effect, param) = if (control_mask & (1 << 3)) != 0 {
				(read_byte(&mut offset)?, read_byte(&mut offset)?)
			} else {
				(0, 0)
			};
			// Now put that all together and generate a command from all this
			let command = Command::from_it_data(
				control_mask,
				note,
				sample,
				volume_effect,
				effect,
				param,
				&mut last_command[channel],
			);
			// If the channel is active, then store the command to it
			if channel < channels as usize {
				commands[channel][row as usize] = MaybeUninit::new(command);
			}
		}

		let commands = commands
			.into_iter()
			.map(|channel| unsafe { channel.assume_init() })
			.collect();

		Ok(Some(Pattern {
			commands,
			rows,
		}))
	}

	fn load_sample_data(
		file: &mut File,
		header: &Header,
		samples: &[Option<Rc<dyn Sample>>],
	) -> Result<Box<[SampleAllocation]>, LoaderError>
	{
		// Allocate storage for the sample data
		let mut sample_data = Box::new_uninit_slice(samples.len());
		for (sample, sample_data) in samples.iter().zip(sample_data.iter_mut()) {
			let sample = sample.as_ref().unwrap();
			*sample_data = MaybeUninit::new(
				// If the sample is 16-bit it has to be loaded one way
				if sample.is_16_bit() {
					Self::read_sample_data::<u16>(file, header, sample)?
					// Otherwise if 8-bit it gets loaded another
				} else {
					Self::read_sample_data::<u8>(file, header, sample)?
				},
			);
		}

		Ok(unsafe { sample_data.assume_init() })
	}
}

impl Envelope
{
	fn read_old(
		file: &mut File,
		flags: EnvelopeFlags,
		loop_begin: u8,
		loop_end: u8,
		sustain_loop_begin: u8,
		sustain_loop_end: u8,
	) -> Result<Self, LoaderError>
	{
		// Read the volume envelope data even though we don't do anything with it for now
		let mut volume_envelope = [0; 200];
		file.read_exact(&mut volume_envelope)?;
		// Then the node data which we store for use later when applying the envelope
		let mut nodes = [EnvelopeNode::default(); 25];
		for node in nodes.iter_mut() {
			// Read out the 2 bytes of node data for this node
			let mut node_data = [0; 2];
			file.read_exact(&mut node_data)?;
			// Store the resulting tick this happens on, and what value to apply
			node.tick = node_data[0] as u16;
			node.value = node_data[1];
		}

		Ok(Envelope {
			envelope_type: EnvelopeKind::Volume,
			flags,
			node_count: 25,
			loop_begin,
			loop_end,
			sustain_loop_begin,
			sustain_loop_end,
			nodes,
		})
	}

	fn read_new(file: &mut File, envelope_type: EnvelopeKind) -> Result<Self, LoaderError>
	{
		// Read out the instrument flags, node count and loop information
		let mut raw_flags = [0];
		file.read_exact(&mut raw_flags)?;
		let raw_flags = raw_flags[0];
		let mut node_count = [0];
		file.read_exact(&mut node_count)?;
		let node_count = node_count[0];
		let mut loop_begin = [0];
		file.read_exact(&mut loop_begin)?;
		let loop_begin = loop_begin[0];
		let mut loop_end = [0];
		file.read_exact(&mut loop_end)?;
		let loop_end = loop_end[0];
		let mut sustain_loop_begin = [0];
		file.read_exact(&mut sustain_loop_begin)?;
		let mut sustain_loop_end = [0];
		file.read_exact(&mut sustain_loop_end)?;

		// Then the node data which we store for use later when applying the envelope
		let mut nodes = [EnvelopeNode::default(); 25];
		for node in nodes.iter_mut() {
			// Read out the 3 bytes of node data for this node
			let mut node_data = [0; 3];
			file.read_exact(&mut node_data)?;
			// Store the resulting tick this happens on, and what value to apply
			if envelope_type == EnvelopeKind::Volume {
				node.value = node_data[0];
			} else {
				// Non-volume envelope nodes need signed-unsigned conversion on the value
				node.value = node_data[0] ^ 0x80;
			}
			node.tick = u16::from_le_bytes(*node_data[1..3].as_array::<2>().unwrap());
		}

		// Following this is a single alignment byte we don't care about
		let mut dont_care = [0];
		file.read_exact(&mut dont_care)?;

		// Verify the bounds on the loops
		if loop_begin > node_count || loop_end > node_count {
			return Err(LoaderError::InvalidFile);
		}

		// Map the instrument flags to our internal representation
		let mut flags = EnvelopeFlags::none();
		if (raw_flags & (1 << 0)) != 0 {
			flags |= EnvelopeFlags::Enabled;
		}
		if (raw_flags & (1 << 1)) != 0 {
			flags |= EnvelopeFlags::Loop;
		}
		if (raw_flags & (1 << 2)) != 0 {
			flags |= EnvelopeFlags::SustainLoop;
		}
		if (raw_flags & (1 << 3)) != 0 {
			flags |= EnvelopeFlags::Carried;
		}
		if envelope_type == EnvelopeKind::Pitch && (raw_flags & (1 << 7)) != 0 {
			flags |= EnvelopeFlags::AsFilterEnvelope;
		}

		Ok(Envelope {
			envelope_type,
			flags,
			node_count,
			loop_begin,
			loop_end,
			sustain_loop_begin: sustain_loop_begin[0],
			sustain_loop_end: sustain_loop_end[0],
			nodes,
		})
	}
}

impl SampleData for u8
{
	fn read_packed_sample(
		file: &mut File,
		sample_data: &mut [u8],
		uses_delta_compression: bool,
	) -> Result<(), LoaderError>
	{
		let file_length = file.metadata()?.len();
		// Set up decompression state
		let mut scratch_pad = [0];
		let mut scratch_bits = 0;
		let mut bit_count = 9;
		let mut delta = 0_i8;
		let mut adjusted_delta = 0_i8;
		let mut block_length = 0;
		let mut offset = 0;

		// Loop through while we've still sample data needed
		while offset < sample_data.len() {
			// If we've consumed all the data in this block
			if block_length == 0 {
				// Set up for a new block and ignore the first 16 bits
				block_length = 0x8000;
				ImpulseTracker::bitstream_read(file, &mut scratch_pad, &mut scratch_bits, 16)?;
				bit_count = 9;
				delta = 0;
				adjusted_delta = 0;
			}

			// Calculate how much more data we can consume with this iteration
			let bytes_remaining = block_length.clamp(0, sample_data.len() - offset);
			let mut block_offset = 0;
			while block_offset < bytes_remaining {
				// If we're at EOF, we're done, by definition
				if file.stream_position()? == file_length {
					return Ok(());
				}
				// Read another up-to-16-bit chunk of data
				let value =
					ImpulseTracker::bitstream_read(file, &mut scratch_pad, &mut scratch_bits, bit_count)? as u16;
				// Handle a bunch of special cases - starting with if the bit count is under 7
				if bit_count < 7 {
					// Convert the count into a value with just the high bit for the count set
					let match_value = 1 << (bit_count - 1);
					// If the value just read matches, we found a marker to load a new bit count
					if value == match_value {
						// The new bit count will be 3 bits and stored less 1
						let new_bit_count =
							ImpulseTracker::bitstream_read(file, &mut scratch_pad, &mut scratch_bits, 3)? as usize + 1;
						// If the new bit count is less than the current, use it as-is
						if new_bit_count < bit_count {
							bit_count = new_bit_count;
						} else {
							// Otherwise add 1 more to the count as an adjustment
							bit_count = new_bit_count + 1;
						}
						continue;
					}
				// If the bit count is >= 7 but < 9
				} else if bit_count < 9 {
					// Calculate a couple bounds for checking against the read value
					let upper_bound = (0xff >> (9 - bit_count)) + 4;
					let lower_bound = upper_bound - 8;
					// If the value is between those bounds, then it's a new encoded bit count
					if value > lower_bound && value <= upper_bound {
						// Strip the encoding and bound the value
						let new_bit_count = (value - lower_bound) as usize & 0xff;
						// If the new count is less than the old, take it as-is
						if new_bit_count < bit_count {
							bit_count = new_bit_count;
						} else {
							// Otherwise add 1 more to the count as an adjustment
							bit_count = new_bit_count + 1;
						}
						continue;
					}
				// If the bit count is more than 9 then we have to start skipping samples
				} else if bit_count > 9 {
					block_offset += 1;
					continue;
				// Finally, if the value read is more than a u8, it must be a new bit width
				} else if value > u8::MAX as u16 {
					bit_count = (value & 0xff) as usize + 1;
					continue;
				}
				// If the number of bits read was less than 8, convert the value from compressed form with
				// a couple shifts to re-constitute the sign bits of the value
				let value = if bit_count < 8 {
					let shift = 8 - bit_count;
					(value << shift) as i8 >> shift
				} else {
					value as i8
				};
				// Calculate the next sample delta
				delta = delta.wrapping_add(value);
				adjusted_delta = adjusted_delta.wrapping_add(delta);
				// If we're at or past the end as a result, return
				if block_offset >= sample_data.len() - offset {
					return Ok(());
				}
				// Write the new sample into the buffer
				sample_data[offset + block_offset] = if uses_delta_compression {
					adjusted_delta
				} else {
					delta
				}
				.cast_unsigned();
				block_offset += 1;
			}

			// Mark the data just consumed and continue
			offset += bytes_remaining;
			block_length -= bytes_remaining;
		}
		Ok(())
	}

	fn convert_from_le(&mut self)
	{
		// This gets to be a no-op for 8-bit samples
	}

	fn convert_from_unsigned(&mut self)
	{
		*self ^= 0x80;
	}

	fn stereo_interleave(samples: &[Self]) -> Box<[u8]>
	{
		// Allocate a buffer to put the interleaved data into
		let mut sample_data = Box::new_uninit_slice(samples.len());
		// Extract slices to the left and right data
		let length = samples.len() >> 1;
		let left_samples = &samples[0..length];
		let right_samples = &samples[length..samples.len()];
		// Now iterate through the samples and write them in pairs to the result buffer
		for index in 0..length {
			sample_data[index << 1] = MaybeUninit::new(left_samples[index]);
			sample_data[(index << 1) + 1] = MaybeUninit::new(right_samples[index]);
		}
		// And convert the resulting buffer to being initialised to return
		unsafe { sample_data.assume_init() }
	}
}

impl SampleData for u16
{
	fn read_packed_sample(
		file: &mut File,
		sample_data: &mut [u16],
		uses_delta_compression: bool,
	) -> Result<(), LoaderError>
	{
		let file_length = file.metadata()?.len();
		// Set up decompression state
		let mut scratch_pad = [0];
		let mut scratch_bits = 0;
		let mut bit_count = 17;
		let mut delta = 0_i16;
		let mut adjusted_delta = 0_i16;
		let mut block_length = 0;
		let mut offset = 0;

		// Loop through while we've still sample data needed
		while offset < sample_data.len() {
			// If we've consumed all the data in this block
			if block_length == 0 {
				// Set up for a new block and ignore the first 16 bits
				block_length = 0x4000;
				ImpulseTracker::bitstream_read(file, &mut scratch_pad, &mut scratch_bits, 16)?;
				bit_count = 17;
				delta = 0;
				adjusted_delta = 0;
			}

			// Calculate how much more data we can consume with this iteration
			let bytes_remaining = block_length.clamp(0, sample_data.len() - offset);
			let mut block_offset = 0;
			while block_offset < bytes_remaining {
				// If we're at EOF, we're done, by definition
				if file.stream_position()? == file_length {
					return Ok(());
				}
				// Read another up-to-32-bit chunk of data
				let value = ImpulseTracker::bitstream_read(file, &mut scratch_pad, &mut scratch_bits, bit_count)?;
				// Handle a bunch of special cases - starting with if the bit count is under 7
				if bit_count < 7 {
					// Convert the count into a value with just the high bit for the count set
					let match_value = 1 << (bit_count - 1);
					// If the value just read matches, we found a marker to load a new bit count
					if value == match_value {
						// The new bit count will be 4 bits and stored less 1
						let new_bit_count =
							ImpulseTracker::bitstream_read(file, &mut scratch_pad, &mut scratch_bits, 4)? as usize + 1;
						// If the new bit count is less than the current, use it as-is
						if new_bit_count < bit_count {
							bit_count = new_bit_count;
						} else {
							// Otherwise add 1 more to the count as an adjustment
							bit_count = new_bit_count + 1;
						}
						continue;
					}
				// If the bit count is >= 7 but < 17
				} else if bit_count < 17 {
					// Calculate a couple bounds for checking against the read value
					let upper_bound = (0xffff >> (17 - bit_count)) + 8;
					let lower_bound = upper_bound - 16;
					// If the value is between those bounds, then it's a new encoded bit count
					if value > lower_bound && value <= upper_bound {
						// Strip the encoding and bound the value
						let new_bit_count = (value - lower_bound) as usize & 0xff;
						// If the new count is less than the old, take it as-is
						if new_bit_count < bit_count {
							bit_count = new_bit_count;
						} else {
							// Otherwise add 1 more to the count as an adjustment
							bit_count = new_bit_count + 1;
						}
						continue;
					}
				// If the bit count is more than 17 then we have to start skipping samples
				} else if bit_count > 17 {
					block_offset += 1;
					continue;
				// Finally, if the value read is more than a u16, it must be a new bit width
				} else if value > u16::MAX as u32 {
					bit_count = (value & 0xff) as usize + 1;
					continue;
				}
				// If the number of bits read was less than 16, convert the value from compressed form with
				// a couple shifts to re-constitute the sign bits of the value
				let value = if bit_count < 16 {
					let shift = 16 - bit_count;
					(value << shift) as i16 >> shift
				} else {
					value as i16
				};
				// Calculate the next sample delta
				delta = delta.wrapping_add(value);
				adjusted_delta = adjusted_delta.wrapping_add(delta);
				// If we're at or past the end as a result, return
				if block_offset >= sample_data.len() - offset {
					return Ok(());
				}
				// Write the new sample into the buffer
				sample_data[offset + block_offset] = if uses_delta_compression {
					adjusted_delta
				} else {
					delta
				}
				.cast_unsigned();
				block_offset += 1;
			}

			// Mark the data just consumed and continue
			offset += bytes_remaining;
			block_length -= bytes_remaining;
		}
		Ok(())
	}

	fn convert_from_le(&mut self)
	{
		// Swizzle the value to be host endian
		*self = Self::from_le_bytes(self.to_ne_bytes())
	}

	fn convert_from_unsigned(&mut self)
	{
		*self ^= 0x8000;
	}

	fn stereo_interleave(samples: &[Self]) -> Box<[u8]>
	{
		// Allocate a buffer to put the interleaved data into
		let mut sample_data = Box::new_uninit_slice(samples.len());
		// Extract slices to the left and right data
		let length = samples.len() >> 1;
		let left_samples = &samples[0..length];
		let right_samples = &samples[length..samples.len()];
		// Now iterate through the samples and write them in pairs to the result buffer
		for index in 0..length {
			sample_data[index << 1] = MaybeUninit::new(left_samples[index]);
			sample_data[(index << 1) + 1] = MaybeUninit::new(right_samples[index]);
		}
		// And convert the resulting buffer to being initialised to return
		let sample_data = Box::into_raw(unsafe { sample_data.assume_init() });
		unsafe { Box::from_raw(slice_from_raw_parts_mut(sample_data as *mut u8, samples.len() * 2)) }
	}
}

impl From<io::Error> for Error
{
	fn from(error: io::Error) -> Self
	{
		Self::Io(error)
	}
}

impl From<LoaderError> for Error
{
	fn from(error: LoaderError) -> Self
	{
		Self::Module(error)
	}
}

impl Display for Error
{
	fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result
	{
		match self {
			Self::Io(error) => write!(fmt, "I/O error: {error}"),
			Self::Module(error) => write!(fmt, "Module loading error - {error}"),
			Self::InvalidIT => write!(fmt, "Invalid IT file"),
		}
	}
}

#[cfg(test)]
mod tests
{
	include!("tests/it.rs");
}
