// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2012-2026 Rachel Mant <git@dragonmux.network>
#include "libAudio.h"
#include "genericModule/genericModule.h"
#include "console.hxx"

using substrate::make_unique_nothrow;

extern "C"
{
	bool is_stm(int32_t fd);
}

modSTM_t::modSTM_t(fd_t &&fd) noexcept : moduleFile_t{audioType_t::moduleSTM, std::move(fd)} { }

modSTM_t *modSTM_t::openR(const char *const fileName) noexcept
{
	auto file{make_unique_nothrow<modSTM_t>(fd_t{fileName, O_RDONLY | O_NOCTTY})};
	if (!file || !file->valid() || !isSTM(file->_fd))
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

	return file.release();
}

void *stmOpenR(const char *fileName) { return modSTM_t::openR(fileName); }
bool isSTM(const char *fileName) { return modSTM_t::isSTM(fileName); }
bool modSTM_t::isSTM(const int32_t fd) noexcept { return is_stm(fd); }

bool modSTM_t::isSTM(const char *const fileName) noexcept
{
	fd_t file{fileName, O_RDONLY | O_NOCTTY};
	return file.valid() && isSTM(file);
}
