// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2009-2023 Rachel Mant <git@dragonmux.network>
#include "libAudio.h"
#include "genericModule/genericModule.h"
#include "console.hxx"

using substrate::make_unique_nothrow;

extern "C"
{
	bool is_it(int32_t fd);
}

modIT_t::modIT_t(fd_t &&fd) noexcept : moduleFile_t{audioType_t::moduleIT, std::move(fd)} { }

modIT_t *modIT_t::openR(const char *const fileName) noexcept
{
	auto file{make_unique_nothrow<modIT_t>(fd_t{fileName, O_RDONLY | O_NOCTTY})};
	if (!file || !file->valid() || !isIT(file->_fd))
		return nullptr;
	auto &ctx = *file->context();
	fileInfo_t &info = file->fileInfo();

	info.bitRate(44100U);
	info.bitsPerSample(16U);
	info.channels(2U);
	try { ctx.mod = make_unique_nothrow<ModuleFile>(*file); }
	catch (const ModuleLoaderError &e)
	{
		console.error(e.error());
		return nullptr;
	}
	info.title(ctx.mod->title());
	info.artist(ctx.mod->author());

	return file.release();
}

void *itOpenR(const char *fileName) { return modIT_t::openR(fileName); }
bool isIT(const char *fileName) { return modIT_t::isIT(fileName); }
bool modIT_t::isIT(const int32_t fd) noexcept { return is_it(fd); }

bool modIT_t::isIT(const char *const fileName) noexcept
{
	fd_t file(fileName, O_RDONLY | O_NOCTTY);
	return file.valid() && isIT(file);
}
