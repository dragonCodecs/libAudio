use std::fmt::Debug;

use num_traits::Num;
use pest::Parser;
use pest_derive::Parser;

/// This is being parsed expecting this layout:
/// ┏━━━━━━━━━┳━━━━━━━━━━━━━┳━━━━━━━━━━━━━┳━━━━━━━━━━━┳━━━━━━━━━━━━┓
/// ┃ Address ┃ Instruction ┃ Disassembly ┃ Inputs?   ┃ Outputs?   ┃
/// ┣━━━━━━━━━╋━━━━━━━━━━━━━╋━━━━━━━━━━━━━╋━━━━━━━━━━━╋━━━━━━━━━━━━┫
/// ┃ 0x10000 ┃ [d2 01]     ┃ "Add D1,D1" ┃ D1 = 100  ┃ D1 = 0xC8  ┃
/// ┗━━━━━━━━━┻━━━━━━━━━━━━━┻━━━━━━━━━━━━━┻━━━━━━━━━━━┻━━━━━━━━━━━━┛
/// Entries marked ? are optional
/// Any number field can be either a hexidecimal or decimal value.
/// Hexidecimal values must be prefixed by 0x
#[derive(Parser)]
#[grammar = "fuzzing/inst.pest"]
pub(crate) struct InstParser;

#[derive(Debug, Default)]
pub(crate) enum FuzzerValueSize
{
	#[default]
	Byte,
	Word,
	Long,
}

impl TryFrom<&str> for FuzzerValueSize
{
	type Error = &'static str;

	fn try_from(value: &str) -> Result<Self, Self::Error>
	{
		match value {
			"B" => Ok(FuzzerValueSize::Byte),
			"W" => Ok(FuzzerValueSize::Word),
			"L" => Ok(FuzzerValueSize::Long),
			_ => Err("Failed to parse"),
		}
	}
}

#[derive(Debug)]
pub(crate) struct FuzzerRegisterValue
{
	pub(crate) register: String,
	pub(crate) value: u32,
}

#[derive(Debug)]
pub(crate) struct FuzzerAddressValue
{
	pub(crate) address: u32,
	pub(crate) value: u32,
	pub(crate) value_size: FuzzerValueSize,
}

#[derive(Debug)]
pub(crate) enum FuzzerValue
{
	Register(FuzzerRegisterValue),
	Address(FuzzerAddressValue),
}

#[derive(Default, Debug)]
pub(crate) struct FuzzerInstruction
{
	pub(crate) address: u32,
	pub(crate) instruction: u16,
	pub(crate) disassembly: String,
	pub(crate) immediate: Option<Vec<u8>>,
	pub(crate) inputs: Vec<FuzzerValue>,
	pub(crate) outputs: Vec<FuzzerValue>,
}

pub(crate) fn parse_inst_stream(stream: &str) -> Vec<FuzzerInstruction>
{
	fn parse_number_value<T: Num>(value: &str) -> T
	where
		<T as Num>::FromStrRadixErr: Debug,
	{
		let mut radix: u32 = 10;
		let mut value = value.trim().to_string();
		if value.starts_with("0x") {
			// hexadecimal
			value = value[2..].replace(" ", "");
			radix = 16;
		}
		T::from_str_radix(&value, radix).expect(&value)
	}

	let parsed_file = InstParser::parse(Rule::file, stream)
		.expect("unsuccessful parse") // unwrap the parse result
		.next()
		.unwrap(); // get and unwrap the `file` rule; never fails

	let mut instructions = Vec::new();
	for inst in parsed_file.into_inner() {
		// The structure goes file > instruction > ...
		match inst.as_rule() {
			Rule::instruction => {
				let mut instruction = FuzzerInstruction::default();
				let mut parsed_inputs = Vec::new();
				let mut parsed_outputs = Vec::new();
				for inst_part in inst.into_inner() {
					match inst_part.as_rule() {
						Rule::address => {
							let value = inst_part.as_str().trim();
							instruction.address = parse_number_value(value);
						},
						Rule::inst => {
							instruction.instruction =
								u16::from_str_radix(&inst_part.as_str().replace(" ", "")[0..4], 16).unwrap();
							// We have some!
							if inst_part.as_str().chars().count() > 4 {
								instruction.immediate = Some(
									inst_part.as_str().replace(" ", "")[4..]
										.chars()
										.collect::<Vec<char>>()
										.chunks(2)
										.map(|s| u8::from_str_radix(&s.iter().collect::<String>(), 16).unwrap())
										.collect(),
								);
							}
						},
						Rule::dissassembly => instruction.disassembly = inst_part.as_str().to_string(),
						Rule::inputs => {
							for inputs in inst_part.into_inner() {
								match inputs.as_rule() {
									Rule::register_value_pair => {
										let mut inner_inputs = inputs.into_inner();
										let register = inner_inputs.next().unwrap().as_str().to_string();
										let register_value = parse_number_value(inner_inputs.next().unwrap().as_str());
										let register_pair = FuzzerRegisterValue {
											register,
											value: register_value,
										};
										parsed_inputs.push(FuzzerValue::Register(register_pair));
									},
									Rule::address_value_pair => {
										let mut inner_inputs = inputs.into_inner();
										let address = parse_number_value(inner_inputs.next().unwrap().as_str());
										let potentially_size = inner_inputs.next().unwrap();
										let address_value: u32;
										let value_size: FuzzerValueSize;
										if potentially_size.as_rule() == Rule::field_size {
											value_size = potentially_size.as_str().try_into().unwrap();
											address_value = parse_number_value(inner_inputs.next().unwrap().as_str());
										} else {
											value_size = Default::default();
											address_value = parse_number_value(potentially_size.as_str());
										}
										let address_pair = FuzzerAddressValue {
											address,
											value: address_value,
											value_size,
										};
										parsed_inputs.push(FuzzerValue::Address(address_pair));
									},
									_ => unreachable!(),
								}
							}
						},
						Rule::outputs => {
							for outputs in inst_part.into_inner() {
								match outputs.as_rule() {
									Rule::register_value_pair => {
										let mut inner_outputs = outputs.into_inner();
										let register = inner_outputs.next().unwrap().as_str().to_string();
										let register_value = parse_number_value(inner_outputs.next().unwrap().as_str());
										let register_pair = FuzzerRegisterValue {
											register,
											value: register_value,
										};
										parsed_outputs.push(FuzzerValue::Register(register_pair));
									},
									Rule::address_value_pair => {
										let mut inner_outputs = outputs.into_inner();
										let address = parse_number_value(inner_outputs.next().unwrap().as_str());
										let potentially_size = inner_outputs.next().unwrap();
										let address_value: u32;
										let value_size: FuzzerValueSize;
										if potentially_size.as_rule() == Rule::field_size {
											value_size = potentially_size.as_str().try_into().unwrap();
											address_value = parse_number_value(inner_outputs.next().unwrap().as_str());
										} else {
											value_size = Default::default();
											address_value = parse_number_value(potentially_size.as_str());
										}
										let address_pair = FuzzerAddressValue {
											address,
											value: address_value,
											value_size,
										};
										parsed_outputs.push(FuzzerValue::Address(address_pair));
									},
									_ => unreachable!(),
								}
							}
						},
						_ => unreachable!(),
					}
				}
				instruction.inputs = parsed_inputs;
				instruction.outputs = parsed_outputs;
				instructions.push(instruction);
			},
			Rule::comment | Rule::EOI => {},
			_ => unreachable!(),
		}
	}
	instructions
}
