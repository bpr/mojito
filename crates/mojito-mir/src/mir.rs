//! MIR: a program's bodies as three-address code, the data model the
//! emitted ops are exported to and the elaborator's fragments are built in.
//!
//! Every subexpression is a `MirInstr` writing a fresh [`Reg`], and a write
//! goes through a **place** ([`MirPlace`] = a root variable + [`Proj`]
//! chain). A field is named by its name; a layout resolves it later.
//!
//! No source program is lowered here: the emitter (`mojito-emit`) builds a
//! body's `kgen.generator` ops from the checked program, and MIR is what
//! their export spells. This crate holds the model, the calling-convention
//! and lifecycle rules read over it, its verifier, and its printed text.

use mojito_ast::ast::{InfixOp, PrefixOp};
pub use mojito_checked::declaration::{
    FunctionDeclaration as MirFunctionDeclaration, SlotParameter,
    StructDeclaration as MirStructDeclaration, TraitDeclaration, TraitRequirement,
};
pub use mojito_checked::declarations::{
    Declarations as MirDeclarations, Signature, addressed_receiver, entry_parameter_ty,
    has_no_destructor, receiver_value_ty, struct_instance_in,
};
use mojito_common::token::SourceSpan;
use mojito_hir::hir::VarId;
use mojito_types::ct::{CtValue, ScalarConversion};
use mojito_types::mlir::{PopOp, SimdReduction};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{ParamDecl, Ty, TyArg};
use std::collections::{BTreeSet, HashMap, HashSet};

pub mod core;
mod ir;
pub use ir::*;
pub use mojito_ir::binder_scopes::{
    application_binders, application_scope, binder_scope, nested_application_scope,
    trait_owner_binders,
};
pub use mojito_ir::call_contract::{
    ArgumentBinding, Callee, ParameterContract, callable_bound_requirement, callable_contract,
    owned_convention, owned_register, receiver_ty,
};
pub use mojito_ir::consumes::{
    ConsumeJudge, DestroyLowering, destroy_lowering, destroy_witness, is_destroy_requirement,
    is_destroy_witness, untracked_reference_ty,
};
pub use mojito_ir::inline_cost::FreshSplice;
pub use mojito_ir::lifecycle_rules::{
    FunctionDeclarations, LifecycleSite, Relocated, StructDeclarations, constructor_call_arguments,
    constructs_from_one_value, forwards_trivially, relocated_types, use_constructor_member,
};
pub use mojito_ir::pack_deaths::{PackDeath, pack_deaths};
pub use mojito_ir::slots::{
    BINDING_SLOT_TAG, CALL_RESULT_SLOT, binding_slot_spelling, out_self_slot_of, owned_pack_slot,
    returns_out_self,
};
pub use mojito_ir::{
    Const, ErrorSlot, FuncRef, InlinedAt, LoopLabel, MirCaptureAccess, MirClosureCapture,
    MirInteriorOrigin, MirIntrinsicSubscript, MirLoan, MirLoc, MirParamArg, MirPlace,
    MirRefinedBound, MirResultAdapter, MirWitness, OwnedStep, PARAMETER_CONTEXT_FILE, Proj, Raises,
    Reg, SourcePoint, SpanTable, TryLabel, UNKNOWN_LOCATION_FILE, UseMode, consumed_place_handle,
    inline_frames, mir_place_handle_ty, place_holds_reference, place_value_ty,
    unknown_source_location, witness_arguments,
};
pub use mojito_ir::{
    aggregate_parts, destructor_rules, fold, inline_cost, interior_lattice, loan_lattice,
    move_lattice, read_only_memory, register_loan_lattice, splice, value_set,
};
pub mod text;
pub mod verify;
pub mod visit;

