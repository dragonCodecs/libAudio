// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2012-2023 Rachel Mant <git@dragonmux.network>
#ifndef LIBAUDIO_MODULEMIXER_MIXFUNCTIONTABLES_H
#define LIBAUDIO_MODULEMIXER_MIXFUNCTIONTABLES_H

#include "mixFunctions.h"

#define MIX_RAMP		0x01
#define MIX_STEREO		0x02
#define MIX_16BIT		0x04

const std::array<MixInterface, 16> MixFunctionTable
{{
	//// 8-bit ////
	// Mono
	Mono8BitMix, Mono8BitRampMix,
	// Stereo
	Stereo8BitMix, Stereo8BitRampMix,
	//// 16-bit ////
	Mono16BitMix, Mono16BitRampMix,
	// Stereo
	Stereo16BitMix, Stereo16BitRampMix,
}};

#endif /*LIBAUDIO_MODULEMIXER_MIXFUNCTIONTABLES_H*/
