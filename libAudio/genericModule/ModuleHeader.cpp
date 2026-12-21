// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2012-2023 Rachel Mant <git@dragonmux.network>
#include "genericModule.h"

using substrate::make_unique;
using substrate::make_managed;

// Default initalise key fields
ModuleHeader::ModuleHeader() noexcept { Volumes.fill(64); }

#ifdef ENABLE_AON
ModuleHeader::ModuleHeader(const modAON_t &file) : ModuleHeader{}
{
	std::array<char, 4> magic1{};
	std::array<char, 4> blockName{};
	std::array<char, 42> magic2{};
	uint32_t blockLen = 0;
	uint8_t Const{};
	const fd_t &fd = file.fd();

	if (!fd.read(magic1) ||
		!fd.read(magic2) ||
		memcmp(magic1.data(), "AON", 3) != 0 ||
		(magic1[3] != '4' && magic1[3] != '8') ||
		memcmp(magic2.data(), "artofnoise by bastian spiegel (twice/lego)", 42) != 0 ||
		!fd.read(blockName) ||
		memcmp(blockName.data(), "NAME", 4) != 0 ||
		!fd.readBE(blockLen))
		throw ModuleLoaderError{E_BAD_AON};
	nChannels = magic1[3] - '0';
	Name = make_unique<char []>(blockLen + 1);
	if (!Name ||
		!fd.read(Name, blockLen))
		throw ModuleLoaderError{E_BAD_AON};
	Name[blockLen] = 0;
	if (!fd.read(blockName) ||
		memcmp(blockName.data(), "AUTH", 4) != 0 ||
		!fd.readBE(blockLen))
		throw ModuleLoaderError{E_BAD_AON};
	Author = make_unique<char []>(blockLen + 1);
	if (!Author ||
		!fd.read(Author, blockLen))
		throw ModuleLoaderError{E_BAD_AON};
	Author[blockLen] = 0;
	if (!fd.read(blockName) ||
		memcmp(blockName.data(), "DATE", 4) != 0 ||
		!fd.readBE(blockLen) ||
		!fd.seekRel(blockLen) ||
		!fd.read(blockName) ||
		memcmp(blockName.data(), "RMRK", 4) != 0 ||
		!fd.readBE(blockLen))
		throw ModuleLoaderError{E_BAD_AON};
	else if (blockLen)
	{
		Remark = make_unique<char []>(blockLen + 1);
		if (!fd.read(Remark, blockLen))
			throw ModuleLoaderError{E_BAD_AON};
		Remark[blockLen] = 0;
	}
	else
		Remark = nullptr;
	if (!fd.read(blockName) ||
		memcmp(blockName.data(), "INFO", 4) != 0 ||
		!fd.readBE(blockLen) ||
		!fd.read(Const) ||
		blockLen != 4 ||
		Const != 0x34 ||
		!fd.read(Const))
		throw ModuleLoaderError{E_BAD_AON};
	nOrders = Const;
	if (!fd.read(Const))
		throw ModuleLoaderError{E_BAD_AON};
	RestartPos = Const;
	if (!fd.read(Const) ||
		// Skip over the arpeggio table..
		!fd.read(blockName) ||
		memcmp(blockName.data(), "ARPG", 4) != 0 ||
		!fd.readBE(blockLen) ||
		blockLen != 64)
		throw ModuleLoaderError{E_BAD_AON};
	for (size_t i{}; i < 16; ++i)
	{
		for (size_t j{}; j < 4; ++j)
		{
			if (!fd.read(ArpTable[i][j]))
				throw ModuleLoaderError{E_BAD_AON};
		}
	}
	if (ArpTable[0][0] != 0 || ArpTable[0][1] != 0 ||
		ArpTable[0][2] != 0 || ArpTable[0][3] != 0)
		throw ModuleLoaderError{E_BAD_AON};
	else if (!fd.read(blockName) ||
		memcmp(blockName.data(), "PLST", 4) != 0 ||
		!fd.readBE(blockLen))
		throw ModuleLoaderError{E_BAD_AON};
	// If odd number of orders
	if ((nOrders & 1U) != 0)
		// Get rid of the fill byte from the count
		blockLen--;
	Orders = make_unique<uint8_t []>(nOrders);
	if (blockLen != nOrders || !Orders)
		throw ModuleLoaderError{E_BAD_AON};
	for (uint16_t i = 0; i < nOrders; i++)
	{
		if (!fd.read(Orders[i]))
			throw ModuleLoaderError{E_BAD_AON};
	}
	// If odd read length, read the fill byte
	if ((blockLen & 1U) != 0 &&
		!fd.read(Const))
		throw ModuleLoaderError{E_BAD_AON};
}
#endif // ENABLE_AON

#ifdef ENABLE_FC1x
ModuleHeader::ModuleHeader(const modFC1x_t &file) : ModuleHeader{}
{
	std::array<char, 4> fc1xMagic;
	const fd_t &fd = file.fd();

	if (!fd.read(fc1xMagic) ||
		(memcmp(fc1xMagic.data(), "SMOD", 4) != 0 &&
		memcmp(fc1xMagic.data(), "FC14", 4) != 0) ||
		!fd.read(SeqLength) ||
		!fd.read(PatternOffs) ||
		!fd.read(PatLength) ||
		!fd.read(FrequenciesOffs) ||
		!fd.read(FrequenciesLength) ||
		!fd.read(VolumeOffs) ||
		!fd.read(VolumeLength) ||
		!fd.read(SampleOffs) ||
		!fd.read(SampleLength))
		throw ModuleLoaderError{E_BAD_FC1x};
}
#endif
