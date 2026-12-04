// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2009-2023 Rachel Mant <git@dragonmux.network>
#include <limits>

#include <substrate/utility>
#include "libAudio.h"
#include "libAudio.hxx"
#include "rustAPI.hxx"

/*!
 * @internal
 * @file loadWAV.cpp
 * @brief The implementation of the WAV decoder API
 * @author Rachel Mant <git@dragonmux.network>
 * @date 2010-2020
 */

using substrate::make_unique_nothrow;

extern "C"
{
	Wav *wav_open_read(const char *const);
	void wav_drop(Wav *);

	const FileInfo *wav_file_info(const Wav *);
	u8Slice_t wav_playback_buffer(const Wav *);
	int64_t wav_fill_buffer(Wav *, void *, size_t);

	bool is_wav(int32_t fd);
}

wav_t::wav_t() noexcept : audioFile_t(audioType_t::wave, fd_t{}) { }
wav_t::~wav_t() noexcept { wav_drop(self); }

/*!
 * Constructs a wav_t using the file given by \c fileName for reading and playback
 * and returns a pointer to the context of the opened file
 * @param fileName The name of the file to open
 * @return A void pointer to the context of the opened file, or \c nullptr if there was an error
 */
wav_t *wav_t::openR(const char *const fileName) noexcept
{
	std::unique_ptr<wav_t> file{make_unique_nothrow<wav_t>()};
	if (!file)
		return nullptr;
	file->self = wav_open_read(fileName);
	if (!file->valid())
		return nullptr;
	file->fileInfo() = wav_file_info(file->self);
	return file.release();
}

void wav_t::ensurePlayable() noexcept
{
	if (!_player)
	{
		const auto buffer = wav_playback_buffer(self);
		const fileInfo_t &info = fileInfo();
		player(make_unique_nothrow<playback_t>(this, audioFillBuffer, buffer.ptr, static_cast<uint32_t>(buffer.len), info));
	}
}

/*!
 * This function opens the file given by \c fileName for reading and playback and returns a pointer
 * to the context of the opened file which must be used only by WAV_* functions
 * @param fileName The name of the file to open
 * @return A void pointer to the context of the opened file, or \c nullptr if there was an error
 */
void *wavOpenR(const char *fileName) { return wav_t::openR(fileName); }

/*!
 * If using external playback or not using playback at all but rather wanting
 * to get PCM data, this function will do that by filling a buffer of any given length
 * with audio from an opened file.
 * @param buffer A pointer to the buffer to be filled
 * @param length An integer giving how long the output buffer is as a maximum fill-length
 * @return Either a negative value when an error condition is entered,
 * or the number of bytes written to the buffer
 */
int64_t wav_t::fillBuffer(void *const buffer, const uint32_t length)
	{ return wav_fill_buffer(self, buffer, length); }

/*!
 * Checks the file given by \p fileName for whether it is a WAV
 * file recognised by this library or not
 * @param fileName The name of the file to check
 * @return \c true if the file can be utilised by the library,
 * otherwise \c false
 * @note This function does not check the file extension, but rather
 * the file contents to see if it is a WAV file or not
 */
bool isWAV(const char *fileName) { return wav_t::isWAV(fileName); }

/*!
 * Checks the file descriptor given by \p fd for whether it represents a WAV
 * file recognised by this library or not
 * @param fd The descriptor of the file to check
 * @return \c true if the file can be utilised by the library,
 * otherwise \c false
 * @note This function does not check the file extension, but rather
 * the file contents to see if it is a WAV file or not
 */
bool wav_t::isWAV(const int32_t fd) noexcept { return is_wav(fd); }

/*!
 * Checks the file given by \p fileName for whether it is a WAV
 * file recognised by this library or not
 * @param fileName The name of the file to check
 * @return \c true if the file can be utilised by the library,
 * otherwise \c false
 * @note This function does not check the file extension, but rather
 * the file contents to see if it is a WAV file or not
 */
bool wav_t::isWAV(const char *const fileName) noexcept
{
	fd_t file(fileName, O_RDONLY | O_NOCTTY);
	return file.valid() && isWAV(file);
}
