//! `sroa`: upstream's `SROA` (`SROA.cpp`), which replaces an aggregate
//! allocation by one allocation per part, so that `mem-2-reg` can promote
//! each part a body reads and writes. It runs after `lower-lit`, whose
//! allocations are `pop.stack_allocation`s.
//!
//! - A struct allocation (`ReplaceStructs`) splits into one allocation per
//!   field when every user is a `kgen.struct.gep`, a `pop.load`, or a
//!   `pop.store` of a value of the struct's type through it, and one
//!   reads it. Each GEP becomes its field's allocation. A store becomes
//!   one extraction and one store per field. A load becomes one load per
//!   field its users extract, and a `struct.create` of every field's load
//!   for any other user. A struct of a generic body splits as its
//!   declaration lays its fields out at its arguments, and a struct of
//!   one field into that field, as upstream's splits it, or as `LowerLIT`
//!   has already replaced a `@__transparent_wrapper` struct by it
//!   (`SingletonTypeHelper.h`). A struct whose field list its arguments
//!   leave open (`Tuple[*Ts]`) stays whole, and so does a runtime pack
//!   (upstream's `getIsParamPack`) and a struct one of whose fields would
//!   name a parameter `remove-unused-params` removed from the body. After
//!   elaboration, an application that keeps its template's name shares
//!   one declaration with others alike but in pointer element types, so
//!   it splits only where its own GEPs reach every field at the
//!   declaration's type (a `VariadicPack` a body reads its pack out of),
//!   and otherwise only at its round trips, as any other allocation. An
//!   allocation only stored to is dead, for `mem-2-reg` to erase whole.
//! - A `!pop.array` allocation of a known size of at most 256 elements
//!   (`ReplaceArray`) splits into one allocation per element when every
//!   user is a load, a store, or a `pop.array.gep` at a constant in-bounds
//!   index whose own users are only GEPs, loads, and stores through it.
//! - Any other allocation a `pop.pointer.bitcast` or a reference cast
//!   takes (`ReplaceStack`'s `foldRoundTrips`), a struct that does not
//!   split among them, keeps its storage, and each bitcast that only round
//!   trips back to the allocation's own pointer type, through offset-zero
//!   GEPs, to load or store it, folds into the allocation, so `mem-2-reg`
//!   can promote it. Upstream's count-N `ReplaceStack` split has nothing to
//!   split here: every allocation holds one value.
//!
//! The pass repeats until nothing splits, at most ten times, as upstream's
//! `loopLimit` bounds it, so a nested struct splits one level a round.

use super::pre_elaboration::BodyPass;
use crate::analysis::pointer_uses::{Census, PointerUse, pointee, typed};
use mojito_mir::mir::{
    Const, MirBlock, MirDeclarations, MirFunction, MirInstr, OpBuilder, Reg, fresh_register,
    instruction_regions_mut, replace_register_reads, resolve_replacements,
};
use mojito_types::types::{
    AddressSpaceSlot, ArraySize, Ty, TyKind, lit_lowered_type, names_any_binder,
};
use std::collections::{HashMap, HashSet};

/// The pass, under upstream's flag spelling.
pub const SROA: BodyPass = BodyPass {
    name: "sroa",
    run: sroa,
};

/// Split each allocation of `function` that upstream's `SROA` would
/// split, and fold each round-trip bitcast of an allocation it would
/// fold; returns whether any was.
pub fn sroa(_name: &str, function: &mut MirFunction, declarations: &MirDeclarations) -> bool {
    let mut changed = false;
    for _ in 0..LOOP_LIMIT {
        let census = Census::of(function);
        let mut rewrite = Rewrite::default();
        for &(allocation, _) in &census.allocations {
            let Some(element) = pointee(function, allocation) else {
                continue;
            };
            match shape(&element, declarations) {
                Shape::Aggregate { parts, shared } => {
                    if splittable(function, &census, allocation, &element, &parts)
                        && (!shared || gep_witnessed(function, &census, allocation, &parts))
                        && !names_removed_parameter(function, &parts)
                    {
                        rewrite.split(function, &census, allocation, parts);
                    } else {
                        rewrite.fold_round_trips(function, &census, allocation);
                    }
                }
                Shape::Whole => {}
                Shape::Scalar => rewrite.fold_round_trips(function, &census, allocation),
            }
        }
        if rewrite.is_empty() {
            break;
        }
        rewrite.apply(function);
        changed = true;
    }
    changed
}

