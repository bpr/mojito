//! Copies of `Variant` storage written as the copy constructors of its
//! alternatives' payloads.
//!
//! Upstream leaves no copy for a backend to run by type:
//! `_DefaultVariantStorage.__init__(copy=)` copies the storage bit for bit
//! where every alternative is `IsTriviallyCopyable`, and otherwise sets the
//! discriminant and, under a test of it against each alternative, writes
//! that alternative's copy in place (`unsafe_write(copy=)` through
//! `pop.variant.bitcast`). The elaborator runs this on each instance once
//! its lifecycle calls are named: a `value.copy` or `var.use copy` of
//! `Variant` storage that names no constructor and whose copy runs code
//! becomes a `variant.is` switch whose arm per alternative is the
//! [`MirInstr::VariantCopy`] naming that alternative's `__copyinit__`. The
//! last alternative takes the switch's fall-through, which upstream's loop
//! leaves unreachable.

use super::{
    MirBlock, MirFunction, MirInstr, MirPlace, MirTerm, Reg, UseMode, VarId, fresh_register,
    instruction_regions_mut, unlocated,
};
use mojito_common::token::SourceSpan;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyKind, VariantIndex};

/// What [`expand_by_type_copies`] asks of the elaborator about a type.
pub trait CopyParts {
    /// Whether copying a value of `ty` runs no code, so it is a bit copy,
    /// as upstream's `IsTriviallyCopyable` answers.
    fn copy_runs_no_code(&mut self, ty: &Ty) -> bool;
    /// The copy constructor instance of the struct `ty`, demanded, or
    /// `None` when it has none.
    fn copy_constructor(&mut self, ty: &Ty) -> Option<SymbolRef>;
}

/// Replace every copy of `Variant` storage in `function`, its regions
/// too, that names no constructor and whose copy runs code by a switch
/// over its alternatives' named payload copies.
///
/// A copy one of whose alternatives runs code in its copy but names no
/// constructor stays, and concrete verification refuses it.
pub fn expand_by_type_copies(function: &mut MirFunction, parts: &mut dyn CopyParts) {
    let mut body = std::mem::take(&mut function.body);
    expand_block(&mut body, function, parts);
    function.body = body;
}

/// The instructions copying the register `source` of type `ty` into
/// `dest` by its parts.
///
/// `None` for a copy that stays: of no `Variant` storage, of storage whose
/// copy runs no code, or of storage an alternative of which runs code in
/// its copy but names no constructor.
///
/// It is how [`expand_by_type_copies`] writes one copy naming no
/// constructor: the `variant.is` switch over the alternatives' payload
/// copies, every register minted in `function`.
pub fn copy_storage_by_parts(
    function: &mut MirFunction,
    dest: Reg,
    source: Reg,
    ty: &Ty,
    parts: &mut dyn CopyParts,
) -> Option<Vec<MirInstr>> {
    expand_copy(dest, Source::Reg(source), ty, function, parts)
}

/// What a copy reads: an owned register or a whole slot.
#[derive(Clone, Copy)]
enum Source {
    Reg(Reg),
    Var(VarId),
}

/// Expand the copies of `block` and of its regions.
fn expand_block(block: &mut MirBlock, function: &mut MirFunction, parts: &mut dyn CopyParts) {
    let instructions = std::mem::take(&mut block.instrs);
    block.instrs = Vec::with_capacity(instructions.len());
    for mut instruction in instructions {
        for region in instruction_regions_mut(&mut instruction) {
            expand_block(region, function, parts);
        }
        let (dest, source, ty) = match &*instruction {
            MirInstr::CopyValue {
                dest,
                value,
                constructor: None,
            } => (
                *dest,
                Source::Reg(*value),
                function.reg_types.get(&value.0).cloned(),
            ),
            MirInstr::UseVar {
                dest,
                var,
                mode: UseMode::Copy,
                constructor: None,
            } => (*dest, Source::Var(*var), function.var_tys.get(var).cloned()),
            _ => {
                block.instrs.push(instruction);
                continue;
            }
        };
        match ty.and_then(|ty| expand_copy(dest, source, &ty, function, parts)) {
            Some(expansion) => block.instrs.extend(instruction.replacing(expansion)),
            None => block.instrs.push(instruction),
        }
    }
}

