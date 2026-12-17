//! Standalone semantic verification for typed MIR.
//!
//! The verifier consumes a lowered [`MirProgram`] plus its checked declaration
//! metadata — never source AST — and reports every violation as a message in
//! the program's `invariant_errors` style. Production compilation and the VM
//! reject programs with any finding; use-after-move diagnostics remain owned
//! by `crate::analysis`, composed with this verifier by the pipeline.
//!
//! Findings locate themselves textually with the canonical prefix
//! `MIR function '<name>'`. `crate::mir::text::verify_artifact` maps that
//! prefix back to artifact source locations — keep the spelling in sync
//! with its candidate parser.
//!
//! Check classes:
//! - typed-place completeness and projection consistency;
//! - register bounds, and register- and used-slot type completeness;
//! - instruction and call type consistency (via the checker's coercion
//!   predicate; calls are compared against `MirFunctionDeclaration` facts when
//!   the callee is declared — builtin callees have no declaration and only
//!   participate in register checks);
//! - structured control flow: one block per region, the body included, as
//!   upstream's `hlcf` regions are `SizedRegion<1>`; each region terminator
//!   inside the region op it ends, a `break`/`continue` inside its loop, and
//!   `TryYield` only inside a `try` part;
//! - effects: a raising site (a `Raise`, or a call carrying a checked error
//!   type) inside a nonraising function must be protected by a handler;
//! - reference invariants: `StoreRef` initializes reference storage, and a
//!   by-address argument of a call bound by its callee's declaration, the
//!   by-address receiver of a resolved method call or checked subscript
//!   accessor, and every by-address operand of a call through a function
//!   type, is a reference to the caller's storage.
//! - slot ends: a `drop.var` or `var.consume` of a slot every path reaching
//!   it already dropped, consumed, or moved, and a destroy of a value a
//!   field or tuple element of which some path reaching it has ended;
//! - register destroys: a named `drop.reg` or a `deinit`-receiver call of
//!   a memory-only register, which upstream destroys through its storage.

use super::{
    FuncRef, MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration, MirInstr,
    MirIntrinsicSubscript, MirPlace, MirProgram, MirTerm, Proj, Reg, Signature,
};
use mojito_types::ct::CtValue;
use mojito_types::origin::Mutability;
use mojito_types::types::{DependentType, ParamDecl, Ty, TyArg, tuple_elements};
use std::collections::{HashMap, HashSet};

pub fn verify(program: &MirProgram) -> Vec<String> {
    let mut errors = Vec::new();
    verify_runtime_pack_abi(&program.declarations, &mut errors);
    for (name, function) in &program.functions {
        verify_function(name, function, &program.declarations, &mut errors);
    }
    errors.extend(
        program
            .declarations
            .imported
            .iter()
            .flat_map(super::link::ImportedDeclarations::failures),
    );
    errors
}

