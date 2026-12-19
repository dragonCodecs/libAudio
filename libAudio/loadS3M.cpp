// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2012-2023 Rachel Mant <git@dragonmux.network>
#include "libAudio.h"
#include "genericModule/genericModule.h"
#include "console.hxx"

using substrate::make_unique_nothrow;

extern "C"
{
	bool is_s3m(int32_t fd);
}

modS3M_t::modS3M_t(fd_t &&fd) noexcept : moduleFile_t{audioType_t::moduleS3M, std::move(fd)} { }

modS3M_t *modS3M_t::openR(const char *const fileName) noexcept
{
	auto file{make_unique_nothrow<modS3M_t>(fd_t{fileName, O_RDONLY | O_NOCTTY})};
	if (!file || !file->valid() || !isS3M(file->_fd))
		return nullptr;
	auto &ctx = *file->context();
	fileInfo_t &info = file->fileInfo();

	info.bitRate(44100U);
	info.bitsPerSample(16U);
	try { ctx.mod = make_unique_nothrow<ModuleFile>(*file); }
	catch (const ModuleLoaderError &e)
	{
		console.error(e.error());
		return nullptr;
	}
	info.title(ctx.mod->title());
	info.channels(ctx.mod->channels());

	return file.release();
}

void *s3mOpenR(const char *fileName) { return modS3M_t::openR(fileName); }
bool isS3M(const char *fileName) { return modS3M_t::isS3M(fileName); }
bool modS3M_t::isS3M(const int32_t fd) noexcept { return is_s3m(fd); }

bool modS3M_t::isS3M(const char *const fileName) noexcept
{
	fd_t file{fileName, O_RDONLY | O_NOCTTY};
	return file.valid() && isS3M(file);
}
