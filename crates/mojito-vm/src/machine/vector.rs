//! The lane ops: `simd.*`, `llvm.intrinsic`, `builtin.cast`, and
//! `is_run_in_comptime_interpreter`, decoded when a function loads and run
//! over the register block's bytes at the native layout.
//!
//! Each lane goes through the evaluator the VM and the folder share:
//! [`mojito_types::mlir::splat_lane`], [`mojito_types::mlir::cast_lane`],
//! and [`mojito_types::llvm_intrinsic::evaluate`]. A `bool` vector packs one
//! bit per lane ([`Shape`]), so a bitcast is a copy of the operand's bits.

use super::lanes::Shape;
use super::load::{LaneSlot, LoadedFunction, Loader, Op, Slot, register};
use super::registers::Block;
use crate::runtime::RuntimeError;
use mojito_ast::ast::Dtype;
use mojito_mir::mir::{Const, MirInstr, Reg};
use mojito_types::llvm_intrinsic::{IntrinsicFault, LlvmIntrinsic};
use mojito_types::mlir::{Lane, SimdReduction};
use mojito_types::types::{LaneMask, Ty, TyKind};

impl Loader<'_> {
    /// The lane op `instruction` is, `None` when it is no lane op.
    pub(super) fn decode_vector(
        &self,
        instruction: &MirInstr,
        loaded: &LoadedFunction,
    ) -> Option<Result<Op, String>> {
        Some(match instruction {
            MirInstr::BuiltinCast { dest, value } => self.copy(*value, *dest, loaded),
            MirInstr::IsRunInComptimeInterpreter { dest } => {
                self.decode_in_comptime_interpreter(*dest, loaded)
            }
            MirInstr::MakeSimd { dest, elems, .. } => self.decode_splat(*dest, elems, loaded),
            MirInstr::SimdCast { dest, value, .. } => self.decode_simd_cast(*dest, *value, loaded),
            MirInstr::SimdBitcast { dest, value, .. } => {
                self.decode_simd_bitcast(*dest, *value, loaded)
            }
            MirInstr::SimdShuffle {
                dest,
                value,
                other,
                mask,
            } => {
                let sources: Vec<Reg> = std::iter::once(*value).chain(*other).collect();
                self.decode_shuffle(*dest, &sources, mask, loaded)
            }
            MirInstr::SimdSelect {
                dest,
                mask,
                on_true,
                on_false,
            } => self.decode_lane_select(*dest, [*mask, *on_true, *on_false], loaded),
            MirInstr::SimdExtract { dest, value, index } => {
                self.decode_lane_extract(*dest, *value, *index, loaded)
            }
            MirInstr::SimdInsert {
                dest,
                value,
                element,
                index,
            } => self.decode_lane_insert(*dest, *value, *element, *index, loaded),
            MirInstr::SimdReduce { dest, value, op } => {
                self.decode_reduce(*op, *dest, *value, loaded)
            }
            MirInstr::CallLlvmIntrinsic {
                dest,
                intrinsic,
                args,
                ..
            } => self.decode_intrinsic(*dest, intrinsic, args, loaded),
            _ => return None,
        })
    }

    /// `simd.make` of `elements` into `dest`: one element per lane, or
    /// one element in every lane.
    pub(super) fn decode_splat(
        &self,
        dest: Reg,
        elements: &[Reg],
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let dest = self.lanes(dest, loaded)?;
        let elements = elements
            .iter()
            .map(|element| self.lanes(*element, loaded))
            .collect::<Result<Vec<_>, _>>()?;
        if elements.len() != 1 && elements.len() != dest.shape.width {
            return Err(format!(
                " of {} elements into {} lanes",
                elements.len(),
                dest.shape.width
            ));
        }
        if let Some(element) = elements.iter().find(|element| element.shape.width != 1) {
            return Err(format!(" of a {}-lane element", element.shape.width));
        }
        Ok(Op::Splat { elements, dest })
    }

    /// `simd.cast` of `value` into `dest`, lane by lane.
    pub(super) fn decode_simd_cast(
        &self,
        dest: Reg,
        value: Reg,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let (a, dest) = (self.lanes(value, loaded)?, self.lanes(dest, loaded)?);
        same_width(a, dest)?;
        Ok(Op::Cast { a, dest })
    }

    /// `simd.bitcast` of `value` into `dest`, which hold as many bits.
    pub(super) fn decode_simd_bitcast(
        &self,
        dest: Reg,
        value: Reg,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let (src, dest) = (self.lanes(value, loaded)?, self.lanes(dest, loaded)?);
        let (held, wanted) = (bits(src.shape), bits(dest.shape));
        if held != wanted || held.div_ceil(8) > dest.slot.size.min(src.slot.size) {
            return Err(format!(" of {held} bits into {wanted} bits"));
        }
        Ok(Op::Bitcast {
            src: src.slot,
            bits: held,
            dest: dest.slot,
        })
    }

    /// `simd.shuffle` into `dest` of the lanes of `sources`, laid end to
    /// end, by the closed `mask`.
    pub(super) fn decode_shuffle(
        &self,
        dest: Reg,
        sources: &[Reg],
        mask: &LaneMask,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let mask = mask
            .known()
            .ok_or_else(|| format!(" of the symbolic lane mask `{mask}`"))?;
        let sources = sources
            .iter()
            .map(|source| self.lanes(*source, loaded))
            .collect::<Result<Vec<_>, _>>()?;
        let dest = self.lanes(dest, loaded)?;
        if mask.len() != dest.shape.width {
            return Err(format!(
                " of {} lanes into {}",
                mask.len(),
                dest.shape.width
            ));
        }
        Ok(Op::Shuffle {
            sources,
            mask: mask.into(),
            dest,
        })
    }

    /// `simd.select` into `dest` of `[mask, on_true, on_false]`, by the
    /// `bool` vector `mask`.
    pub(super) fn decode_lane_select(
        &self,
        dest: Reg,
        [mask, on_true, on_false]: [Reg; 3],
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let mask_lanes = self.lanes(mask, loaded)?;
        if mask_lanes.shape.dtype != Dtype::Bool {
            return Err(format!(" by {}", self.described(mask)));
        }
        Ok(Op::LaneSelect {
            mask: mask_lanes,
            on_true: self.lanes(on_true, loaded)?,
            on_false: self.lanes(on_false, loaded)?,
            dest: self.lanes(dest, loaded)?,
        })
    }

    /// `simd.extract` of lane `index` of `value` into `dest`.
    pub(super) fn decode_lane_extract(
        &self,
        dest: Reg,
        value: Reg,
        index: Reg,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        Ok(Op::LaneExtract {
            value: self.lanes(value, loaded)?,
            index: self.lane_index(index, loaded)?,
            dest: self.lanes(dest, loaded)?,
        })
    }

    /// `simd.insert` of `element` at lane `index` of `value` into `dest`.
    pub(super) fn decode_lane_insert(
        &self,
        dest: Reg,
        value: Reg,
        element: Reg,
        index: Reg,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let (value, inserted, into) = (
            self.lanes(value, loaded)?,
            self.lanes(element, loaded)?,
            self.lanes(dest, loaded)?,
        );
        if value.slot.size != into.slot.size || inserted.shape.dtype != into.shape.dtype {
            return Err(format!(" of {}", self.described(element)));
        }
        Ok(Op::LaneInsert {
            value,
            element: inserted,
            index: self.lane_index(index, loaded)?,
            dest: into,
        })
    }

    /// `simd.reduce` by `op` of the integer or `bool` vector `value` into
    /// `dest`.
    pub(super) fn decode_reduce(
        &self,
        op: SimdReduction,
        dest: Reg,
        value: Reg,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let value = self.lanes(value, loaded)?;
        if value.shape.dtype.is_float() {
            return Err(format!(" of {}", self.described(dest)));
        }
        Ok(Op::Reduce {
            op,
            value,
            dest: self.lanes(dest, loaded)?,
        })
    }

    /// `llvm.intrinsic` over `args` of the intrinsic the name constant
    /// `intrinsic` names, its result into `dest`.
    pub(super) fn decode_intrinsic(
        &self,
        dest: Option<Reg>,
        intrinsic: &Const,
        args: &[Reg],
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let called = intrinsic
            .llvm_intrinsic()
            .ok_or_else(|| format!(" of `{intrinsic:?}`, outside the subset"))?;
        Ok(Op::Intrinsic {
            intrinsic: called,
            operands: args
                .iter()
                .map(|arg| self.lanes(*arg, loaded))
                .collect::<Result<_, _>>()?,
            results: self.intrinsic_results(dest, loaded)?,
        })
    }

    /// `is_run_in_comptime_interpreter` into `dest`.
    pub(super) fn decode_in_comptime_interpreter(
        &self,
        dest: Reg,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        Ok(Op::InComptimeInterpreter {
            dest: register(dest, loaded)
                .ok_or_else(|| format!(" into {}", self.described(dest)))?,
        })
    }

    /// The register `reg` of a lane type, with its lanes.
    pub(super) fn lanes(&self, reg: Reg, loaded: &LoadedFunction) -> Result<LaneSlot, String> {
        let shape = self
            .reg_type(reg)
            .and_then(Shape::of)
            .ok_or_else(|| format!(" over {}", self.described(reg)))?;
        Ok(LaneSlot {
            slot: register(reg, loaded).ok_or_else(|| format!(" of {}", self.described(reg)))?,
            shape,
        })
    }

    /// The register of a lane index: an `Int`, a `UInt`, or an `index`.
    fn lane_index(&self, reg: Reg, loaded: &LoadedFunction) -> Result<Slot, String> {
        register(reg, loaded)
            .filter(|slot| slot.size == 8)
            .ok_or_else(|| format!(" indexed by {}", self.described(reg)))
    }

    /// The vectors an intrinsic's result `dest` holds, as LLVM translation
    /// types it: none when the call yields nothing or its result is empty,
    /// each element of a literal struct at its offset, or the one vector.
    fn intrinsic_results(
        &self,
        dest: Option<Reg>,
        loaded: &LoadedFunction,
    ) -> Result<Vec<LaneSlot>, String> {
        let Some(dest) = dest else {
            return Ok(Vec::new());
        };
        let ty = self
            .reg_type(dest)
            .map(|ty| self.declarations.translated_intrinsic_type(ty))
            .ok_or_else(|| format!(" into {}", self.described(dest)))?;
        let whole = register(dest, loaded).ok_or_else(|| format!(" into `{ty}`"))?;
        if whole.size == 0 {
            return Ok(Vec::new());
        }
        let shape = |ty: &Ty| Shape::of(ty).ok_or_else(|| format!(" into `{ty}`"));
        let TyKind::Tuple(elements) = ty.kind() else {
            return Ok(vec![LaneSlot {
                slot: whole,
                shape: shape(&ty)?,
            }]);
        };
        let layout = self
            .layout
            .struct_layout(elements)
            .map_err(|error| format!(" into `{ty}` ({error:?})"))?;
        elements
            .iter()
            .zip(layout.offsets)
            .map(|(element, offset)| {
                let size = self
                    .layout
                    .layout_of(element)
                    .map_err(|error| format!(" into `{element}` ({error:?})"))?
                    .size;
                Ok(LaneSlot {
                    slot: Slot {
                        offset: whole.offset + offset as usize,
                        size: size as usize,
                    },
                    shape: shape(element)?,
                })
            })
            .collect()
    }
}