mod bound_calls;
pub use bound_calls::bound_call_contract;
use bound_calls::inflated_bound_call_contract;
mod call_addresses;
pub use call_addresses::{owned_operands, parameter_bindings};
pub use mojito_ir::call_bindings::{
    BoundOperand, MEM_TO_REG_SIZE_LIMIT, ParameterBinding, address_parameters_of,
    addressed_operand, by_address_parameter, by_address_receiver, call_operand_parameters,
    is_initializer, loaded_call_operands, loaded_indirect_call_operands, method_operand_parameters,
    owned_in_memory, owned_operand_positions, owned_signature_operand_positions,
    parameter_bindings_of, passes_receiver, passes_result_slot, reached_struct_fields,
    requirement_by_address_parameter, requirement_by_address_receiver,
    requirement_operand_parameters, signature_by_address_operands, signature_operand_parameters,
    spilled_call_operands, spilled_indirect_call_operands, struct_field_index_reaching,
};
mod call_defaults;
mod call_operands;
use call_operands::AddressedOperands;
pub use call_operands::{OperandAddresses, call_operands, operand_addresses};
pub use mojito_ir::lifecycle_rules::variant_payload_ty;
mod destroys;
use destroys::destroyed_structs;
pub use destroys::{Destroyed, StructFields, close_over_fields};
mod by_type_copies;
pub use by_type_copies::{CopyParts, copy_storage_by_parts};
mod by_type_drops;
pub use by_type_drops::{DropParts, destroy_storage_by_parts};
mod pointer_consumes;
pub use mojito_ir::scalar_truth::{TruthLowering, truth_lowering, zero_literal};
pub use pointer_consumes::{destroy_witness_call, fold_destroy_witnesses, lower_pointer_consumes};
mod lower_memory;
use lower_memory::spill_to_allocation;
pub use lower_memory::{entry_parameter_bindings_of, lower_memory, pass_result_slots};
pub use mojito_ir::memory_rules::{
    EntryRebinding, entry_rebinding, field_index, index_constant, projections_agree,
    spreads_open_pack,
};
mod method_calls;
pub use method_calls::witness_calls_as_method_calls;
mod param_uses;
pub use mojito_ir::parameter_rules::{
    Removals, UnreadParameters, has_parameters, is_lifecycle_constructor_call, is_view_cast,
    method_owner_params, supplied_parameter_arguments,
};
pub use param_uses::{unread_parameters_of, without_removed_forwards};
mod out_results;
pub use mojito_ir::pack_spreads::{
    SpreadExpansion, SpreadRead, concat_operand_elements, spread_expansion,
};
mod register_ends;
pub use register_ends::{BoundArgument, CallReceiver, RegisterEnds};
mod signature;
pub use mojito_ir::struct_reads::{LIFECYCLE_MEMBERS, LayoutReads, StructReads, table_member};
pub use signature::{BodySignature, body_slot_ty, signature_findings};
mod source_locations;
pub use source_locations::resolve_source_locations;
mod symbols;
pub use symbols::replace_symbol_uses;
mod type_construction;
pub use type_construction::{
    ConstructionTypes, RegisterTable, TypeConstructionError, construct_initializer,
    initializer_witness_call,
};
mod unused_args;
pub use mojito_ir::parameter_rules::{
    argument_candidates, declaration_without_arguments, removed_argument_operands,
    removed_call_operands,
};
pub use unused_args::{
    CallOperands, direct_call_target, without_removed_argument_forwards, without_removed_arguments,
};
use unused_args::{erase_retired_spills, used_parameters};
pub mod variadics;

/// A whole program's bodies, keyed by name.
///
/// The synthetic `__toplevel__` holds module initialization and explicit
/// legacy test snippets. Production compilation rejects executable file-scope
/// source statements.
#[derive(Debug, Clone)]
pub struct MirProgram {
    pub functions: Vec<(String, MirFunction)>,
    /// Declaration facts needed by execution, built once before any body.
    /// Backends consume this instead of rescanning the source AST.
    pub declarations: MirDeclarations,
    /// The verifiers' findings over the bodies. Backends must reject a
    /// program with any entry rather than executing a guessed fallback
    /// representation.
    pub invariant_errors: Vec<String>,
}

/// The synthetic module initializer, whose slots are the module's bindings.
pub const MODULE_INITIALIZER: &str = mojito_symbol::symbol::MODULE_INITIALIZER;

/// The symbol of the clone of `template` without its unused arguments,
/// upstream's `_REMOVED_ARG` generator, as `remove-unused-params` names
/// it.
pub fn removed_argument_symbol(template: &str) -> String {
    mojito_symbol::symbol::removed_argument_symbol(template)
}

