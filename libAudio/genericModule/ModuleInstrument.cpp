// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2014-2023 Rachel Mant <git@dragonmux.network>
#include <substrate/utility>
#include "genericModule.h"

using substrate::make_unique;

std::pair<uint8_t, uint8_t> ModuleInstrument::mapNote(const uint8_t note) noexcept
{
	if (note >= 254) // 0xFE and 0xFF have special meaning.
		return {note, uint8_t{0U}};
	else if (!note || note > 120)
		return {uint8_t{250U}, uint8_t{0U}}; // If we get an out of range value, return an invalid note.
	const uint8_t entry = (note - 1U) << 1U;
	uint8_t mappedNote = SampleMapping[entry];
	const uint8_t mappedSample = SampleMapping[entry + 1];
	if (mappedNote >= 128 && mappedNote < 254)
		mappedNote = 250;
	else if (mappedNote < 128)
		++mappedNote;
	return {mappedNote, mappedSample};
}

uint16_t ModuleOldInstrument::GetFadeOut() const noexcept { return FadeOut; }
bool ModuleOldInstrument::GetEnvEnabled(const envelopeType_t env) const noexcept
	{ return static_cast<uint8_t>(env) ? false : (Flags & 0x01U); }
bool ModuleOldInstrument::GetEnvLooped(const envelopeType_t env) const noexcept
	{ return static_cast<uint8_t>(env) ? false : (Flags & 0x02U); }
bool ModuleOldInstrument::GetEnvCarried(const envelopeType_t env) const noexcept
	{ return static_cast<uint8_t>(env) ? false : Envelope->GetCarried(); }
bool ModuleOldInstrument::IsPanned() const noexcept { return false; }
bool ModuleOldInstrument::HasVolume() const noexcept { return false; }
uint8_t ModuleOldInstrument::GetPanning() const noexcept { return 0; }
uint8_t ModuleOldInstrument::GetVolume() const noexcept { return 0; }
uint8_t ModuleOldInstrument::GetNNA() const noexcept { return NNA; }
uint8_t ModuleOldInstrument::GetDCT() const noexcept { return DCT_OFF; }
uint8_t ModuleOldInstrument::GetDNA() const noexcept { return DNA_NOTECUT; }

ModuleEnvelope &ModuleOldInstrument::GetEnvelope(const envelopeType_t env) const
{
	if (static_cast<uint8_t>(env))
		throw std::range_error{"instrument envelope index out of range"};
	return *Envelope;
}

uint16_t ModuleNewInstrument::GetFadeOut() const noexcept { return FadeOut; }
bool ModuleNewInstrument::IsPanned() const noexcept { return !(Panning & 128U); }
bool ModuleNewInstrument::HasVolume() const noexcept { return true; }
uint8_t ModuleNewInstrument::GetPanning() const noexcept { return (Panning & 0x7FU) << 1U; }
uint8_t ModuleNewInstrument::GetVolume() const noexcept { return Volume & 0x7FU; }
uint8_t ModuleNewInstrument::GetNNA() const noexcept { return NNA; }
uint8_t ModuleNewInstrument::GetDCT() const noexcept { return DCT; }
uint8_t ModuleNewInstrument::GetDNA() const noexcept { return DNA; }

bool ModuleNewInstrument::GetEnvEnabled(const envelopeType_t env) const noexcept
{
	if (env >= envelopeType_t::count)
		return false;
	return Envelopes[static_cast<size_t>(env)]->GetEnabled();
}

bool ModuleNewInstrument::GetEnvLooped(const envelopeType_t env) const noexcept
{
	if (env >= envelopeType_t::count)
		return false;
	return Envelopes[static_cast<size_t>(env)]->GetLooped();
}

bool ModuleNewInstrument::GetEnvCarried(const envelopeType_t env) const noexcept
{
	if (env >= envelopeType_t::count)
		return false;
	return Envelopes[static_cast<size_t>(env)]->GetCarried();
}

ModuleEnvelope &ModuleNewInstrument::GetEnvelope(const envelopeType_t env) const
{
	if (env >= envelopeType_t::count)
		throw std::range_error{"instrument envelope index out of range"};
	return *Envelopes[static_cast<size_t>(env)];
}

uint8_t ModuleEnvelope::Apply(const uint16_t currentTick) noexcept
{
	uint8_t pt = 0;
	uint8_t ret = 0;
	uint16_t n1 = 0;
	for (; pt < (nNodes - 1); ++pt)
	{
		if (currentTick <= Nodes[pt].Tick)
			break;
	}
	if (currentTick >= Nodes[pt].Tick)
		return Nodes[pt].Value;
	if (pt)
	{
		n1 = Nodes[pt - 1].Tick;
		ret = Nodes[pt - 1].Value;
	}
	uint16_t n2 = Nodes[pt].Tick;
	if (n2 > n1 && currentTick > n1)
	{
		int32_t val = currentTick - n1;
		val *= int16_t(Nodes[pt].Value) - ret;
		n2 -= n1;
		return ret + static_cast<uint8_t>(val / n2);
	}
	return ret;
}
