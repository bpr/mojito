//! Consuming loads lowered to plain loads.
//!
//! `pointer.take` and `pointer.destroy` are upstream's `lit.load.consume`
//! of `__get_address_as_owned_value(k)`, the second discarding what it
//! loads, so that destructor insertion leaves a `__del__` call on it.
//! `LowerLIT` makes the consuming load a plain load. This pass writes each
//! op as a `pointer.convert` of its address to an untracked `!lit.ref` and
//! a `ref.read` through it (a `pop.load` in a lowered body), a destroy
//! then calling the destructor it names as `drop_calls.rs` writes a
//! drop's: a register-passable element is read and passed as the owned
//! value, and a memory-only one is consumed through the reference, as
//! upstream's destructor call consumes its address. A destroy whose
//! element runs no code to destroy reads nothing.
//!
//! `lower-lit` runs this on each body after drop elaboration, which reads
//! both ops, as upstream's lifetime check reads the consume. A destroy it
//! cannot call there, of an element whose type only an instance decides
//! or of storage whose destroy names nothing, becomes the call of
//! `Deinitable.__deinit__`'s witness on the reference
//! ([`destroy_witness_call`]), as upstream's destructor insertion calls
//! the bound's witness (`kgen.call_param` over `#kgen.get_witness`). The
//! elaborator and `inline-parametric` fold that witness at the type they
//! bind ([`fold_destroy_witnesses`]) and run this again on the destroy it
//! folds to, once the instance names its destructor. A destructor
//! available only under a `where` clause is called like any other: the
//! elaborator checks the clause where it instantiates the callee.

use super::{
    Const, FuncRef, MirBlock, MirFunction, MirInstr, MirOp, MirWitness, Reg, TraitDeclaration,
    fresh_register,
};
use mojito_ast::ast::ArgConvention;
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyKind};
use std::collections::HashSet;

/// What [`lower_pointer_consumes`] judges a destroy's element and
/// destructor by.
pub struct ConsumeJudge<'p> {
    /// Whether a value of the type is passed in registers.
    pub register_passable: &'p dyn Fn(&Ty) -> bool,
    /// Whether destroying a value of the type runs no code.
    pub runs_no_code: &'p dyn Fn(&Ty) -> bool,
    /// Whether the body is an instance, whose destroy naming no destructor
    /// destroys a concrete element by its type rather than waiting to be
    /// named.
    pub instance: bool,
    /// Whether the body is lowered MIR, an instance of a lowered body,
    /// whose read through the reference is the `pop.load` `lower-memory`
    /// makes of a `ref.read`.
    pub lowered: bool,
}

/// Lower every `pointer.take` and decidable `pointer.destroy` of
/// `function`, in its regions too, to a plain load, and each destroy's
/// destructor to its call. Returns how many went.
///
/// Every producer addresses the pointee itself, at the constant offset 0;
/// an op at another offset stays, and concrete verification refuses it.
pub fn lower_pointer_consumes(function: &mut MirFunction, judge: &ConsumeJudge<'_>) -> usize {
    let zero = zero_constants(&function.body);
    let mut body = std::mem::take(&mut function.body);
    let lowered = lower_list(&mut body, judge, function, &zero);
    function.body = body;
    lowered
}

/// The call of `Deinitable.__deinit__`'s witness at `element` on
/// `reference`, into `dest`.
///
/// `reference` is the untracked mutable `!lit.ref` to the element it
/// destroys, as upstream's destructor insertion calls the bound's witness
/// (`kgen.call_param` over `#kgen.get_witness<T, @Deinitable,
/// "__deinit__">`). The receiver is the address, as a destructor's call
/// consumes a memory-only value's.
pub fn destroy_witness_call(dest: Reg, reference: Reg, element: Ty) -> MirInstr {
    MirInstr::CallParam {
        dest,
        callee: Box::new(MirWitness {
            ty: element,
            trait_name: DEINITABLE.to_string(),
            requirement: SymbolRef::new(TraitDeclaration::deinitializer().dispatch.as_str()),
        }),
        recv: Some(reference),
        raises: None,
        reference_result: None,
        result_adapter: None,
        args: Vec::new(),
        recv_writes: true,
        receiver_convention: Some(ArgConvention::Deinit),
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        param_decls: Vec::new(),
        instantiated_args: Vec::new(),
        spread: None,
    }
}