/// [`copy_storage_by_parts`] of a register or a slot.
fn expand_copy(
    dest: Reg,
    source: Source,
    ty: &Ty,
    function: &mut MirFunction,
    parts: &mut dyn CopyParts,
) -> Option<Vec<MirInstr>> {
    if !matches!(ty.kind(), TyKind::Variant(_)) || parts.copy_runs_no_code(ty) {
        return None;
    }
    copy_variant(dest, source, ty, function, parts)
}

/// The instructions copying `source`, `Variant` storage of type `ty`, into
/// `dest`, as `_DefaultVariantStorage.__init__(copy=)` does: the storage
/// read once, then, for each alternative but the last, a `variant.is` test
/// of it whose arm copies its payload, the last alternative's copy in the
/// final fall-through. `None` when an alternative whose copy runs code has
/// no constructor to name.
fn copy_variant(
    dest: Reg,
    source: Source,
    ty: &Ty,
    function: &mut MirFunction,
    parts: &mut dyn CopyParts,
) -> Option<Vec<MirInstr>> {
    let TyKind::Variant(alternatives) = ty.kind() else {
        return None;
    };
    let constructors = alternatives
        .iter()
        .map(|alternative| {
            let constructor = parts.copy_constructor(alternative);
            (constructor.is_some() || parts.copy_runs_no_code(alternative)).then_some(constructor)
        })
        .collect::<Option<Vec<_>>>()?;
    if constructors.is_empty() {
        return None;
    }
    let span = function.spans.0.get(&dest.0).map(|(span, _)| span.clone());
    let mut out = Vec::new();
    let storage = match source {
        Source::Reg(reg) => reg,
        Source::Var(var) => {
            let storage = fresh_register(function, ty.clone(), span.as_ref());
            out.push(MirInstr::LoadPlace {
                dest: storage,
                place: MirPlace::root(var, Some(ty.clone())),
            });
            storage
        }
    };
    let switch = Switch {
        storage,
        ty,
        constructors: &constructors,
        span: span.as_ref(),
    };
    out.extend(switch.from(0, dest, function));
    Some(out)
}

/// The tag switch copying the payload of `storage`, `Variant` storage of
/// type `ty`, each alternative's copy naming its entry of
/// `constructors`.
struct Switch<'s> {
    storage: Reg,
    ty: &'s Ty,
    constructors: &'s [Option<SymbolRef>],
    span: Option<&'s SourceSpan>,
}

