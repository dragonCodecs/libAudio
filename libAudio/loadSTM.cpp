// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2012-2026 Rachel Mant <git@dragonmux.network>
#include "libAudio.h"
#include "genericModule/genericModule.h"
#include "console.hxx"
#include "rustAPI.hxx"

using substrate::make_unique_nothrow;

extern "C"
{
	ScreamTracker *stm_open_read(const char *const);
	void stm_drop(ScreamTracker *);

	const FileInfo *stm_file_info(const ScreamTracker *);
	u8Slice_t stm_playback_buffer(const ScreamTracker *);
	int64_t stm_fill_buffer(ScreamTracker *, void *, size_t);

	bool is_stm(int32_t fd);
}

modSTM_t::modSTM_t() noexcept : audioFile_t{audioType_t::moduleSTM, fd_t{}} { }
modSTM_t::~modSTM_t() noexcept { stm_drop(self); }

modSTM_t *modSTM_t::openR(const char *const fileName) noexcept
{
	std::unique_ptr<modSTM_t> file{make_unique_nothrow<modSTM_t>()};
	if (!file)
		return nullptr;
	file->self = stm_open_read(fileName);
	if (!file->valid())
		return nullptr;
	file->fileInfo() = stm_file_info(file->self);
	return file.release();
}

void modSTM_t::ensurePlayable() noexcept
{
	if (!_player)
	{
		const auto buffer = stm_playback_buffer(self);
		const fileInfo_t &info = fileInfo();
		player(make_unique_nothrow<playback_t>(this, audioFillBuffer, buffer.ptr, static_cast<uint32_t>(buffer.len), info));
	}
}

void *stmOpenR(const char *fileName) { return modSTM_t::openR(fileName); }

int64_t modSTM_t::fillBuffer(void *const buffer, const uint32_t length)
	{ return stm_fill_buffer(self, buffer, length); }

bool isSTM(const char *fileName) { return modSTM_t::isSTM(fileName); }
bool modSTM_t::isSTM(const int32_t fd) noexcept { return is_stm(fd); }

bool modSTM_t::isSTM(const char *const fileName) noexcept
{
	fd_t file{fileName, O_RDONLY | O_NOCTTY};
	return file.valid() && isSTM(file);
}
