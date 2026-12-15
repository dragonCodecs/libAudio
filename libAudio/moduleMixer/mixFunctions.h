// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2010-2023 Rachel Mant <git@dragonmux.network>
// Standard mixing functions
#ifndef LIBAUDIO_MODULEMIXER_MIXFUNCTIONS_H
#define LIBAUDIO_MODULEMIXER_MIXFUNCTIONS_H 1

#include <cstdint>
#include <array>
#include <utility>

typedef void (*MixInterface)(channel_t *, int *, int *);

using samplePair_t = std::pair<int16_t, int16_t>;
template<typename T> using sampleFn_t = samplePair_t(const T *const, const uint32_t);
using storeFn_t = void(const channel_t &, int32_t *const , const int16_t, const int16_t,
	uint32_t &, uint32_t &);

inline samplePair_t monoSample(const int8_t *const buffer, const uint32_t position) noexcept
{
	const int16_t sample = static_cast<uint16_t>(buffer[position >> 16U]) << 8U;
	return {sample, sample};
}

inline samplePair_t monoSample(const int16_t *const buffer, const uint32_t position) noexcept
{
	const int16_t sample{buffer[position >> 16U]};
	return {sample, sample};
}

inline samplePair_t monoLinearSample(const int8_t *const buffer, const uint32_t position) noexcept
{
	const auto positionLow{uint8_t(position >> 8U)};
	const auto firstSample{monoSample(buffer, position).first};
	const auto secondSample{monoSample(buffer, position + (1U << 16U)).first};
	const auto sample{static_cast<int16_t>((firstSample << 7U) + (positionLow * (secondSample - firstSample)))};
	return {sample, sample};
}

inline samplePair_t monoLinearSample(const int16_t *const buffer, const uint32_t position) noexcept
{
	const auto positionLow{uint8_t(position >> 8U)};
	const auto firstSample{monoSample(buffer, position).first};
	const auto secondSample{monoSample(buffer, position + (1U << 16U)).first};
	const auto sample{static_cast<int16_t>(firstSample + ((positionLow * (secondSample - firstSample)) >> 9U))};
	return {sample, sample};
}

inline samplePair_t stereoSample(const int8_t *const buffer, const uint32_t position) noexcept
{
	const auto shiftedPosition{(position >> 16U) << 1U};
	return {
		static_cast<int16_t>(buffer[shiftedPosition + 0] << 8U),
		static_cast<int16_t>(buffer[shiftedPosition + 1] << 8U),
	};
}

inline samplePair_t stereoSample(const int16_t *const buffer, const uint32_t position) noexcept
{
	const auto shiftedPosition{(position >> 16U) << 1U};
	return {
		buffer[shiftedPosition + 0],
		buffer[shiftedPosition + 1],
	};
}

inline void storeMono(const channel_t &, int32_t *const buffer,
	const int16_t sampleL, const int16_t sampleR, uint32_t &leftVol, uint32_t &rightVol) noexcept
{
	buffer[0] += sampleR * (rightVol << 4U);
	buffer[1] += sampleL * (leftVol << 4U);
}

inline void rampMono(const channel_t &channel, int32_t *const buffer,
	const int16_t sampleL, const int16_t sampleR, uint32_t &leftVol, uint32_t &rightVol) noexcept
{
	leftVol += channel.LeftRamp;
	rightVol += channel.RightRamp;
	storeMono(channel, buffer, sampleL, sampleR, leftVol, rightVol);
}

inline void storeStereo(const channel_t &, int32_t *const buffer,
	const int16_t sampleL, const int16_t sampleR, uint32_t &leftVol, uint32_t &rightVol) noexcept
{
	buffer[0] += sampleR * (rightVol << 3U);
	buffer[1] += sampleL * (leftVol << 3U);
}