/// Upstream's `loopLimit`: the most rounds one run splits.
const LOOP_LIMIT: usize = 10;

/// The limit on the elements of an array upstream's `SROA` splits, its
/// `max-num-elements` option's default.
const MAX_NUM_ELEMENTS: u64 = 256;

/// How upstream's `SROA` treats an allocation of one type.
enum Shape {
    /// A struct or array it splits into these parts, if its users allow,
    /// and, when it is an elaborated instance `shared` its template's
    /// declaration ([`shares_template_declaration`]), only where its own
    /// GEPs witness every part's type ([`gep_witnessed`]).
    Aggregate { parts: Vec<Part>, shared: bool },
    /// A struct or array it leaves whole: one whose fields or size the
    /// type's arguments leave open, a runtime pack, or an array of more
    /// than [`MAX_NUM_ELEMENTS`].
    Whole,
    /// Any other type, whose round-trip bitcasts it folds.
    Scalar,
}

/// The [`Shape`] of an allocation of `ty`.
fn shape(ty: &Ty, declarations: &MirDeclarations) -> Shape {
    if matches!(ty.kind(), TyKind::RuntimePack(_)) {
        return Shape::Whole;
    }
    if let TyKind::PopArray { size, element } = ty.kind() {
        return match size {
            ArraySize::Known(size) if *size <= MAX_NUM_ELEMENTS => Shape::Aggregate {
                parts: (0..*size)
                    .map(|index| Part {
                        ty: element.clone(),
                        label: index.to_string(),
                        extract: Extract::Element(index as i64),
                        array: true,
                    })
                    .collect(),
                shared: false,
            },
            _ => Shape::Whole,
        };
    }
    let Some(fields) = declarations.struct_gep_fields(ty) else {
        return Shape::Scalar;
    };
    // A runtime pack stays whole, and so does a field list spreading a
    // pack or list still open (`Tuple[*Ts]`), whose length only
    // elaboration closes.
    if fields.iter().any(|field| {
        matches!(field.kind(), TyKind::RuntimePack(_))
            || mojito_types::types::pack_spread(std::slice::from_ref(field)).is_some()
            || mojito_types::types::list_spread(field).is_some()
    }) {
        return Shape::Whole;
    }
    // A struct whose declaration is not at hand has no field to name, and
    // only a literal struct's elements extract by index.
    let names = declarations.field_types(ty);
    if names.is_none() && mojito_types::types::literal_struct_elements(ty).is_none() {
        return Shape::Scalar;
    }
    let parts = fields
        .into_iter()
        .enumerate()
        .map(|(index, ty)| {
            let name = names
                .as_ref()
                .and_then(|names| names.get(index))
                .map(|(name, _)| name.clone());
            Part {
                ty,
                label: name.clone().unwrap_or_else(|| index.to_string()),
                extract: name.map_or(Extract::Element(index as i64), Extract::Field),
                array: false,
            }
        })
        .collect();
    Shape::Aggregate {
        parts,
        shared: shares_template_declaration(ty, declarations),
    }
}

/// One part of a split aggregate: its type, the suffix its allocation's
/// name takes, how a whole value's part is extracted, and whether the
/// aggregate is an array.
#[derive(Clone)]
struct Part {
    ty: Ty,
    label: String,
    extract: Extract,
    array: bool,
}

/// How a part is extracted from a whole value.
#[derive(Clone)]
enum Extract {
    /// `field.get` of a declared struct's field.
    Field(String),
    /// `struct.extract` of a literal struct's element, or `pop.array.get`
    /// of an array's.
    Element(i64),
}