/// [`verify`] for the one function `name` of a program whose declarations
/// are `declarations`.
pub fn verify_function_in(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> Vec<String> {
    let mut errors = Vec::new();
    verify_function(name, function, declarations, &mut errors);
    errors
}

/// [`verify`] for elaborated MIR: the same structural rules, plus the
/// rejection of every symbolic type, compile-time parameter, and
/// erased-dispatch contract. Parametric MIR never passes this mode.
pub fn verify_concrete(program: &MirProgram) -> Vec<String> {
    let mut errors = verify(program);
    verify_concrete_program(program, &mut errors);
    errors
}

/// [`verify_concrete`] for the one function `name` of a concrete program
/// whose declarations are `declarations`: its structural and concreteness
/// findings, without the declarations' own.
pub fn verify_concrete_function_in(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> Vec<String> {
    let mut errors = verify_function_in(name, function, declarations);
    errors.extend(concrete_function_findings(
        name,
        function,
        declarations.signature(name),
        Some(declarations),
    ));
    errors
}

/// Whether two types agree for the elaborator's judge of an instance's
/// `rebind`.
///
/// They agree as the verifier compares them (`types_compatible`), or are
/// a `SIMD` and its `!kgen.simd` storage, which the pin's `rebind` takes
/// across (`rebind[Scalar[dtype]]` of a `#kgen.simd<…> : !kgen.scalar<…>`
/// attribute in `std.utils.numerics.nan`), or a `!lit.ref.pack` and the
/// `!kgen.struct` of `!kgen.pointer`s it lowers to
/// (`VariadicPack.get_as_kgen_pack`'s `rebind`).
pub fn types_agree(found: &Ty, expected: &Ty) -> bool {
    let lowered = |ty: &Ty| {
        mojito_types::types::ref_pack_pointers(ty)
            .unwrap_or_else(|| mojito_types::types::storage_ty(ty))
    };
    types_compatible(found, expected) || types_compatible(&lowered(found), &lowered(expected))
}

/// The types a `value.rebind` from `input` to `result` judges.
///
/// They are a rebound `!kgen.pointer`'s elements, the storage
/// `lower-memory` lowers a place's rebind step to address, a rebound
/// `!lit.ref`'s referents, which `LowerLIT` makes the elements of the
/// `!kgen.pointer` the pin judges, so origins and their `mut=` are not
/// compared, or the value's own types.
pub fn rebound_types<'a>(input: &'a Ty, result: &'a Ty) -> (&'a Ty, &'a Ty) {
    use mojito_types::origin::RefTy;
    use mojito_types::types::TyKind;
    match (input.kind(), result.kind()) {
        (
            TyKind::KgenPointer { element: input, .. },
            TyKind::KgenPointer {
                element: result, ..
            },
        )
        | (
            TyKind::Ref(RefTy {
                referent: input, ..
            }),
            TyKind::Ref(RefTy {
                referent: result, ..
            }),
        ) => (input, result),
        _ => (input, result),
    }
}

/// Whether a `pop.load` or `pop.store` moves a value of type `found`
/// through an address of `element`, or a `kgen.struct.gep` addresses a
/// field of type `element` as `found`.
///
/// It does when the types agree as the verifier compares them
/// (`types_compatible`), or when `LowerLIT` makes them one type
/// ([`mojito_types::types::lit_lowered_type`]). A pointer whose pointee an
/// erased struct instance removed is any pointer in its address space:
/// the elaborator lays out such a field as a pointer to `None`, since the
/// layout holds the address alone, while a register keeps the pointee,
/// origin, and mutability its template spells.
pub fn accessible_as(found: &Ty, element: &Ty) -> bool {
    use mojito_types::types::lit_lowered_type;
    let erased_pointee = |field: &Ty, other: &Ty| {
        field
            .pointer_lit_ref()
            .filter(|field| matches!(field.referent.kind(), mojito_types::types::TyKind::None))
            .zip(other.pointer_lit_ref())
            .is_some_and(|(field, other)| field.address_space == other.address_space)
    };
    types_compatible(found, element)
        || lit_lowered_type(found) == lit_lowered_type(element)
        || erased_pointee(element, found)
        || erased_pointee(found, element)
}

/// Whether an atomic op's value or result of type `found` is held at an
/// address of `element`.
///
/// It is when the types agree as the verifier compares them
/// (`types_compatible`), or when `found` is the element's storage: the
/// pin's `Atomic` passes a `Scalar`'s `_mlir_value` through a pointer to
/// the `Scalar`, a one-field struct `LowerLIT` flattens to that field.
pub fn atomic_holds(found: &Ty, element: &Ty) -> bool {
    use mojito_types::types::storage_ty;
    types_compatible(found, element) || storage_ty(found) == storage_ty(element)
}

/// Whether the erased struct instance `erased` (`_REMOVED_ARG`) and
/// `concrete` are one type after `LowerLIT`.
///
/// `concrete` instantiates the same template, erasing no argument
/// `erased` keeps and keeping one it erases. The elaborator declares an
/// erased instance only where no field reads an erased argument, so it
/// lays out as every instance agreeing on its kept arguments, as the pin's
/// lowered struct is its fields' `!kgen.struct`.
pub fn erased_instance_of(erased: &Ty, concrete: &Ty) -> bool {
    use mojito_types::types::erase_origins;
    erase_origins(erased) != erase_origins(concrete)
        && mojito_types::types::erases_an_argument(erased)
        && keeps_every_argument_of(erased, concrete)
        && erased_struct_agrees(erased, concrete)
}

mod calls;
mod concrete;
mod drops;
mod instr;
mod intrinsics;
pub(in crate::mir) use intrinsics::instantiate_generic_callable_contract;
mod loans;
mod lowered;
mod places;
mod registers;
mod regs;
mod scope;
mod signature;
mod structure;
mod subscripts;
mod types;

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use calls::*;
use concrete::verify_concrete_program;
pub use concrete::{
    concrete_function_findings, integer_constant, is_untranslatable, laneless_simd_lane,
    llvm_index_finding, llvm_translation_findings,
};
use drops::{verify_register_destroys, verify_slot_ends};
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use instr::*;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use intrinsics::*;
use loans::verify_loan_instruction;
pub use lowered::verify_lowered;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use places::*;
pub use places::{instruction_places, instruction_places_mut, place_base_ty};
use registers::verify_register_tables;
pub use regs::*;
use scope::verify_scope;
use signature::verify_signature;
use structure::{verify_region_terminator, verify_regions};
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use subscripts::*;
pub use types::types_compatible;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use types::*;

#[derive(Clone)]
enum ReferencePermission {
    Immutable,
    Mutable,
    Param(mojito_types::param_expr::ParamId),
}

impl ReferencePermission {
    fn from_mutability(mutability: &Mutability) -> Self {
        match mutability {
            Mutability::Immutable => Self::Immutable,
            Mutability::Mutable => Self::Mutable,
            Mutability::Param(parameter) => Self::Param(parameter.id.clone()),
        }
    }

    const fn allows_write(&self) -> bool {
        !matches!(self, Self::Immutable)
    }

    /// Whether a capability with this permission can initialize or be viewed
    /// as one requiring `target`. A symbolic permission has already been
    /// constrained by the checker; retaining it here avoids guessing that an
    /// executable generic body is either mutable or immutable.
    fn satisfies(&self, target: &Self) -> bool {
        match target {
            Self::Immutable => true,
            Self::Mutable => self.allows_write(),
            Self::Param(target) => match self {
                Self::Mutable => true,
                Self::Param(found) => found == target,
                Self::Immutable => false,
            },
        }
    }
}

/// The reference record of a source `ref` or a `!lit.ref`.
///
/// Upstream spells both as the one `!lit.ref` type: every rule over a
/// reference type reads this record, and whether a slot binds a reference
/// from its declaration ([`MirFunction::binds_reference`]), never from the
/// tag.
pub fn reference_record(ty: &Ty) -> Option<&mojito_types::origin::RefTy> {
    match ty.kind() {
        mojito_types::types::TyKind::Ref(reference) => Some(reference),
        _ => None,
    }
}

/// Where a block sits: the function's top level, or one region of a region
/// op (with its handler-protection status).
#[derive(Clone)]
struct RegionContext<'s> {
    /// The signature of the function the block is in.
    signature: crate::mir::Signature<'s>,
    /// The kind of each region from the function's top level in, this
    /// region's last: a region terminator is checked against the regions
    /// enclosing it.
    regions: Vec<RegionKind>,
    /// Whether a raise from this position reaches an `except` handler before
    /// leaving the function.
    protected: bool,
    /// Whether a `comptime assert` precedes this position, so that an
    /// instance failing it never reaches it.
    asserted: bool,
}

