//! Lanes over bytes: a lane register's bytes at the native layout, read
//! into the shared evaluators' [`Lane`]s and written back.
//!
//! A lane of `dtype` is held little-endian at its own width, a float lane
//! in its IEEE format, and a `bool` vector packs one bit per lane, lane 0
//! the low bit of byte 0, as `docs/native-abi.md` lays it out (a one-lane
//! `bool` is its byte's low bit).

use mojito_ast::ast::Dtype;
use mojito_types::mlir::Lane;
use mojito_types::types::{Ty, TyKind, kgen_simd_slots, lane_scalar_slots};

/// The lanes a register of a lane type holds: its dtype and width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Shape {
    pub(super) dtype: Dtype,
    pub(super) width: usize,
}

impl Shape {
    /// The shape of `ty`, a lane type of a dtype a `SIMD` lane exists of
    /// ([`Dtype::has_lane`]): a `SIMD`, its `!kgen.simd` storage, `Bool` or
    /// `i1`, `index`, or `ui8`. `None` for any other type.
    pub(super) fn of(ty: &Ty) -> Option<Self> {
        let kind = ty.kind();
        let (dtype, width) = match kind {
            TyKind::Index => (Dtype::Int, 1),
            TyKind::Ui8 => (Dtype::UInt8, 1),
            _ => {
                let (dtype, width) = kind
                    .as_simd()
                    .or_else(|| kgen_simd_slots(kind))
                    .or_else(|| lane_scalar_slots(kind))?;
                (dtype.known()?, usize::try_from(width.known()?).ok()?)
            }
        };
        dtype.has_lane().then_some(Self { dtype, width })
    }

    /// Lane `index` of `bytes`, which hold this shape.
    pub(super) fn lane(self, bytes: &[u8], index: usize) -> Lane {
        if self.dtype == Dtype::Bool {
            return Lane::Bool(bytes[index / 8] >> (index % 8) & 1 == 1);
        }
        let size = lane_size(self.dtype);
        let mut word = [0; 16];
        word[..size].copy_from_slice(&bytes[index * size..(index + 1) * size]);
        let bits = u128::from_le_bytes(word);
        match self.dtype {
            Dtype::Float16 => Lane::Float(mojito_common::float::f16_lane_from_bits(bits as u16)),
            Dtype::Float32 => Lane::Float(mojito_common::float::f32_lane_from_bits(bits as u32)),
            Dtype::Float64 => Lane::Float(f64::from_bits(bits as u64)),
            dtype => {
                let shift = 128 - 8 * size as u32;
                Lane::Int(if dtype.is_signed() {
                    ((bits << shift) as i128) >> shift
                } else {
                    bits as i128
                })
            }
        }
    }

    /// The bytes lane `index` occupies: its own, or the byte holding its
    /// bit in a `bool` vector.
    pub(super) fn lane_bytes(self, index: usize) -> std::ops::Range<usize> {
        if self.dtype == Dtype::Bool {
            return index / 8..index / 8 + 1;
        }
        let size = lane_size(self.dtype);
        index * size..(index + 1) * size
    }

    /// The bytes the lanes occupy, before any padding the layout adds: a
    /// `bool` vector packs one bit per lane.
    pub(super) fn lanes_size(self) -> usize {
        if self.dtype == Dtype::Bool {
            return self.width.div_ceil(8);
        }
        self.width * lane_size(self.dtype)
    }

    /// Write `lane` as lane `index` of `bytes`, which hold this shape. An
    /// integer lane keeps its low bytes, as the dtype wraps it.
    pub(super) fn set_lane(self, bytes: &mut [u8], index: usize, lane: Lane) {
        if self.dtype == Dtype::Bool {
            let bit = 1 << (index % 8);
            let truth = match lane {
                Lane::Bool(truth) => truth,
                Lane::Int(value) => value & 1 == 1,
                Lane::Float(value) => value != 0.0,
            };
            if truth {
                bytes[index / 8] |= bit;
            } else {
                bytes[index / 8] &= !bit;
            }
            return;
        }
        let size = lane_size(self.dtype);
        let bits: u128 = match (lane, self.dtype) {
            (Lane::Float(value), Dtype::Float16) => {
                u128::from(mojito_common::float::f16_lane_bits(value))
            }
            (Lane::Float(value), Dtype::Float32) => {
                u128::from(mojito_common::float::f32_lane_bits(value))
            }
            (Lane::Float(value), _) => u128::from(value.to_bits()),
            (Lane::Int(value), _) => value as u128,
            (Lane::Bool(value), _) => u128::from(value),
        };
        bytes[index * size..(index + 1) * size].copy_from_slice(&bits.to_le_bytes()[..size]);
    }