/// Whether every user of `allocation`, holding an `element` that splits
/// into `parts`, is one upstream's `canRun` accepts, and one reads it.
///
/// An allocation only stored to is dead, which `mem-2-reg` erases whole:
/// split, the spill of a parameter `remove-unused-params` removed would
/// read the parameter's entry register into each part.
fn splittable(
    function: &MirFunction,
    census: &Census,
    allocation: Reg,
    element: &Ty,
    parts: &[Part],
) -> bool {
    let array = parts.first().is_some_and(|part| part.array);
    let uses = census.uses_of(allocation);
    !uses
        .iter()
        .all(|(_, used)| matches!(used, PointerUse::Store { .. } | PointerUse::Lifetime))
        && uses.iter().all(|(_, used)| match used {
            PointerUse::StructGep { index, .. } => !array && *index < parts.len(),
            PointerUse::ArrayGep { dest, index } => {
                array
                    && census
                        .constant(*index)
                        .is_some_and(|at| usize::try_from(at).is_ok_and(|at| at < parts.len()))
                    && element_users_safe(census, *dest)
            }
            PointerUse::Load { dest } => typed(function, *dest, element),
            PointerUse::Store { value } => typed(function, *value, element),
            PointerUse::Lifetime => true,
            _ => false,
        })
}

/// Whether `ty`, a struct applied to arguments, is an elaborated instance
/// that keeps its template's name: the elaborator declares one such
/// instance for every application alike but in pointer element types, so
/// its fields type no other application's parts exactly. A `SIMD` splits
/// into its storage, which its own type spells.
fn shares_template_declaration(ty: &Ty, declarations: &MirDeclarations) -> bool {
    mojito_types::types::simd_storage(ty).is_none()
        && declarations
            .struct_instance(ty)
            .is_some_and(|(declaration, arguments)| {
                !arguments.is_empty() && declaration.argument_binders().next().is_none()
            })
}

/// Whether the GEPs through `allocation` reach every one of `parts` and
/// each addresses its part at the part's own type: the declaration an
/// elaborated instance shares with applications alike but in pointer
/// element types then types this application's parts exactly.
fn gep_witnessed(function: &MirFunction, census: &Census, allocation: Reg, parts: &[Part]) -> bool {
    let mut witnessed = vec![false; parts.len()];
    census
        .uses_of(allocation)
        .iter()
        .all(|(_, used)| match used {
            PointerUse::StructGep { dest, index } => {
                let exact =
                    parts
                        .get(*index)
                        .zip(pointee(function, *dest))
                        .is_some_and(|(part, found)| {
                            lit_lowered_type(&found) == lit_lowered_type(&part.ty)
                        });
                if exact {
                    witnessed[*index] = true;
                }
                exact
            }
            _ => true,
        })
        && witnessed.iter().all(|seen| *seen)
}

/// Whether a part of a split names a compile-time parameter
/// `remove-unused-params` removed from `function`: its own registers would
/// read the parameter, which only the whole aggregate's type, an argument
/// the instance erases, names.
fn names_removed_parameter(function: &MirFunction, parts: &[Part]) -> bool {
    parts
        .iter()
        .any(|part| names_any_binder(&part.ty, &function.removed_params))
}

/// Whether every user of the element address `gep` is a GEP, a load, or a
/// store through it (upstream's `areAllGEPUsersSafeToPromote`): no
/// `pop.offset` computes a neighbor's address from it.
fn element_users_safe(census: &Census, gep: Reg) -> bool {
    census.uses_of(gep).iter().all(|(_, used)| {
        matches!(
            used,
            PointerUse::StructGep { .. }
                | PointerUse::ArrayGep { .. }
                | PointerUse::Load { .. }
                | PointerUse::Store { .. }
        )
    })
}

/// One round's rewrite of a body.
#[derive(Default)]
struct Rewrite {
    /// Each split allocation's parts and their allocations, by its
    /// register.
    splits: HashMap<u32, Split>,
    /// Each load through a split allocation, by its dest: the allocation,
    /// the part loads it becomes, and whether its dest is rebuilt whole.
    loads: HashMap<u32, LoadSplit>,
    /// The dests of the instructions that go: the GEPs and extractions the
    /// split replaces, and the bitcasts and GEPs a fold replaces.
    erased: HashSet<u32>,
    /// The registers that go, by the register each read of one reads
    /// instead.
    replaced: HashMap<u32, Reg>,
}

