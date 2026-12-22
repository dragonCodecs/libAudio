// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2014-2023 Rachel Mant <git@dragonmux.network>
#include <substrate/utility>
#include "genericModule.h"

using substrate::make_unique;

uint8_t ModuleOldInstrument::GetNNA() const noexcept { return NNA; }
uint8_t ModuleOldInstrument::GetDCT() const noexcept { return DCT_OFF; }
uint8_t ModuleOldInstrument::GetDNA() const noexcept { return DNA_NOTECUT; }

uint8_t ModuleNewInstrument::GetNNA() const noexcept { return NNA; }
uint8_t ModuleNewInstrument::GetDCT() const noexcept { return DCT; }
uint8_t ModuleNewInstrument::GetDNA() const noexcept { return DNA; }
