* SPDX-License-Identifier: BSD-3-Clause
* SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>
	.arch 68000

	.text
	.global _start
	.func _start

_start:
	* Define the 3 entrypoints to this SNDH
	bra.w init
	bra.w deinit
	bra.w play
	* SNDH headers - start by marking it as a valid file
	.ascii "SNDH"
	* Define there to be one tune
	.asciz "##01"
	* Set the default tune number to a value, it doesn't have to make sense
	.asciz "!#02"
	* Define a subtune name
	.ascii "#!SN"
	.asciz "bleep bloop"
	* Define that we'll play 250 frames
	.ascii "FRMS"
	dc.l 250
	* Flags bytes
	.ascii "FLAG"
	* Timer A, STe, YM2149, 50kHz DMA, Blitter, Stereo
	.asciz "~aey3BS"
	* End the SNDH header
	.ascii "HDNS"
	.even

init:
	rts

deinit:
	rts

play:
	rts