    /// The bytes of `lanes` in this shape, `size` bytes long.
    pub(super) fn bytes(self, lanes: &[Lane], size: usize) -> Vec<u8> {
        let mut bytes = vec![0; size];
        for (index, lane) in lanes.iter().enumerate() {
            self.set_lane(&mut bytes, index, *lane);
        }
        bytes
    }
}

/// The bytes one lane of a non-`bool` dtype takes.
const fn lane_size(dtype: Dtype) -> usize {
    mojito_native_core::layout::lane_layout(dtype).size as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(dtype: Dtype, width: usize) -> Shape {
        Shape { dtype, width }
    }

    impl Shape {
        fn lanes(self, bytes: &[u8]) -> Vec<Lane> {
            (0..self.width)
                .map(|index| self.lane(bytes, index))
                .collect()
        }
    }

    #[test]
    fn an_integer_lane_reads_back_by_its_signedness() {
        let int8 = shape(Dtype::Int8, 2);
        let bytes = int8.bytes(&[Lane::Int(-3), Lane::Int(127)], 2);
        assert_eq!(bytes, vec![0xfd, 0x7f]);
        assert_eq!(int8.lanes(&bytes), vec![Lane::Int(-3), Lane::Int(127)]);
        let uint8 = shape(Dtype::UInt8, 2);
        assert_eq!(uint8.lanes(&bytes), vec![Lane::Int(253), Lane::Int(127)]);
    }

    #[test]
    fn a_float_lane_is_held_in_its_ieee_format() {
        let float32 = shape(Dtype::Float32, 1);
        let bytes = float32.bytes(&[Lane::Float(1.5)], 4);
        assert_eq!(bytes, 1.5f32.to_le_bytes().to_vec());
        assert_eq!(float32.lane(&bytes, 0), Lane::Float(1.5));
        let float64 = shape(Dtype::Float64, 1);
        let bytes = float64.bytes(&[Lane::Float(-0.25)], 8);
        assert_eq!(float64.lane(&bytes, 0), Lane::Float(-0.25));
    }

    #[test]
    fn a_bool_vector_packs_one_bit_per_lane() {
        let mask = shape(Dtype::Bool, 4);
        let lanes = [
            Lane::Bool(true),
            Lane::Bool(false),
            Lane::Bool(true),
            Lane::Bool(true),
        ];
        let bytes = mask.bytes(&lanes, 4);
        assert_eq!(bytes, vec![0b1101, 0, 0, 0]);
        assert_eq!(mask.lanes(&bytes), lanes.to_vec());
        assert_eq!(shape(Dtype::Bool, 1).lane(&[2], 0), Lane::Bool(false));
    }

    #[test]
    fn a_bool_vector_register_holds_its_lanes_in_its_packed_bytes() {
        use super::super::load::{LaneSlot, Slot};
        let slot = Slot { offset: 8, size: 4 };
        let mask = LaneSlot {
            slot,
            shape: shape(Dtype::Bool, 4),
        };
        assert_eq!(mask.lanes(), Slot { offset: 8, size: 1 });
        let int8 = LaneSlot {
            slot,
            shape: shape(Dtype::Int8, 4),
        };
        assert_eq!(int8.lanes(), slot);
    }

    #[test]
    fn a_lane_type_has_its_shape() {
        assert_eq!(Shape::of(&Ty::int()), Some(shape(Dtype::Int, 1)));
        assert_eq!(Shape::of(&Ty::bool()), Some(shape(Dtype::Bool, 1)));
        assert_eq!(Shape::of(&TyKind::Index.into()), Some(shape(Dtype::Int, 1)));
        assert_eq!(Shape::of(&Ty::none_type()), None);
    }
}