/// Whether `witness` names `Deinitable.__deinit__`, the destroy
/// [`destroy_witness_call`] writes.
pub fn is_destroy_witness(witness: &MirWitness) -> bool {
    witness.requirement.as_str() == TraitDeclaration::deinitializer().dispatch
}

/// Fold each destroy witness call of `function` whose type `folds` admits
/// into the unnamed destroy of its element. Returns how many folded.
///
/// The regions are folded too. The destroy is through the reference the
/// call passes, naming no destructor: the
/// `pointer.destroy` that [`lower_pointer_consumes`] then calls once the
/// instance names its destructor, as upstream's elaborator folds the
/// `kgen.call_param` into the `kgen.call` of the witness's member.
pub fn fold_destroy_witnesses(function: &mut MirFunction, folds: &dyn Fn(&Ty) -> bool) -> usize {
    let mut body = std::mem::take(&mut function.body);
    let folded = fold_witness_list(&mut body, function, folds);
    function.body = body;
    folded
}

/// The span of `reg`'s definition, which a register lowered for it takes.
fn span(function: &MirFunction, reg: Reg) -> Option<mojito_common::token::SourceSpan> {
    function.spans.0.get(&reg.0).map(|(span, _)| span.clone())
}

/// Lower the consuming loads of `block` and of its regions.
fn lower_list(
    block: &mut MirBlock,
    judge: &ConsumeJudge<'_>,
    function: &mut MirFunction,
    zero: &HashSet<u32>,
) -> usize {
    let instructions = std::mem::take(&mut block.instrs);
    block.instrs = Vec::with_capacity(instructions.len());
    let mut lowered = 0;
    for mut instruction in instructions {
        for region in super::instruction_regions_mut(&mut instruction) {
            lowered += lower_list(region, judge, function, zero);
        }
        match lowered_consume(&instruction, judge, function, zero) {
            Some(replacement) => {
                lowered += 1;
                block.instrs.extend(instruction.replacing(replacement));
            }
            None => block.instrs.push(instruction),
        }
    }
    lowered
}

/// The instructions a consuming load lowers to, or `None` for any other
/// instruction and for one left in place.
fn lowered_consume(
    instruction: &MirInstr,
    judge: &ConsumeJudge<'_>,
    function: &mut MirFunction,
    zero: &HashSet<u32>,
) -> Option<Vec<MirInstr>> {
    let (dest, pointer, index, element, destroy) = match instruction {
        MirInstr::PointerStorageTake {
            dest,
            pointer,
            index,
            element,
        } => (*dest, *pointer, *index, element, None),
        MirInstr::PointerStorageDestroy {
            dest,
            pointer,
            index,
            element,
            destructor,
        } => (
            *dest,
            *pointer,
            *index,
            element,
            Some(destructor.as_deref()),
        ),
        _ => return None,
    };
    if !zero.contains(&index.0) {
        return None;
    }
    let none = MirInstr::Const {
        dest,
        k: Const::None,
    };
    let Some(destructor) = destroy else {
        let (reference, convert) = untracked_reference(function, pointer, element, dest)?;
        return Some(
            convert
                .into_iter()
                .chain([read(judge, dest, reference)])
                .collect(),
        );
    };
    let register_passable = (judge.register_passable)(element);
    match destructor {
        Some(destructor) => {
            let (reference, convert) = untracked_reference(function, pointer, element, dest)?;
            let mut lowered: Vec<MirInstr> = convert.into_iter().collect();
            let recv = if register_passable {
                let value =
                    fresh_register(function, element.clone(), span(function, dest).as_ref());
                lowered.push(read(judge, value, reference));
                value
            } else {
                reference
            };
            // The destructor's call passes its `deinit self` as operand 0.
            lowered.push(MirInstr::Call {
                dest,
                func: FuncRef(SymbolRef::new(destructor)),
                raises: None,
                args: vec![recv],
                capture_accesses: Vec::new(),
                param_arg_regs: Vec::new(),
                receiver: None,
                instantiated_args: Vec::new(),
                spread: None,
                result: None,
            });
            Some(lowered)
        }
        None if destructor.is_none() && (judge.runs_no_code)(element) => Some(vec![none]),
        None if destructor.is_none() && judge.instance && register_passable => {
            let (reference, convert) = untracked_reference(function, pointer, element, dest)?;
            let value = fresh_register(function, element.clone(), span(function, dest).as_ref());
            Some(
                convert
                    .into_iter()
                    .chain([
                        read(judge, value, reference),
                        MirInstr::Drop {
                            reg: value,
                            destructor: None,
                        },
                        none,
                    ])
                    .collect(),
            )
        }
        None if judge.instance => None,
        None => {
            let (reference, convert) = untracked_reference(function, pointer, element, dest)?;
            Some(
                convert
                    .into_iter()
                    .chain([destroy_witness_call(dest, reference, element.clone())])
                    .collect(),
            )
        }
    }
}