/// A split allocation.
struct Split {
    parts: Vec<Part>,
    allocations: Vec<Reg>,
}

/// A load through a split allocation.
struct LoadSplit {
    allocation: u32,
    /// Each part loaded, beside the register it loads into.
    parts: Vec<(usize, Reg)>,
    /// Whether some user reads the whole value, which the part loads then
    /// rebuild into the load's dest.
    whole: bool,
}

impl Rewrite {
    fn is_empty(&self) -> bool {
        self.splits.is_empty() && self.erased.is_empty()
    }

    /// Plan the split of `allocation` into `parts`: one allocation per
    /// part, each GEP replaced by its part's, and each load's part loads.
    fn split(
        &mut self,
        function: &mut MirFunction,
        census: &Census,
        allocation: Reg,
        parts: Vec<Part>,
    ) {
        let allocations: Vec<Reg> = parts
            .iter()
            .map(|part| {
                fresh_register(
                    function,
                    Ty::kgen_pointer(part.ty.clone(), AddressSpaceSlot::GENERIC),
                    None,
                )
            })
            .collect();
        for (_, used) in census.uses_of(allocation) {
            match used {
                PointerUse::StructGep { dest, index } => {
                    self.erased.insert(dest.0);
                    self.replaced.insert(dest.0, allocations[*index]);
                }
                PointerUse::ArrayGep { dest, index } => {
                    let at = census
                        .constant(*index)
                        .and_then(|at| usize::try_from(at).ok())
                        .unwrap_or_default();
                    self.erased.insert(dest.0);
                    self.replaced.insert(dest.0, allocations[at]);
                }
                PointerUse::Load { dest } => {
                    let split = self.load_split(function, census, allocation, *dest, &parts);
                    self.loads.insert(dest.0, split);
                }
                _ => {}
            }
        }
        self.splits
            .insert(allocation.0, Split { parts, allocations });
    }

    /// The loads the load into `dest` through `allocation` becomes: one
    /// per part an extraction reads, which replaces the extraction, and
    /// every part's when any other user reads the whole value.
    fn load_split(
        &mut self,
        function: &mut MirFunction,
        census: &Census,
        allocation: Reg,
        dest: Reg,
        parts: &[Part],
    ) -> LoadSplit {
        let mut loaded: HashMap<usize, Reg> = HashMap::new();
        let mut part_load = |function: &mut MirFunction, at: usize| {
            *loaded
                .entry(at)
                .or_insert_with(|| fresh_register(function, parts[at].ty.clone(), None))
        };
        let mut whole = false;
        for (_, used) in census.uses_of(dest) {
            let extracted = match used {
                PointerUse::Field { dest, name } => parts
                    .iter()
                    .position(
                        |part| matches!(&part.extract, Extract::Field(field) if field == name),
                    )
                    .map(|at| (*dest, at)),
                PointerUse::Element {
                    dest,
                    index: Some(index),
                } => parts
                    .iter()
                    .position(|part| matches!(part.extract, Extract::Element(at) if at == *index))
                    .map(|at| (*dest, at)),
                _ => None,
            };
            match extracted {
                Some((extraction, at)) => {
                    let value = part_load(function, at);
                    self.erased.insert(extraction.0);
                    self.replaced.insert(extraction.0, value);
                }
                None => whole = true,
            }
        }
        if whole {
            for at in 0..parts.len() {
                part_load(function, at);
            }
        }
        let mut parts: Vec<(usize, Reg)> = loaded.into_iter().collect();
        parts.sort_unstable_by_key(|&(at, _)| at);
        LoadSplit {
            allocation: allocation.0,
            parts,
            whole,
        }
    }

    /// Plan the fold of each bitcast of `allocation` that round trips back
    /// to it (upstream's `foldRoundTrips`).
    fn fold_round_trips(&mut self, function: &MirFunction, census: &Census, allocation: Reg) {
        let Some(slot) = function.reg_types.get(&allocation.0) else {
            return;
        };
        let puns: Vec<Reg> = census
            .uses_of(allocation)
            .iter()
            .filter_map(|(_, used)| match used {
                PointerUse::Bitcast { dest } if round_trips(function, census, *dest, slot) => {
                    Some(*dest)
                }
                _ => None,
            })
            .collect();
        for pun in puns {
            self.rewrite_round_trip(function, census, pun, allocation);
            self.erased.insert(pun.0);
        }
    }

