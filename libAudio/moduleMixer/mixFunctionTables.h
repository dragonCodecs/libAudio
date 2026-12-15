// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2012-2023 Rachel Mant <git@dragonmux.network>
#ifndef LIBAUDIO_MODULEMIXER_MIXFUNCTIONTABLES_H
#define LIBAUDIO_MODULEMIXER_MIXFUNCTIONTABLES_H

#include "mixFunctions.h"

#define MIX_NOSRC		0x00
#define MIX_RAMP		0x01
#define MIX_LINEARSRC	0x02
#define MIX_HQSRC		0x04
#define MIX_STEREO		0x08
#define MIX_16BIT		0x10

const std::array<MixInterface, 32> MixFunctionTable
{{
	//// 8-bit ////
	// Mono
	// Non filtering functions
	Mono8BitMix, Mono8BitRampMix, Mono8BitLinearMix, Mono8BitLinearRampMix,
	Mono8BitHQMix, Mono8BitHQRampMix, NULL, NULL,
	// Stereo
	// Non filtering functions
	Stereo8BitMix, Stereo8BitRampMix, NULL, NULL,
	NULL, NULL, NULL, NULL,
	//// 16-bit ////
	// Non filtering functions
	Mono16BitMix, Mono16BitRampMix, Mono16BitLinearMix, Mono16BitLinearRampMix,
	Mono16BitHQMix, Mono16BitHQRampMix, NULL, NULL,
	// Stereo
	// Non filtering functions
	Stereo16BitMix, Stereo16BitRampMix, NULL, NULL,
	NULL, NULL, NULL, NULL,
}};

#endif /*LIBAUDIO_MODULEMIXER_MIXFUNCTIONTABLES_H*/