/// Run the lane op `op` over `registers`; `None` when `op` is no lane op.
pub(super) fn execute(op: &Op, registers: &mut Block) -> Option<Result<(), RuntimeError>> {
    Some(match op {
        Op::Splat { elements, dest } => splat(registers, elements, *dest),
        Op::Cast { a, dest } => {
            let lanes: Vec<Lane> = (0..dest.shape.width)
                .map(|index| {
                    mojito_types::mlir::cast_lane(
                        a.shape.dtype,
                        dest.shape.dtype,
                        lane_at(registers, *a, index),
                    )
                })
                .collect();
            write_lanes(registers, *dest, &lanes);
            Ok(())
        }
        Op::Bitcast { src, bits, dest } => {
            let mut bytes = vec![0; dest.size];
            let whole = bits / 8;
            bytes[..whole].copy_from_slice(&registers[src.offset..src.offset + whole]);
            if bits % 8 != 0 {
                bytes[whole] = registers[src.offset + whole] & ((1 << (bits % 8)) - 1);
            }
            registers[dest.range()].copy_from_slice(&bytes);
            Ok(())
        }
        Op::Shuffle {
            sources,
            mask,
            dest,
        } => shuffle(registers, sources, mask, *dest),
        Op::LaneSelect {
            mask,
            on_true,
            on_false,
            dest,
        } => {
            let lanes: Vec<Lane> = (0..dest.shape.width)
                .map(|index| {
                    let chosen = match lane_at(registers, *mask, index) {
                        Lane::Bool(true) => on_true,
                        _ => on_false,
                    };
                    lane_at(registers, *chosen, index)
                })
                .collect();
            write_lanes(registers, *dest, &lanes);
            Ok(())
        }
        Op::LaneExtract { value, index, dest } => {
            lane_position(registers, *index, value.shape.width).map(|index| {
                let lane = value.shape.lane(&registers[value.slot.range()], index);
                write_lanes(registers, *dest, &[lane]);
            })
        }
        Op::LaneInsert {
            value,
            element,
            index,
            dest,
        } => lane_position(registers, *index, value.shape.width).map(|index| {
            // The inserted lane holds a value when the element does; every
            // other lane keeps the vector's, as `insertelement` into poison
            // defines only the lane it writes. Padding past the lanes holds
            // no lane, so it never poisons the vector.
            let lane = lane_at(registers, *element, 0);
            let defined = registers.holds(element.slot);
            let mut held = registers.held(value.slot);
            dest.shape.set_lane(&mut held.bytes, index, lane);
            held.init[dest.shape.lane_bytes(index)].fill(defined);
            held.init[dest.shape.lanes_size()..].fill(true);
            registers.put_at(dest.slot.offset, &held);
        }),
        Op::Reduce { op, value, dest } => {
            let lanes = (0..value.shape.width).map(|index| lane_at(registers, *value, index));
            let lane = if value.shape.dtype == Dtype::Bool {
                Lane::Bool(op.reduce_bools(lanes.map(|lane| lane == Lane::Bool(true))))
            } else {
                Lane::Int(op.reduce_ints(lanes.map(|lane| match lane {
                    Lane::Int(value) => value,
                    _ => 0,
                })))
            };
            write_lanes(registers, *dest, &[lane]);
            Ok(())
        }
        Op::Intrinsic {
            intrinsic,
            operands,
            results,
        } => intrinsic_call(registers, *intrinsic, operands, results),
        _ => return None,
    })
}

