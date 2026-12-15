// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: 2026 Rachel Mant <git@dragonmux.network>

use super::super::{fine_linear_slide_down_period, fine_linear_slide_up_period, linear_slide_down, linear_slide_up};

const LINEAR_SLIDE_UP_TABLE: [u32; 256] = [
	65536, 65773, 66010, 66249, 66489, 66729, 66971, 67213, 67456, 67700, 67945, 68190, 68437, 68685, 68933, 69182,
	69432, 69684, 69936, 70189, 70442, 70697, 70953, 71209, 71467, 71725, 71985, 72245, 72507, 72769, 73032, 73296,
	73561, 73827, 74094, 74362, 74631, 74901, 75172, 75444, 75717, 75991, 76265, 76541, 76818, 77096, 77375, 77655,
	77935, 78217, 78500, 78784, 79069, 79355, 79642, 79930, 80219, 80509, 80800, 81093, 81386, 81680, 81976, 82272,
	82570, 82868, 83168, 83469, 83771, 84074, 84378, 84683, 84989, 85297, 85605, 85915, 86225, 86537, 86850, 87164,
	87480, 87796, 88113, 88432, 88752, 89073, 89395, 89718, 90043, 90369, 90695, 91023, 91353, 91683, 92015, 92347,
	92681, 93017, 93353, 93691, 94029, 94370, 94711, 95053, 95397, 95742, 96088, 96436, 96785, 97135, 97486, 97839,
	98193, 98548, 98904, 99262, 99621, 99981, 100343, 100706, 101070, 101435, 101802, 102170, 102540, 102911, 103283,
	103657, 104031, 104408, 104785, 105164, 105545, 105926, 106309, 106694, 107080, 107467, 107856, 108246, 108637,
	109030, 109425, 109820, 110217, 110616, 111016, 111418, 111821, 112225, 112631, 113038, 113447, 113857, 114269,
	114682, 115097, 115514, 115931, 116351, 116771, 117194, 117618, 118043, 118470, 118898, 119328, 119760, 120193,
	120628, 121064, 121502, 121941, 122382, 122825, 123269, 123715, 124162, 124611, 125062, 125514, 125968, 126424,
	126881, 127340, 127801, 128263, 128727, 129192, 129660, 130129, 130599, 131072, 131546, 132021, 132499, 132978,
	133459, 133942, 134426, 134912, 135400, 135890, 136381, 136875, 137370, 137866, 138365, 138865, 139368, 139872,
	140378, 140885, 141395, 141906, 142419, 142935, 143451, 143970, 144491, 145014, 145538, 146064, 146593, 147123,
	147655, 148189, 148725, 149263, 149803, 150344, 150888, 151434, 151982, 152531, 153083, 153637, 154192, 154750,
	155310, 155871, 156435, 157001, 157569, 158138, 158710, 159284, 159860, 160439, 161019, 161601, 162186, 162772,
	163361, 163952, 164545,
];

const FINE_LINEAR_SLIDE_UP_TABLE: [u32; 16] = [
	65536, 65595, 65654, 65714, 65773, 65832, 65892, 65951, 66011, 66071, 66130, 66190, 66250, 66309, 66369, 66429,
];