/// The generator `symbol` is a clone of without its unused arguments
/// ([`removed_argument_symbol`]), a clone of a clone included; `symbol`
/// itself when it is none.
pub fn removed_argument_generator(symbol: &str) -> &str {
    mojito_symbol::symbol::removed_argument_generator(symbol)
}

/// The entry roots of a whole program.
///
/// They are `main` and the module initializer `__toplevel__`, each when the
/// program defines it. Source execution, artifact execution, and a native
/// executable all elaborate from these; any other root is an entry a native
/// caller requests by name.
pub fn entry_roots(program: &MirProgram) -> Vec<String> {
    ["main", MODULE_INITIALIZER]
        .into_iter()
        .filter(|entry| program.functions.iter().any(|(name, _)| name == entry))
        .map(str::to_string)
        .collect()
}

/// Concrete MIR: an elaborator's entry-rooted output, verified concrete.
///
/// It passed [`verify::verify_concrete`], so it names no symbolic type,
/// compile-time parameter, or erased-dispatch contract. The only constructor
/// runs that verification; a holder never has to know which verifier mode
/// ran.
#[derive(Debug, Clone)]
pub struct ConcreteMir(MirProgram);

impl ConcreteMir {
    /// Admit `program` as concrete, or return the verifier's findings.
    pub fn verified(program: MirProgram) -> Result<Self, Vec<String>> {
        let findings = verify::verify_concrete(&program);
        if findings.is_empty() {
            Ok(Self(program))
        } else {
            Err(findings)
        }
    }

    pub fn into_program(self) -> MirProgram {
        self.0
    }
}

/// Concrete MIR whose memory `lower-memory` lowered.
///
/// It holds no variable slot and no place, each parameter is an entry
/// register, and every
/// access to memory is a `pop.stack_allocation`, a GEP, a `pop.load`, or
/// a `pop.store`, as upstream's IR after `LowerLIT`. Each body counts the
/// registers it names and no more ([`trim_registers`]). It passed
/// [`verify::verify_lowered`]; the VM runs nothing else.
#[derive(Debug, Clone)]
pub struct LoweredMir(MirProgram);

impl LoweredMir {
    /// Admit `program` as lowered, or return the verifier's findings.
    pub fn verified(program: MirProgram) -> Result<Self, Vec<String>> {
        let findings = verify::verify_lowered(&program);
        if findings.is_empty() {
            Ok(Self(program))
        } else {
            Err(findings)
        }
    }

    pub fn into_program(self) -> MirProgram {
        self.0
    }
}

impl std::ops::Deref for LoweredMir {
    type Target = MirProgram;

    fn deref(&self) -> &MirProgram {
        &self.0
    }
}

impl std::ops::Deref for ConcreteMir {
    type Target = MirProgram;

    fn deref(&self) -> &MirProgram {
        &self.0
    }
}

/// Build the native layout's struct-field index from MIR declaration metadata.
///
/// Lives with MIR (not `native::layout`) so the layout vocabulary stays below
/// the MIR waist while this MIR-consuming constructor sits at it.
pub fn struct_field_index(
    declarations: &MirDeclarations,
) -> mojito_native_core::layout::StructFieldIndex {
    let mut index = mojito_native_core::layout::StructFieldIndex::default();
    for decl in &declarations.structs {
        index.insert(
            decl.name.clone(),
            decl.fields.iter().map(|(_, ty)| ty.clone()).collect(),
        );
    }
    index
}

/// Whether `place` reaches storage through a pointer stored below its
/// root: a non-final step of its storage that lands on a pointer.
///
/// Such a place is not its root's own storage; a backend reaches it by
/// chasing each stored pointer. The final step names the slot an access
/// lands on, not a step through it, so it never counts.
pub fn place_crosses_pointer(place: &MirPlace) -> bool {
    let storage = place.storage();
    let steps = storage.proj.len().min(storage.projection_tys.len());
    storage.projection_tys[..steps.saturating_sub(1)]
        .iter()
        .any(|ty| ty.is_pointer_layout())
}

fn sorted_map<K: Ord + serde::Serialize, V: serde::Serialize, S: serde::Serializer>(
    map: &HashMap<K, V>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serde::Serialize::serialize(
        &map.iter().collect::<std::collections::BTreeMap<_, _>>(),
        serializer,
    )
}