impl RegionContext<'_> {
    fn kind(&self) -> &RegionKind {
        self.regions.last().unwrap_or(&RegionKind::Function)
    }

    /// Whether the elaborator judges this position per instance: inside a
    /// `comptime if` arm, which an instance may never take, or after a
    /// `comptime assert`, which an instance may fail first.
    fn judged_per_instance(&self) -> bool {
        self.asserted
            || self
                .regions
                .iter()
                .any(|kind| matches!(kind, RegionKind::ComptimeIfArm(_)))
    }

    /// The `handlers` of the nearest enclosing `try` body carrying
    /// `label`, as `TryRaiseOp`'s `getMatchingTry` resolves it: each
    /// handler's arguments; `None` when no enclosing `try` body carries it.
    fn raise_target(&self, label: super::TryLabel) -> Option<&[Vec<Reg>]> {
        self.regions.iter().rev().find_map(|kind| match kind {
            RegionKind::TryBody {
                label: found,
                handlers,
                ..
            } if *found == label => Some(handlers.as_slice()),
            _ => None,
        })
    }
}

/// What a region is to the op that holds it.
#[derive(Clone)]
enum RegionKind {
    Function,
    /// A `try` body, which a `raise` carrying its label leaves for the
    /// handler it indexes, carrying that handler's arguments (one entry of
    /// `handlers` per handler), and whose `TryYield` carries `completes`:
    /// the `else`'s arguments, or the op's results when it has no `else`.
    TryBody {
        label: super::TryLabel,
        handlers: Vec<Vec<Reg>>,
        completes: Vec<Reg>,
        into_else: bool,
    },
    /// A `try`'s handlers or `else`, whose `TryYield` carries its op's
    /// results.
    TryPart(Vec<Reg>),
    /// An `if`'s then, elif, or else arm, ended by `Yield` with its
    /// op's results.
    IfArm(Vec<Reg>),
    /// An elif's condition region, ended by `ElifCond`, whose values enter
    /// its arm's `then_args` and the next region's `next_args`.
    ElifCond {
        then_args: Vec<Reg>,
        next_args: Vec<Reg>,
    },
    /// A loop's body, entered with its op's operands as its `args` and
    /// resumed by a `Continue` carrying them, left by a `Break` carrying its
    /// op's results.
    LoopBody {
        label: Option<super::LoopLabel>,
        args: Vec<Reg>,
        results: Vec<Reg>,
    },
    /// A `comptime if` arm, ended by `ComptimeYield` with its op's results.
    ComptimeIfArm(Vec<Reg>),
    /// A `comptime for`'s body, entered with its op's operands as its
    /// `args` and resumed by a `ComptimeContinue` carrying them, left by a
    /// `ComptimeBreak` carrying its op's results.
    ComptimeForBody {
        args: Vec<Reg>,
        results: Vec<Reg>,
    },
    ComptimeForElse,
    /// A `match` case, left by `MatchComplete` carrying its op's
    /// `results`, or by `MatchNext` carrying the next case's or the else
    /// region's arguments, `next_args`.
    MatchCase {
        next_args: Vec<Reg>,
        results: Vec<Reg>,
    },
}

