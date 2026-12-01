// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2020-2026 Rachel Mant <git@dragonmux.network>
#include <substrate/utility>
#include "libAudio.h"
#include "libAudio.hxx"
#include "rustAPI.hxx"

/*!
 * @internal
 * @file loadSNDH.cpp
 * @brief The implementation of the SNDH decoder API
 * @author Rachel Mant <git@dragonmux.network>
 * @date 2019-2026
 */

using substrate::make_unique_nothrow;

extern "C"
{
	Sndh *sndh_open_read(const char *const);
	void sndh_drop(Sndh *);

	const FileInfo *sndh_file_info(const Sndh *);
	u8Slice_t sndh_playback_buffer(const Sndh *);
	int64_t sndh_fill_buffer(Sndh *, void *, size_t);

	bool is_sndh(int32_t fd);
}

sndh_t::sndh_t() noexcept : audioFile_t{audioType_t::sndh, fd_t{}} { }
sndh_t::~sndh_t() noexcept { sndh_drop(self); }

sndh_t *sndh_t::openR(const char *const fileName) noexcept
{
	std::unique_ptr<sndh_t> file{make_unique_nothrow<sndh_t>()};
	if (!file)
		return nullptr;
	file->self = sndh_open_read(fileName);
	if (!file->valid())
		return nullptr;
	file->fileInfo() = sndh_file_info(file->self);
	// XXX: Copy the file metadata out from Rust here.
	return file.release();
}

void sndh_t::ensurePlayable() noexcept
{
	if (!_player)
	{
		const auto buffer = sndh_playback_buffer(self);
		const fileInfo_t &info = fileInfo();
		player(make_unique_nothrow<playback_t>(this, audioFillBuffer, buffer.ptr, static_cast<uint32_t>(buffer.len), info));
	}
}

void *sndhOpenR(const char *fileName) { return sndh_t::openR(fileName); }

int64_t sndh_t::fillBuffer(void *const bufferPtr, const uint32_t length)
{
	return sndh_fill_buffer(self, bufferPtr, length);
}

bool isSNDH(const char *fileName) { return sndh_t::isSNDH(fileName); }

bool sndh_t::isSNDH(const int32_t fd) noexcept
{
	return is_sndh(fd);
}

bool sndh_t::isSNDH(const char *const fileName) noexcept
{
	fd_t file{fileName, O_RDONLY | O_NOCTTY};
	return file.valid() && isSNDH(file);
}
