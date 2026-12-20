// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2009-2026 Rachel Mant <git@dragonmux.network>
#include <substrate/utility>
#include "libAudio.h"
#include "libAudio.hxx"
#include "rustAPI.hxx"

using substrate::make_unique_nothrow;

extern "C"
{
	ImpulseTracker *it_open_read(const char *const);
	void it_drop(ImpulseTracker *);

	const FileInfo *it_file_info(const ImpulseTracker *);
	u8Slice_t it_playback_buffer(const ImpulseTracker *);
	int64_t it_fill_buffer(ImpulseTracker *, void *, size_t);

	bool is_it(int32_t fd);
}

modIT_t::modIT_t() noexcept : audioFile_t{audioType_t::moduleIT, fd_t{}} { }
modIT_t::~modIT_t() noexcept { it_drop(self); }

modIT_t *modIT_t::openR(const char *const fileName) noexcept
{
	std::unique_ptr<modIT_t> file{make_unique_nothrow<modIT_t>()};
	if (!file)
		return nullptr;
	file->self = it_open_read(fileName);
	if (!file->valid())
		return nullptr;
	file->fileInfo() = it_file_info(file->self);
	return file.release();
}

void modIT_t::ensurePlayable() noexcept
{
	if (!_player)
	{
		const auto buffer = it_playback_buffer(self);
		const fileInfo_t &info = fileInfo();
		player(make_unique_nothrow<playback_t>(this, audioFillBuffer, buffer.ptr, static_cast<uint32_t>(buffer.len), info));
	}
}

void *itOpenR(const char *fileName) { return modIT_t::openR(fileName); }
int64_t modIT_t::fillBuffer(void *const buffer, const uint32_t length)
	{ return it_fill_buffer(self, buffer, length); }
bool isIT(const char *fileName) { return modIT_t::isIT(fileName); }
bool modIT_t::isIT(const int32_t fd) noexcept { return is_it(fd); }

bool modIT_t::isIT(const char *const fileName) noexcept
{
	fd_t file(fileName, O_RDONLY | O_NOCTTY);
	return file.valid() && isIT(file);
}