    /// Point the round trip from `pointer` at `target`: each bitcast and
    /// GEP along it goes, and each address of `target`'s type is `target`
    /// (upstream's `rewriteRoundTrip`).
    fn rewrite_round_trip(
        &mut self,
        function: &MirFunction,
        census: &Census,
        pointer: Reg,
        target: Reg,
    ) {
        let Some(slot) = function.reg_types.get(&target.0) else {
            return;
        };
        if returns_to(function, pointer, slot) {
            self.replaced.insert(pointer.0, target);
            return;
        }
        for (_, used) in census.uses_of(pointer) {
            if let PointerUse::Bitcast { dest }
            | PointerUse::StructGep { dest, .. }
            | PointerUse::ArrayGep { dest, .. } = used
            {
                self.rewrite_round_trip(function, census, *dest, target);
                self.erased.insert(dest.0);
            }
        }
        if addresses_alike(function, pointer, slot) {
            self.replaced.insert(pointer.0, target);
        }
    }

    /// Rewrite `function` as planned.
    fn apply(self, function: &mut MirFunction) {
        let mut body = std::mem::take(&mut function.body);
        let mut gone: Vec<u32> = self.erased.iter().copied().collect();
        gone.extend(self.splits.keys());
        gone.extend(
            self.loads
                .iter()
                .filter(|(_, split)| !split.whole)
                .map(|(dest, _)| *dest),
        );
        self.rewrite_block(function, &mut body);
        replace_register_reads(&mut body, &resolve_replacements(&self.replaced));
        function.body = body;
        for reg in gone {
            function.reg_types.remove(&reg);
            function.spans.0.remove(&reg);
        }
        mojito_common::timing::count("sroa_lowered_allocations", self.splits.len() as u64);
    }

    fn rewrite_block(&self, function: &mut MirFunction, block: &mut MirBlock) {
        let mut out = OpBuilder::with_capacity(block.instrs.len());
        for mut instruction in std::mem::take(&mut block.instrs) {
            out.at(&instruction);
            match &*instruction {
                MirInstr::StackAllocation { dest, name } => {
                    if let Some(split) = self.splits.get(&dest.0) {
                        out.extend(split.parts.iter().zip(&split.allocations).map(
                            |(part, allocation)| MirInstr::StackAllocation {
                                dest: *allocation,
                                name: name.as_ref().map(|name| format!("{name}.{}", part.label)),
                            },
                        ));
                        continue;
                    }
                }
                // A marker of a split allocation names each of its parts,
                // in order, as upstream's `SROA` replaces the operand.
                MirInstr::StackAllocLifetimeStart { values }
                | MirInstr::StackAllocLifetimeEnd { values }
                    if values
                        .iter()
                        .any(|value| self.splits.contains_key(&value.0)) =>
                {
                    let parts = values
                        .iter()
                        .flat_map(|value| {
                            self.splits
                                .get(&value.0)
                                .map_or_else(|| vec![*value], |split| split.allocations.clone())
                        })
                        .collect();
                    out.push(match instruction.instr {
                        MirInstr::StackAllocLifetimeStart { .. } => {
                            MirInstr::StackAllocLifetimeStart { values: parts }
                        }
                        _ => MirInstr::StackAllocLifetimeEnd { values: parts },
                    });
                    continue;
                }
                MirInstr::StructGep { dest, .. }
                | MirInstr::ArrayGep { dest, .. }
                | MirInstr::PointerBitcast { dest, .. }
                | MirInstr::PointerConvert { dest, .. }
                | MirInstr::GetField { dest, .. }
                | MirInstr::StructExtract { dest, .. }
                | MirInstr::ArrayGet { dest, .. }
                    if self.erased.contains(&dest.0) =>
                {
                    continue;
                }
                MirInstr::PopStore { value, pointer } => {
                    if let Some(split) = self.splits.get(&pointer.0) {
                        for (part, allocation) in split.parts.iter().zip(&split.allocations) {
                            let element = fresh_register(function, part.ty.clone(), None);
                            out.push(extraction(part, element, *value));
                            out.push(MirInstr::PopStore {
                                value: element,
                                pointer: *allocation,
                            });
                        }
                        continue;
                    }
                }
                MirInstr::PopLoad { dest, .. } => {
                    if let Some(load) = self.loads.get(&dest.0) {
                        let split = &self.splits[&load.allocation];
                        out.extend(load.parts.iter().map(|&(at, value)| MirInstr::PopLoad {
                            dest: value,
                            pointer: split.allocations[at],
                        }));
                        if load.whole {
                            let values = load.parts.iter().map(|&(_, value)| value).collect();
                            let array = function
                                .reg_types
                                .get(&dest.0)
                                .is_some_and(|ty| matches!(ty.kind(), TyKind::PopArray { .. }));
                            out.push(if array {
                                MirInstr::MakeArray {
                                    dest: *dest,
                                    elems: values,
                                }
                            } else {
                                MirInstr::MakeStruct {
                                    dest: *dest,
                                    fields: values,
                                }
                            });
                        }
                        continue;
                    }
                }
                _ => {}
            }
            for region in instruction_regions_mut(&mut instruction) {
                self.rewrite_block(function, region);
            }
            out.push_op(instruction);
        }
        block.instrs = out.finish();
    }
}