/// Lane `index` of the lane register `operand`, a one-lane register's one
/// lane at every index, as a scalar operand splats.
pub(super) fn lane_at(registers: &Block, operand: LaneSlot, index: usize) -> Lane {
    let index = if operand.shape.width == 1 { 0 } else { index };
    operand.shape.lane(&registers[operand.slot.range()], index)
}

/// Write `lanes` into the lane register `dest`.
pub(super) fn write_lanes(registers: &mut Block, dest: LaneSlot, lanes: &[Lane]) {
    let bytes = dest.shape.bytes(lanes, dest.slot.size);
    registers[dest.slot.range()].copy_from_slice(&bytes);
}

/// The bits a register of `shape` holds its lanes in: one per `bool` lane,
/// the dtype's width per other lane.
const fn bits(shape: Shape) -> usize {
    shape.width * shape.dtype.bit_width() as usize
}

/// `simd.make`: each element's one lane, the vector's own dtype, in its
/// lane, or one element's in every lane.
fn splat(registers: &mut Block, elements: &[LaneSlot], dest: LaneSlot) -> Result<(), RuntimeError> {
    let lanes = elements
        .iter()
        .map(|element| {
            mojito_types::mlir::splat_lane(
                element.shape.dtype,
                dest.shape.dtype,
                lane_at(registers, *element, 0),
            )
            .map_err(|_| {
                RuntimeError::TypeError(format!(
                    "cannot splat a {} lane into a {} vector",
                    element.shape.dtype.name(),
                    dest.shape.dtype.name()
                ))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let lanes = match lanes.as_slice() {
        &[lane] => vec![lane; dest.shape.width],
        _ => lanes,
    };
    write_lanes(registers, dest, &lanes);
    Ok(())
}

/// `simd.shuffle`: lane `i` is lane `mask[i]` of the sources' lanes laid
/// end to end.
fn shuffle(
    registers: &mut Block,
    sources: &[LaneSlot],
    mask: &[usize],
    dest: LaneSlot,
) -> Result<(), RuntimeError> {
    let lanes: Vec<Lane> = sources
        .iter()
        .flat_map(|source| (0..source.shape.width).map(|index| lane_at(registers, *source, index)))
        .collect();
    let gathered = mask
        .iter()
        .map(|lane| {
            lanes.get(*lane).copied().ok_or_else(|| {
                RuntimeError::TypeError(format!(
                    "shuffle lane {lane} is out of range for {} source lanes",
                    lanes.len()
                ))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    write_lanes(registers, dest, &gathered);
    Ok(())
}

/// `llvm.intrinsic`: the shared evaluator over the operands' lanes, each
/// result vector written into its part of the result register.
fn intrinsic_call(
    registers: &mut Block,
    intrinsic: LlvmIntrinsic,
    operands: &[LaneSlot],
    results: &[LaneSlot],
) -> Result<(), RuntimeError> {
    let mismatch = || {
        RuntimeError::TypeError(format!(
            "'{}' does not take these operands",
            intrinsic.name()
        ))
    };
    let operands: Vec<_> = operands
        .iter()
        .map(|operand| {
            let lanes = (0..operand.shape.width).map(|index| lane_at(registers, *operand, index));
            (operand.shape.dtype, lanes.collect())
        })
        .collect();
    let shape = results
        .first()
        .map(|result| (result.shape.dtype, result.shape.width));
    let computed =
        mojito_types::llvm_intrinsic::evaluate(intrinsic, shape, &operands).map_err(|fault| {
            match fault {
                IntrinsicFault::Mismatch => mismatch(),
                IntrinsicFault::Trap => RuntimeError::Abort("trap".to_string()),
                IntrinsicFault::Rejected(reason) => RuntimeError::Unsupported(reason),
            }
        })?;
    if computed.len() != results.len() {
        return Err(mismatch());
    }
    for (result, (_, lanes)) in results.iter().zip(computed) {
        if lanes.len() != result.shape.width {
            return Err(mismatch());
        }
        write_lanes(registers, *result, &lanes);
    }
    Ok(())
}

/// The lane the index register `index` names among `width`, which must be
/// one of them.
fn lane_position(registers: &Block, index: Slot, width: usize) -> Result<usize, RuntimeError> {
    let position = i64::from_le_bytes(registers[index.range()].try_into().unwrap_or_default());
    usize::try_from(position)
        .ok()
        .filter(|position| *position < width)
        .ok_or_else(|| {
            RuntimeError::TypeError(format!(
                "SIMD lane index {position} out of range 0..{width}"
            ))
        })
}

/// Whether two lane registers hold as many lanes.
fn same_width(a: LaneSlot, b: LaneSlot) -> Result<(), String> {
    if a.shape.width == b.shape.width {
        Ok(())
    } else {
        Err(format!(
            " of {} lanes into {}",
            a.shape.width, b.shape.width
        ))
    }
}
