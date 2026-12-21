// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2012-2023 Rachel Mant <git@dragonmux.network>
#include "genericModule.h"

using substrate::make_unique_nothrow;

moduleFile_t::moduleFile_t(audioType_t type, fd_t &&fd) noexcept : audioFile_t{type, std::move(fd)},
	decoderCtx{make_unique_nothrow<decoderContext_t>()} { }

void moduleFile_t::ensurePlayable() noexcept
{
	auto &ctx = *context();
	fileInfo_t &info = fileInfo();
	// If there isn't yet a playback engine for this track, make one
	if (!_player)
		player(make_unique_nothrow<playback_t>(this, audioFillBuffer, ctx.playbackBuffer, 8192U, info));
	// If the mixer has not yet been initialised, seperate of the player situation, make it so
	if (!ctx.mod->isMixerInitialised())
		ctx.mod->InitMixer(info);
}

constexpr ModuleFile::ModuleFile(const uint8_t moduleType) noexcept : ModuleType{moduleType} { }

// http://www.tigernt.com/onlineDoc/68000.pdf
// http://eab.abime.net/showthread.php?t=21516
// ftp://ftp.modland.com/pub/documents/format_documentation/Art%20Of%20Noise%20(.aon).txt
#ifdef ENABLE_AON
ModuleFile::ModuleFile(const modAON_t &file) : ModuleFile{MODULE_AON}
{
	std::array<char, 4> blockName{};
	uint32_t blockLen = 0;
	uint32_t i, SampleLengths;
	uint8_t ChannelMul;
	const fd_t &fd = file.fd();

	p_Header = new ModuleHeader(file);

	if (!fd.read(blockName) ||
		memcmp(blockName.data(), "PATT", 4) != 0 ||
		!fd.readBE(blockLen))
		throw ModuleLoaderError{E_BAD_AON};
	// 2 if 8 voices, 1 otherwise
	ChannelMul = p_Header->nChannels >> 2;
	// Transform that into a shift value to get the number of patterns
	ChannelMul += 9;
	if ((blockLen % (1 << ChannelMul)) != 0)
		throw ModuleLoaderError{E_BAD_AON};
	p_Header->nPatterns = blockLen >> ChannelMul;
	p_Patterns = new pattern_t *[p_Header->nPatterns];
	for (i = 0; i < p_Header->nPatterns; i++)
		p_Patterns[i] = new pattern_t(file, p_Header->nChannels);

	if (!fd.read(blockName) ||
		memcmp(blockName.data(), "INST", 4) != 0 ||
		!fd.readBE(blockLen) ||
		(blockLen % 32) != 0)
		throw ModuleLoaderError{E_BAD_AON};
	p_Header->nSamples = blockLen >> 5;
	const off_t InstrPos = fd.tell();
	if (!fd.seekRel(blockLen) ||
		!fd.read(blockName) ||
		!fd.readBE(blockLen))
		throw ModuleLoaderError{E_BAD_AON};
	// We don't care about the instrument names, so skip over them.
	else if (memcmp(blockName.data(), "INAM", 4) != 0)
	{
		if (!fd.seekRel(blockLen) ||
			!fd.read(blockName) ||
			!fd.readBE(blockLen))
			throw ModuleLoaderError{E_BAD_AON};
	}
	if (memcmp(blockName.data(), "WLEN", 4) != 0 ||
		blockLen != 0x0100)
		throw ModuleLoaderError{E_BAD_AON};

	lengthPCM = make_unique_nothrow<uint32_t []>(64);
	for (i = 0, SampleLengths = 0; i < 64; i++)
	{
		if (!fd.readBE(lengthPCM[i]))
			throw ModuleLoaderError{E_BAD_AON};
		SampleLengths += lengthPCM[i];
		if (lengthPCM[i] != 0)
			nPCM = i + 1;
	}
	const off_t PCMPos = fd.tell();

	p_Samples = new ModuleSample *[p_Header->nSamples];
	for (i = 0; i < p_Header->nSamples; i++)
	{
		const off_t offset = InstrPos + (i << 5);
		if (fd.seek(offset, SEEK_SET) != offset)
			throw ModuleLoaderError{E_BAD_AON};
		p_Samples[i] = ModuleSample::LoadSample(file, i, nullptr, lengthPCM.get());
	}

	if (fd.seek(PCMPos, SEEK_SET) != PCMPos ||
		!fd.read(blockName) ||
		memcmp(blockName.data(), "WAVE", 4) != 0 ||
		!fd.readBE(blockLen) ||
		blockLen != SampleLengths)
		throw ModuleLoaderError{E_BAD_AON};

	aonLoadPCM(fd);
	MinPeriod = 56;
	MaxPeriod = 7040;
}
#endif // ENABLE_AON

