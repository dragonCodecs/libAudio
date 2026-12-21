// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2012-2023 Rachel Mant <git@dragonmux.network>
#include <substrate/promotion_helpers>
#include "genericModule.h"

using substrate::make_unique;
using substrate::make_unique_nothrow;

// NOLINTNEXTLINE(bugprone-easily-swappable-parameters)
pattern_t::pattern_t(const uint32_t _channels, const uint16_t rows, const uint32_t type) :
	Channels{_channels}, _commands{_channels}, _rows{rows}
{
	if (!_commands.valid())
		throw ModuleLoaderError{type};
}

#ifdef ENABLE_AON
pattern_t::pattern_t(const modAON_t &file, const uint32_t channels) : pattern_t{channels, 64, E_BAD_AON}
{
	using arithUInt = substrate::promoted_type_t<uint8_t>;
	const fd_t &fd = file.fd();
	for (size_t row{}; row < _rows; ++row)
	{
		for (size_t channel{}; channel < channels; ++channel)
		{
			if (row == 0)
			{
				_commands[channel] = make_unique<command_t []>(_rows);
				if (!_commands[channel])
					throw ModuleLoaderError{E_BAD_AON};
			}
			uint8_t note{};
			uint8_t sample{};
			uint8_t effect{};
			uint8_t param{};
			if (!fd.read(note) ||
				!fd.read(sample) ||
				!fd.read(effect) ||
				!fd.read(param))
				throw ModuleLoaderError{E_BAD_AON};
			const uint8_t arpIndex = ((arithUInt{sample} >> 6U) & 0x03U) | ((arithUInt{effect} >> 4U) & 0x0CU);
			_commands[channel][row].setAONNote(note);
			_commands[channel][row].setSample(sample & 0x3FU);
			_commands[channel][row].setAONArpIndex(arpIndex);
			_commands[channel][row].setAONEffect(effect & 0x3FU, param);
		}
	}
}
#endif

inline bool readInc(uint8_t &var, uint16_t &i, const uint16_t len, const fd_t &fd) noexcept
{
	if (i > len || !fd.read(var))
		return true;
	++i;
	return false;
}