inline void rampStereo(const channel_t &channel, int32_t *const buffer,
	const int16_t sampleL, const int16_t sampleR, uint32_t &leftVol, uint32_t &rightVol) noexcept
{
	leftVol += channel.LeftRamp;
	rightVol += channel.RightRamp;
	storeStereo(channel, buffer, sampleL, sampleR, leftVol, rightVol);
}

template<typename T> inline void sampleLoop(channel_t &channel, int32_t *begin, const int32_t *const end,
	sampleFn_t<T> sample, storeFn_t store) noexcept
{
	auto position{channel.PosLo};
	const auto increment{channel.increment.iValue};
	const auto *sampleData = reinterpret_cast<T *>(channel.SampleData) + channel.Pos;
	if (channel.Sample->GetStereo())
		sampleData += channel.Pos;
	uint32_t leftVol{channel.leftVol};
	uint32_t rightVol{channel.rightVol};
	do
	{
		const auto samples{sample(sampleData, position)};
		store(channel, begin, samples.first, samples.second, leftVol, rightVol);
		begin += 2U;
		position += increment;
	}
	while (begin < end);
	channel.Pos += position >> 16U;
	channel.PosLo = position & 0xFFFFU;
	channel.leftVol = static_cast<uint8_t>(leftVol);
	channel.rightVol = static_cast<uint8_t>(rightVol);
}

// Interfaces
// Mono 8-bit
static void Mono8BitMix(channel_t *chn, int *Buff, int *BuffMax) noexcept
	{ sampleLoop<int8_t>(*chn, Buff, BuffMax, monoSample, storeMono); }
static void Mono8BitRampMix(channel_t *chn, int *Buff, int *BuffMax) noexcept
	{ sampleLoop<int8_t>(*chn, Buff, BuffMax, monoSample, rampMono); }

static void Mono8BitLinearMix(channel_t *chn, int *Buff, int *BuffMax) noexcept
	{ sampleLoop<int8_t>(*chn, Buff, BuffMax, monoLinearSample, storeMono); }
static void Mono8BitLinearRampMix(channel_t *chn, int *Buff, int *BuffMax) noexcept
	{ sampleLoop<int8_t>(*chn, Buff, BuffMax, monoLinearSample, rampMono); }

// Mono 16-bit
static void Mono16BitMix(channel_t *chn, int *Buff, int *BuffMax) noexcept
	{ sampleLoop<int16_t>(*chn, Buff, BuffMax, monoSample, storeMono); }
static void Mono16BitRampMix(channel_t *chn, int *Buff, int *BuffMax) noexcept
	{ sampleLoop<int16_t>(*chn, Buff, BuffMax, monoSample, rampMono); }

static void Mono16BitLinearMix(channel_t *chn, int *Buff, int *BuffMax) noexcept
	{ sampleLoop<int16_t>(*chn, Buff, BuffMax, monoLinearSample, storeMono); }
static void Mono16BitLinearRampMix(channel_t *chn, int *Buff, int *BuffMax) noexcept
	{ sampleLoop<int16_t>(*chn, Buff, BuffMax, monoLinearSample, rampMono); }

// Stereo 8-bit
static void Stereo8BitMix(channel_t *chn, int *Buff, int *BuffMax) noexcept
	{ sampleLoop<int8_t>(*chn, Buff, BuffMax, stereoSample, storeStereo); }
static void Stereo8BitRampMix(channel_t *chn, int *Buff, int *BuffMax) noexcept
	{ sampleLoop<int8_t>(*chn, Buff, BuffMax, stereoSample, rampStereo); }

// Stereo 16-bit
static void Stereo16BitMix(channel_t *chn, int *Buff, int *BuffMax) noexcept
	{ sampleLoop<int16_t>(*chn, Buff, BuffMax, stereoSample, storeStereo); }
static void Stereo16BitRampMix(channel_t *chn, int *Buff, int *BuffMax) noexcept
	{ sampleLoop<int16_t>(*chn, Buff, BuffMax, stereoSample, rampStereo); }

#endif /*LIBAUDIO_MODULEMIXER_MIXFUNCTIONS_H*/