const LINEAR_SLIDE_DOWN_TABLE: [u32; 256] = [
	65535, 65299, 65064, 64830, 64596, 64363, 64131, 63900, 63670, 63440, 63212, 62984, 62757, 62531, 62305, 62081,
	61857, 61634, 61412, 61191, 60970, 60751, 60532, 60314, 60096, 59880, 59664, 59449, 59235, 59021, 58809, 58597,
	58385, 58175, 57965, 57757, 57548, 57341, 57134, 56928, 56723, 56519, 56315, 56112, 55910, 55709, 55508, 55308,
	55108, 54910, 54712, 54515, 54318, 54123, 53928, 53733, 53540, 53347, 53154, 52963, 52772, 52582, 52392, 52204,
	52015, 51828, 51641, 51455, 51270, 51085, 50901, 50717, 50535, 50353, 50171, 49990, 49810, 49631, 49452, 49274,
	49096, 48919, 48743, 48567, 48392, 48218, 48044, 47871, 47698, 47526, 47355, 47185, 47014, 46845, 46676, 46508,
	46340, 46173, 46007, 45841, 45676, 45511, 45347, 45184, 45021, 44859, 44697, 44536, 44376, 44216, 44056, 43898,
	43740, 43582, 43425, 43268, 43112, 42957, 42802, 42648, 42494, 42341, 42189, 42037, 41885, 41734, 41584, 41434,
	41285, 41136, 40988, 40840, 40693, 40546, 40400, 40254, 40109, 39965, 39821, 39677, 39534, 39392, 39250, 39108,
	38967, 38827, 38687, 38548, 38409, 38270, 38132, 37995, 37858, 37722, 37586, 37450, 37315, 37181, 37047, 36913,
	36780, 36648, 36516, 36384, 36253, 36122, 35992, 35862, 35733, 35604, 35476, 35348, 35221, 35094, 34968, 34842,
	34716, 34591, 34466, 34342, 34218, 34095, 33972, 33850, 33728, 33606, 33485, 33364, 33244, 33124, 33005, 32886,
	32768, 32649, 32532, 32415, 32298, 32181, 32065, 31950, 31835, 31720, 31606, 31492, 31378, 31265, 31152, 31040,
	30928, 30817, 30706, 30595, 30485, 30375, 30266, 30157, 30048, 29940, 29832, 29724, 29617, 29510, 29404, 29298,
	29192, 29087, 28982, 28878, 28774, 28670, 28567, 28464, 28361, 28259, 28157, 28056, 27955, 27854, 27754, 27654,
	27554, 27455, 27356, 27257, 27159, 27061, 26964, 26866, 26770, 26673, 26577, 26481, 26386, 26291, 26196, 26102,
];

const FINE_LINEAR_SLIDE_DOWN_TABLE: [u32; 16] = [
	65535, 65477, 65418, 65359, 65300, 65241, 65182, 65123, 65065, 65006, 64947, 64888, 64830, 64772, 64713, 64654,
];

#[test]
fn calc_linear_slide_up()
{
	// For each possible slide value
	for (idx, &table_value) in LINEAR_SLIDE_UP_TABLE.iter().enumerate() {
		// Compute the slide with the fixed point implementation
		let slide = linear_slide_up(idx as u8);
		// If it's not a perfect match, determine how off we are
		if slide != table_value {
			let delta = table_value.wrapping_sub(slide) as i32;
			// if the match is within 2, we're happy
			if (-2..=2).contains(&delta) {
				println!("{idx} - Warning: {slide} != {table_value} but within error margin");
			} else {
				assert_eq!(slide, table_value);
			}
		}
	}
}

#[test]
fn calc_fine_linear_slide_up()
{
	// For each possibe slide value
	for (idx, &table_value) in FINE_LINEAR_SLIDE_UP_TABLE.iter().enumerate() {
		// Compute the slide with the fixed point implementation, undoing the final scaling and rounding step
		let slide = (fine_linear_slide_up_period(32768, idx as u8) * 2) - 1;
		// If it's not a perfect match, determine how off we are
		if slide != table_value {
			let delta = table_value.wrapping_sub(slide) as i32;
			// if the match is within 2, we're happy
			if (-2..=2).contains(&delta) {
				println!("{idx} - Warning: {slide} != {table_value} but within error margin");
			} else {
				assert_eq!(slide, table_value);
			}
		}
	}
}

#[test]
fn calc_linear_slide_down()
{
	// For each possible slide value
	for (idx, &table_value) in LINEAR_SLIDE_DOWN_TABLE.iter().enumerate() {
		// Compute the slide with the fixed point implementation
		let slide = linear_slide_down(idx as u8);
		// If it's not a perfect match, determine how off we are
		if slide != table_value {
			let delta = table_value.wrapping_sub(slide) as i32;
			// if the match is within 2, we're happy
			if (-2..=2).contains(&delta) {
				println!("{idx} - Warning: {slide} != {table_value} but within error margin");
			} else {
				assert_eq!(slide, table_value);
			}
		}
	}
}

#[test]
fn calc_fine_linear_slide_down()
{
	// For each possibe slide value
	for (idx, &table_value) in FINE_LINEAR_SLIDE_DOWN_TABLE.iter().enumerate() {
		// Compute the slide with the fixed point implementation, undoing the final scaling and rounding step
		let slide = (fine_linear_slide_down_period(32768, idx as u8) * 2) - 1;
		// If it's not a perfect match, determine how off we are
		if slide != table_value {
			let delta = table_value.wrapping_sub(slide) as i32;
			// if the match is within 2, we're happy
			if (-2..=2).contains(&delta) {
				println!("{idx} - Warning: {slide} != {table_value} but within error margin");
			} else {
				assert_eq!(slide, table_value);
			}
		}
	}
}