impl Switch<'_> {
    /// The instructions defining `result` as the copy when the storage
    /// holds an alternative from `first` on: the payload copy of the last
    /// alternative, or a `variant.is` test of `first` whose arm copies its
    /// payload and whose fall-through is the switch from the next.
    fn from(&self, first: usize, result: Reg, function: &mut MirFunction) -> Vec<MirInstr> {
        if first + 1 >= self.constructors.len() {
            return vec![self.payload_copy(result, first)];
        }
        let cond = fresh_register(function, Ty::bool(), self.span);
        let copied = fresh_register(function, self.ty.clone(), self.span);
        let rest = fresh_register(function, self.ty.clone(), self.span);
        let fall_through = self.from(first + 1, rest, function);
        vec![
            MirInstr::VariantIs {
                dest: cond,
                variant: self.storage,
                index: VariantIndex::Known(first),
            },
            MirInstr::If {
                results: vec![result],
                cond,
                then: Box::new(MirBlock {
                    instrs: vec![self.payload_copy(copied, first).into()],
                    term: MirTerm::Yield(vec![copied]),
                }),
                elifs: Vec::new(),
                else_args: Vec::new(),
                orelse: Box::new(MirBlock {
                    instrs: unlocated(fall_through),
                    term: MirTerm::Yield(vec![rest]),
                }),
            },
        ]
    }

    /// The copy into `dest` of alternative `index`'s payload.
    fn payload_copy(&self, dest: Reg, index: usize) -> MirInstr {
        MirInstr::VariantCopy {
            dest,
            variant: self.storage,
            index: VariantIndex::Known(index),
            constructor: self.constructors[index].clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::MirOp;
    use std::collections::HashMap;

    /// `Noisy` names a copy constructor and `Bare` runs code in its copy
    /// but names none; every other type copies bit for bit.
    struct Parts;

    impl CopyParts for Parts {
        fn copy_runs_no_code(&mut self, ty: &Ty) -> bool {
            match ty.kind() {
                TyKind::Variant(alternatives) => alternatives
                    .iter()
                    .all(|alternative| self.copy_runs_no_code(alternative)),
                _ => !matches!(named(ty), Some("Noisy" | "Bare")),
            }
        }

        fn copy_constructor(&mut self, ty: &Ty) -> Option<SymbolRef> {
            (named(ty) == Some("Noisy")).then(|| SymbolRef::new("Noisy.__copyinit__"))
        }
    }

    fn named(ty: &Ty) -> Option<&str> {
        ty.kind()
            .as_non_simd_struct()
            .map(|(name, _)| name.as_str())
    }

    fn structure(name: &str) -> Ty {
        Ty::new(TyKind::Struct(SymbolRef::new(name), Vec::new()))
    }

    /// The body of a function copying its one register, of type `ty`, after
    /// the expansion.
    fn expanded(ty: Ty) -> Vec<MirOp> {
        let mut function = MirFunction {
            body: MirBlock {
                instrs: vec![
                    MirInstr::CopyValue {
                        dest: Reg(1),
                        value: Reg(0),
                        constructor: None,
                    }
                    .into(),
                ],
                term: MirTerm::Return(Some(Reg(1))),
            },
            n_regs: 2,
            reg_types: HashMap::from([(0, ty.clone()), (1, ty)]),
            ..MirFunction::default()
        };
        expand_by_type_copies(&mut function, &mut Parts);
        function.body.instrs
    }

    /// The payload copies of `instructions`, regions included, by index and
    /// the constructor each names.
    fn payload_copies(instructions: &[MirOp]) -> Vec<(usize, Option<String>)> {
        let mut copies = Vec::new();
        for instruction in instructions {
            match &instruction.instr {
                MirInstr::VariantCopy {
                    index, constructor, ..
                } => copies.push((
                    index.known().unwrap_or(usize::MAX),
                    constructor.as_ref().map(ToString::to_string),
                )),
                MirInstr::If { then, orelse, .. } => {
                    copies.extend(payload_copies(&then.instrs));
                    copies.extend(payload_copies(&orelse.instrs));
                }
                _ => {}
            }
        }
        copies
    }

    #[test]
    fn variant_storage_copies_its_payload_under_its_tag() {
        let instructions = expanded(
            TyKind::Variant(vec![Ty::int(), structure("Noisy"), structure("Plain")]).into(),
        );
        assert!(matches!(
            instructions.iter().map(|op| &op.instr).collect::<Vec<_>>().as_slice(),
            [MirInstr::VariantIs { .. }, MirInstr::If { results, .. }] if results == &[Reg(1)]
        ));
        assert_eq!(
            payload_copies(&instructions),
            [
                (0, None),
                (1, Some("Noisy.__copyinit__".to_string())),
                (2, None),
            ]
        );
    }

    #[test]
    fn a_bit_copy_or_an_unnamed_copy_stays() {
        for ty in [
            TyKind::Variant(vec![Ty::int(), structure("Plain")]).into(),
            TyKind::Variant(vec![structure("Noisy"), structure("Bare")]).into(),
            structure("Noisy"),
        ] {
            assert!(matches!(
                expanded(ty)
                    .iter()
                    .map(|op| &op.instr)
                    .collect::<Vec<_>>()
                    .as_slice(),
                [MirInstr::CopyValue {
                    constructor: None,
                    ..
                }]
            ));
        }
    }

    #[test]
    fn one_alternative_copies_without_a_test() {
        assert_eq!(
            expanded(TyKind::Variant(vec![structure("Noisy")]).into()).len(),
            1
        );
    }
}