#ifdef ENABLE_FC1x
ModuleFile::ModuleFile(const modFC1x_t &file) : ModuleFile{MODULE_FC1x}
{
//	const fd_t &fd = file.fd();

	p_Header = new ModuleHeader(file);
}
#endif

ModuleFile::~ModuleFile()
{
	uint32_t i;

	if (ModuleType != MODULE_AON && p_Header)
		nPCM = p_Header->nSamples;
	// Only dispose of the PCM samples if any ever got allocated
	if (p_PCM)
	{
		for (i = 0; i < nPCM; i++)
			delete [] p_PCM[i];
	}
	delete [] p_PCM;
	if (p_Header)
	{
		// Only dispose of the patterns if any ever got allocated
		if (p_Patterns)
		{
			for (i = 0; i < p_Header->nPatterns; i++)
				delete p_Patterns[i];
		}
		delete [] p_Patterns;
		// Only dispose of the instruments if any ever got allocated
		if (p_Instruments)
		{
			for (i = 0; i < p_Header->nInstruments; i++)
				delete p_Instruments[i];
		}
		delete [] p_Instruments;
		// Only dispose of the samples if any ever got allocated
		if (p_Samples)
		{
			for (i = 0; i < p_Header->nSamples; i++)
				delete p_Samples[i];
		}
	}
	delete [] p_Samples;
	delete p_Header;
}

stringPtr_t ModuleFile::title() const noexcept
	{ return p_Header ? stringDup(p_Header->Name) : nullptr; }

stringPtr_t ModuleFile::author() const noexcept
	{ return p_Header ? stringDup(p_Header->Author) : nullptr; }

stringPtr_t ModuleFile::remark() const noexcept
	{ return p_Header ? stringDup(p_Header->Remark) : nullptr; }

uint8_t ModuleFile::channels() const noexcept
{
	if (!p_Header)
		return 0;
	return (p_Header->MasterVolume & 0x80) ? 2 : 1;
}

void ModuleFile::aonLoadPCM(const fd_t &fd)
{
	p_PCM = new uint8_t *[nPCM];
	memset(p_PCM, 0, sizeof(uint8_t *) * nPCM);
	for (uint32_t i = 0; i < nPCM; i++)
	{
		uint32_t Length = lengthPCM[i];
		if (Length != 0)
		{
			p_PCM[i] = new uint8_t[Length];
			if (!fd.read(p_PCM[i], Length))
				throw ModuleLoaderError{E_BAD_AON};
		}
		else
			p_PCM[i] = nullptr;
	}
}

ModuleLoaderError::ModuleLoaderError(const uint32_t error) : _error(error) { }

const char *ModuleLoaderError::error() const noexcept
{
	switch (_error)
	{
		case E_BAD_S3M:
			return "Bad Scream Tracker III Module";
		case E_BAD_AON:
			return "Bad Art Of Noise Module";
		case E_BAD_FC1x:
			return "Bad Future Composer Module";
		default:
			return "Unknown error";
	}
}
