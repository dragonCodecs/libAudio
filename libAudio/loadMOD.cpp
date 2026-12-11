// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2010-2023 Rachel Mant <git@dragonmux.network>
#include <string_view>

#include "libAudio.h"
#include "genericModule/genericModule.h"
#include "console.hxx"
#include "rustAPI.hxx"

using namespace std::literals::string_view_literals;
using substrate::make_unique_nothrow;

extern "C"
{
	Protracker *mod_open_read(const char *const);
	void mod_drop(Protracker *);

	const FileInfo *mod_file_info(const Protracker *);
	u8Slice_t mod_playback_buffer(const Protracker *);
	void mod_init_mixer(Protracker *);
	int64_t mod_fill_buffer(Protracker *, void *, size_t);

	bool is_mod(int32_t fd);
}

modMOD_t::modMOD_t() noexcept : audioFile_t(audioType_t::moduleMOD, fd_t{}) { }
modMOD_t::~modMOD_t() noexcept { mod_drop(self); }

modMOD_t *modMOD_t::openR(const char *const fileName) noexcept
{
	std::unique_ptr<modMOD_t> file{make_unique_nothrow<modMOD_t>()};
	if (!file)
		return nullptr;
	file->self = mod_open_read(fileName);
	if (!file->valid())
		return nullptr;
	file->fileInfo() = mod_file_info(file->self);
	return file.release();
}

void modMOD_t::ensurePlayable() noexcept
{
	if (!_player)
	{
		const auto buffer = mod_playback_buffer(self);
		const fileInfo_t &info = fileInfo();
		player(make_unique_nothrow<playback_t>(this, audioFillBuffer, buffer.ptr, static_cast<uint32_t>(buffer.len), info));
		mod_init_mixer(self);
	}
}

void *modOpenR(const char *fileName) { return modMOD_t::openR(fileName); }

int64_t modMOD_t::fillBuffer(void *const buffer, const uint32_t length)
	{ return mod_fill_buffer(self, buffer, length); }

bool isMOD(const char *fileName) { return modMOD_t::isMOD(fileName); }

bool modMOD_t::isMOD(const int32_t fd) noexcept { return is_mod(fd); }
/*
	(
		std::equal(libAudio::mod::modMagicStartrekker.begin(), libAudio::mod::modMagicStartrekker.end(),
			modMagic.cbegin()) && modMagic[3] >= '4' && modMagic[3] <= '9'
	) ||
	(
		std::equal(libAudio::mod::modMagicChn.begin(), libAudio::mod::modMagicChn.end(), modMagic.cbegin() + 1) &&
		modMagic[0] >= '4' && modMagic[0] <= '9'
	) ||
	(
		std::equal(libAudio::mod::modMagicCh.begin(), libAudio::mod::modMagicCh.end(), modMagic.cbegin() + 2) &&
		modMagic[0] >= '1' && modMagic[0] <= '3' && modMagic[1] >= '0' && modMagic[1] <= '9'
	) ||
	(
		std::equal(libAudio::mod::modMagicTDZ.begin(), libAudio::mod::modMagicTDZ.end(), modMagic.cbegin()) &&
		modMagic[3] >= '4' && modMagic[3] <= '9'
	);
*/

bool modMOD_t::isMOD(const char *const fileName) noexcept
{
	fd_t file(fileName, O_RDONLY | O_NOCTTY);
	return file.valid() && isMOD(file);
}