/// One instruction's verification scope: the function it sits in, the
/// declarations its calls resolve against, its region, and the finding prefix
/// naming its block.
struct InstrCx<'a> {
    name: &'a str,
    prefix: &'a str,
    function: &'a MirFunction,
    declarations: &'a MirDeclarations,
    context: &'a RegionContext<'a>,
}

impl<'a> InstrCx<'a> {
    fn reg_ty(&self, register: Reg) -> Option<&'a Ty> {
        self.function.reg_types.get(&register.0)
    }
}

#[derive(Clone)]
struct ReferenceCapability<'a> {
    target: &'a Ty,
    permission: ReferencePermission,
}

struct GenericArgumentMaps {
    types: mojito_types::types::TySubst,
    values: HashMap<String, mojito_types::param_expr::ParamExpr>,
}

/// Whether `concrete` erases (`_REMOVED_ARG`) no struct argument
/// `erased` keeps, at any depth.
fn keeps_every_argument_of(erased: &Ty, concrete: &Ty) -> bool {
    use mojito_types::types::TyArg;
    let (Some((_, erased_args)), Some((_, concrete_args))) = (
        erased.kind().as_non_simd_struct(),
        concrete.kind().as_non_simd_struct(),
    ) else {
        return true;
    };
    erased_args
        .iter()
        .zip(concrete_args)
        .all(|(erased, concrete)| match (erased, concrete) {
            _ if concrete.is_removed() => erased.is_removed(),
            (TyArg::Ty(erased), TyArg::Ty(concrete)) => keeps_every_argument_of(erased, concrete),
            _ => true,
        })
}