/// [`fold_destroy_witnesses`] over `block` and its regions.
fn fold_witness_list(
    block: &mut MirBlock,
    function: &mut MirFunction,
    folds: &dyn Fn(&Ty) -> bool,
) -> usize {
    let instructions = std::mem::take(&mut block.instrs);
    block.instrs = Vec::with_capacity(instructions.len());
    let mut folded = 0;
    for mut instruction in instructions {
        for region in super::instruction_regions_mut(&mut instruction) {
            folded += fold_witness_list(region, function, folds);
        }
        let loc = instruction.loc.clone();
        match instruction.instr {
            MirInstr::CallParam {
                dest,
                callee,
                recv: Some(pointer),
                ..
            } if is_destroy_witness(&callee) && folds(&callee.ty) => {
                folded += 1;
                let index = fresh_register(function, Ty::int(), span(function, dest).as_ref());
                block.instrs.extend(
                    [
                        MirInstr::Const {
                            dest: index,
                            k: Const::Int(0),
                        },
                        MirInstr::PointerStorageDestroy {
                            dest,
                            pointer,
                            index,
                            element: callee.ty,
                            destructor: None,
                        },
                    ]
                    .map(|instr| MirOp::located(instr, loc.as_ref())),
                );
            }
            instruction => block.instrs.push(MirOp::new(instruction, loc)),
        }
    }
    folded
}

/// The trait whose requirement a destroy witness names.
const DEINITABLE: &str = "Deinitable";

/// The read of `reference` into `dest`: a `ref.read`, or in a lowered
/// body ([`ConsumeJudge::lowered`]) a `pop.load`.
const fn read(judge: &ConsumeJudge<'_>, dest: Reg, reference: Reg) -> MirInstr {
    if judge.lowered {
        MirInstr::PopLoad {
            dest,
            pointer: reference,
        }
    } else {
        MirInstr::ReadRef { dest, reference }
    }
}

/// The untracked mutable `!lit.ref` to the `element` that `pointer`
/// addresses, and the `pointer.convert` defining it, spanned as `site`; a
/// `!lit.ref` operand is its own reference. `None` when `pointer` is no
/// address.
fn untracked_reference(
    function: &mut MirFunction,
    pointer: Reg,
    element: &Ty,
    site: Reg,
) -> Option<(Reg, Option<MirInstr>)> {
    let pointer_ty = function.reg_types.get(&pointer.0)?;
    if matches!(pointer_ty.kind(), TyKind::Ref(_)) {
        return Some((pointer, None));
    }
    let (_, address_space) = pointer_ty.kind().address_parts()?;
    let reference_ty = TyKind::Ref(RefTy {
        referent: element.clone(),
        origin: Origin::Untracked { mutable: true },
        mutability: Mutability::Mutable,
        address_space,
    })
    .into();
    let reference = fresh_register(function, reference_ty, span(function, site).as_ref());
    Some((
        reference,
        Some(MirInstr::PointerConvert {
            dest: reference,
            value: pointer,
        }),
    ))
}

/// Every register of `block` and its regions a constant `Int` 0 defines.
pub(super) fn zero_constants(block: &MirBlock) -> HashSet<u32> {
    let mut zero = HashSet::new();
    collect_zero_constants(block, &mut zero);
    zero
}

fn collect_zero_constants(block: &MirBlock, zero: &mut HashSet<u32>) {
    for instruction in &block.instrs {
        if let MirInstr::Const {
            dest,
            k: Const::Int(0),
        } = &**instruction
        {
            zero.insert(dest.0);
        }
        for region in super::instruction_regions(instruction) {
            collect_zero_constants(region, zero);
        }
    }
}