/// The extraction of `part` of the whole `value` into `dest`.
fn extraction(part: &Part, dest: Reg, value: Reg) -> MirInstr {
    match &part.extract {
        Extract::Field(field) => MirInstr::GetField {
            dest,
            base: value,
            field: field.clone(),
        },
        Extract::Element(index) if part.array => MirInstr::ArrayGet {
            dest,
            array: value,
            index: Const::Int(*index),
        },
        Extract::Element(index) => MirInstr::StructExtract {
            dest,
            base: value,
            index: Const::Int(*index),
        },
    }
}

/// Whether `pointer` reaches the allocation of pointer type `slot` only
/// through offset-zero bitcasts and GEPs, and is used solely to load and
/// store at `slot`'s own type, as `LowerLIT` types it (upstream's
/// `isRoundTripAlias`), or is itself of `slot`'s type: `LowerLIT` makes
/// each reference cast its operand, so a chain of casts back to the
/// allocation's type is the allocation, whatever then uses it.
fn round_trips(function: &MirFunction, census: &Census, pointer: Reg, slot: &Ty) -> bool {
    if returns_to(function, pointer, slot) {
        return true;
    }
    let own = addresses_alike(function, pointer, slot);
    census.uses_of(pointer).iter().all(|(_, used)| match used {
        PointerUse::Load { .. } | PointerUse::Store { .. } => own,
        PointerUse::Bitcast { dest } | PointerUse::StructGep { dest, index: 0 } => {
            round_trips(function, census, *dest, slot)
        }
        PointerUse::ArrayGep { dest, index } => {
            census.constant(*index) == Some(0) && round_trips(function, census, *dest, slot)
        }
        _ => false,
    })
}

/// Whether `pointer` is of the allocation's own pointer type `slot`,
/// origins aside.
fn returns_to(function: &MirFunction, pointer: Reg, slot: &Ty) -> bool {
    function.reg_types.get(&pointer.0).is_some_and(|found| {
        matches!(found.kind(), TyKind::KgenPointer { .. })
            && lit_lowered_type(found) == lit_lowered_type(slot)
    })
}

/// Whether a load or store through `pointer` accesses the element of the
/// allocation of pointer type `slot`, once `LowerLIT` types both
/// ([`lit_lowered_type`]): a reference cast of an address is that
/// address, and a `Pointer` is its one `!kgen.pointer` field
/// (`SingletonTypeHelper`).
fn addresses_alike(function: &MirFunction, pointer: Reg, slot: &Ty) -> bool {
    let element = |ty: &Ty| {
        ty.kind()
            .address_parts()
            .map(|(element, space)| (lit_lowered_type(element), space))
    };
    function
        .reg_types
        .get(&pointer.0)
        .and_then(element)
        .is_some_and(|found| Some(found) == element(slot))
}
