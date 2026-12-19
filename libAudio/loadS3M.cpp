// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2012-2023 Rachel Mant <git@dragonmux.network>
#include <substrate/utility>
#include "libAudio.h"
#include "libAudio.hxx"
#include "rustAPI.hxx"

using substrate::make_unique_nothrow;

extern "C"
{
	ScreamTracker3 *s3m_open_read(const char *const);
	void s3m_drop(ScreamTracker3 *);

	const FileInfo *s3m_file_info(const ScreamTracker3 *);
	u8Slice_t s3m_playback_buffer(const ScreamTracker3 *);
	int64_t s3m_fill_buffer(ScreamTracker3 *, void *, size_t);

	bool is_s3m(int32_t fd);
}

modS3M_t::modS3M_t() noexcept : audioFile_t{audioType_t::moduleS3M, fd_t{}} { }
modS3M_t::~modS3M_t() noexcept { s3m_drop(self); }

modS3M_t *modS3M_t::openR(const char *const fileName) noexcept
{
	std::unique_ptr<modS3M_t> file{make_unique_nothrow<modS3M_t>()};
	if (!file)
		return nullptr;
	file->self = s3m_open_read(fileName);
	if (!file->valid())
		return nullptr;
	file->fileInfo() = s3m_file_info(file->self);
	return file.release();
}

void modS3M_t::ensurePlayable() noexcept
{
	if (!_player)
	{
		const auto buffer = s3m_playback_buffer(self);
		const fileInfo_t &info = fileInfo();
		player(make_unique_nothrow<playback_t>(this, audioFillBuffer, buffer.ptr, static_cast<uint32_t>(buffer.len), info));
	}
}

void *s3mOpenR(const char *fileName) { return modS3M_t::openR(fileName); }
int64_t modS3M_t::fillBuffer(void *const buffer, const uint32_t length)
	{ return s3m_fill_buffer(self, buffer, length); }
bool isS3M(const char *fileName) { return modS3M_t::isS3M(fileName); }
bool modS3M_t::isS3M(const int32_t fd) noexcept { return is_s3m(fd); }

bool modS3M_t::isS3M(const char *const fileName) noexcept
{
	fd_t file{fileName, O_RDONLY | O_NOCTTY};
	return file.valid() && isS3M(file);
}
