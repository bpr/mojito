//! Stage 5: flatten the HIR's nested expressions into **A-Normal Form**.
//!
//! Every subexpression becomes a `MirInstr` writing a fresh [`Reg`] — three-
//! address code — so `foo(bar(x))` becomes `t0 = bar(x); t1 = foo(t0)`.
//!
//! The flattened form is what Stages 6–7 dataflow analysis (liveness / move /
//! borrow) runs over, and what the backends consume.
//!
//! One current limitation, intentional at this stage:
//! * **Fields/methods are name-based.** There is no type/layout info here, so
//!   member access keeps the field *name*; the backend resolves it to an offset
//!   (Tier-2) or a `Vec` index (Tier-1 VM).
//!
//! Entry points: [`lower_cfg`] turns one HIR [`Cfg`] (a function body) into a
//! [`MirFunction`]; [`lower_program`] lowers a whole program to one
//! [`MirFunction`] per `def` / struct method plus a synthetic `__toplevel__`.
//!
//! Writes go through a **place** ([`MirPlace`] = a root variable + [`Proj`]
//! chain), mirroring `rustc` MIR's place/rvalue split, so `p.items[i].x = e` and
//! `xs[i] += e` lower uniformly (indices evaluated once).

use mojito_ast::ast::DeclaredParam;
use mojito_ast::ast::{ArgConvention, InfixOp, ParamKind, PrefixOp};
use mojito_ast::call::{effective_keyword_only_index, regular_marker_index};
use mojito_ast::lang_items::LangItem;
use mojito_checked::checked::GenericSite;
use mojito_checked::checked::{
    CheckedConst, CheckedNodeId, CheckedOp, CheckedParamArg, CheckedProgram, CheckedStmt,
    CheckedStmtId, CheckedStmtOp, ResultConvention, WalkResult, Walked,
};
use mojito_checked::closure_uses::LoopIndex;
pub use mojito_checked::declaration::{
    FunctionDeclaration as MirFunctionDeclaration, SlotParameter,
    StructDeclaration as MirStructDeclaration, StructMember as MirStructMember, TraitDeclaration,
    TraitRequirement,
};
use mojito_checked::unit::LoweringUnit;
use mojito_common::timing;
use mojito_common::token::{DUMMY_SPAN, SourceSpan};
use mojito_hir::hir::{self, Cfg, HirInstr, Terminator, VarId};
use mojito_symbol::symbol::OverloadLookup;
use mojito_types::ct::{CtValue, ScalarConversion};
use mojito_types::mlir::{PopOp, SimdReduction};
use mojito_types::param_expr::fold::integer_value;
use mojito_types::param_expr::{ParamContext, ParamExpr};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::TyKind;
use mojito_types::types::{
    ConstraintOperand, GenericConstraint, ParamDecl, Ty, TyArg, tuple_elements,
};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

pub mod aggregate_parts;
pub mod call_graph;
pub mod core;
pub mod fold;
pub mod inline_cost;
mod ir;
pub use ir::*;
pub mod read_only_memory;
pub mod splice;
pub mod text;
pub mod verify;
pub mod visit;

mod bound_calls;
pub use bound_calls::{
    bound_call_contract, callable_bound_requirement, direct_from_inflated_bound_call,
    inflated_bound_call_contract,
};
mod call_addresses;
pub use call_addresses::{
    BoundOperand, ByAddressOperand, CallByAddress, MEM_TO_REG_SIZE_LIMIT, ParameterBinding,
    address_parameters, address_parameters_of, addressed_operand, addressed_receiver,
    addressed_registers, by_address_parameter, by_address_receiver, call_by_address_operands,
    call_operand_parameters, is_initializer, load_register_passable_operands, loaded_call_operands,
    loaded_indirect_call_operands, method_operand_parameters, names_initializer, owned_in_memory,
    owned_operand_positions, owned_operands, owned_signature_operand_positions, parameter_bindings,
    parameter_bindings_of, passes_receiver, passes_result_slot, read_addressed_operands,
    receiver_value_ty, requirement_by_address_parameter, requirement_by_address_receiver,
    requirement_operand_parameters, signature_by_address_operands, signature_operand_parameters,
    spilled_call_operands, spilled_indirect_call_operands, store_owned_in_memory_operands,
    subscript_operand_parameters, subscript_requirement_operand_parameters,
};
mod call_operands;
pub use call_operands::{
    AddressedOperands, CallOperand, OperandAddresses, OperandSlot, call_operands, callee_slots,
    operand_addresses,
};
mod call_defaults;
pub use call_defaults::fill_omitted_arguments;
mod call_results;
mod callable_values;
pub use callable_values::{callable_targets, nested_instructions};
mod calls;
mod constructor_calls;
pub use constructor_calls::{name_constructors, use_constructor_member, variant_payload_ty};
mod copies;
pub use copies::{Relocated, StructDeclarations, relocated_structs, relocated_types};
mod copy_calls;
pub use copy_calls::{
    FunctionDeclarations, constructs_from_one_value, forward_trivial_copies,
    forward_trivial_lifecycles, forward_unnamed_moves, lower_copies_and_moves,
};
mod teardown_calls;
pub use teardown_calls::name_teardown_destructors;
mod destroys;
pub use destroys::{Destroyed, StructFields, close_over_fields, destroyed_structs};
mod by_type_copies;
pub use by_type_copies::{CopyParts, copy_storage_by_parts, expand_by_type_copies};
mod by_type_drops;
pub use by_type_drops::{DropParts, destroy_storage_by_parts, expand_by_type_drops};
mod drop_calls;
pub use drop_calls::lower_drops;
mod pointer_consumes;
pub use pointer_consumes::{
    ConsumeJudge, DestroyLowering, destroy_lowering, destroy_witness_call, fold_destroy_witnesses,
    is_destroy_requirement, is_destroy_witness, lower_pointer_consumes,
};
mod scalar_truth;
pub use scalar_truth::lower_scalar_truth;
mod facts;
mod legacy_places;
pub mod link;
mod lower_expr;
mod lower_memory;
pub use lower_memory::{
    EntryRebinding, entry_parameter_bindings, entry_parameter_bindings_of, entry_rebinding,
    lower_functions_memory, lower_memory, lower_parametric_function_memory,
    lower_parametric_functions_memory, pass_result_slots, rebind_entry_registers,
    spill_to_allocation,
};
mod lower_stmt;
mod method_calls;
pub use method_calls::{
    call_resolved_methods, call_witnesses, directly_called_method, method_call_witness,
    witness_calls_as_method_calls, witness_method_call,
};
mod subscript_calls;
pub use subscript_calls::call_subscript_accessors;
mod node;
mod pack_drops;
pub use pack_drops::refine_pack_drops;
mod param_uses;
pub use param_uses::{
    Removals, UnreadParameters, has_no_destructor, lifecycle_callees, member_receiver_ty,
    method_owner_params, named_lifted_bodies, unread_parameters, unread_parameters_of,
    with_removed_forwards_erased, without_removed_forwards,
};
mod out_results;
pub use out_results::{out_self_slot, returns_out_self, upgrade_initializer_results};
mod pack_spreads;
pub use pack_spreads::{SpreadExpansion, SpreadRead, concat_operand_elements, spread_expansion};
mod register_ends;
pub use register_ends::{
    ArgumentBinding, BoundArgument, CallArguments, CallReceiver, Callee, ParameterContract,
    RegisterEnds, owned_register, owned_result_regs, receiver_ty, region_argument_regs,
};
mod signature;
pub use signature::{Signature, body_slot_ty, entry_parameter_ty, signature_findings};
mod struct_reads;
pub use struct_reads::{
    LIFECYCLE_MEMBERS, LayoutReads, StructReads, struct_layout_reads, table_member,
};
mod source_locations;
pub use source_locations::{
    PARAMETER_CONTEXT_FILE, SourcePoint, UNKNOWN_LOCATION_FILE, inline_frames,
    resolve_source_locations, unknown_source_location,
};
mod symbols;
pub use symbols::{SymbolTable, replace_symbol_uses};
mod try_finally;
use try_finally::TryParts;
mod type_construction;
pub use type_construction::{
    ConstructionTypes, RegisterTable, TypeConstructionError, construct_initializer,
    construct_type_parameters, initializer_witness_call, storage_construction, struct_copy,
    upgrade_initializer_witnesses,
};
mod unused_args;
mod write_back;
pub use unused_args::{
    CallOperands, declaration_without_arguments, direct_call_target, erase_removed_operands,
    erase_retired_spills, read_entry_registers, removed_argument_clone, removed_argument_operands,
    removed_call_operands, rewrite_removed_argument_calls, shed_subscript_contract,
    shed_subscript_operands, unused_arguments, used_parameters,
    with_removed_argument_forwards_erased, without_removed_argument_forwards,
    without_removed_arguments,
};
pub mod variadics;

/// Lower a whole HIR control-flow graph (one function body) into a
/// `MirFunction`.
///
/// Each HIR block becomes a MIR block (same order); a single [`Flatten`]
/// threads the register counter, the variable interner (seeded from `cfg.vars`
/// so IDs agree with the HIR), and the span table across the whole function.
/// Expression and statement control flow are the structured region ops,
/// upstream's `hlcf` form.
pub fn lower_cfg(cfg: &Cfg) -> MirFunction {
    lower_cfg_nested(
        cfg,
        HashMap::new(),
        &HashMap::new(),
        &std::sync::Arc::default(),
        false,
        &[],
        &[],
        &[],
        &CaptureSlots::default(),
        &EnclosingBinders::default(),
        &mut ComptimeThunks::default(),
        None,
        None,
    )
}

/// A whole program's worth of lowered functions, keyed by name.
///
/// The synthetic `__toplevel__` holds module initialization and explicit
/// legacy test snippets. Production compilation rejects executable file-scope
/// source statements.
#[derive(Debug, Clone)]
pub struct MirProgram {
    pub functions: Vec<(String, MirFunction)>,
    /// Declaration facts needed by execution, normalized once while lowering.
    /// Backends consume this instead of rescanning the source AST.
    pub declarations: MirDeclarations,
    /// Violations of the checked-program contract discovered while lowering.
    /// Backends must reject a program with any entry rather than executing a
    /// guessed fallback representation.
    pub invariant_errors: Vec<String>,
}

/// The synthetic module initializer, whose slots are the module's bindings.
pub const MODULE_INITIALIZER: &str = mojito_symbol::symbol::MODULE_INITIALIZER;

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

    /// Run `rewrite` over the admitted program and re-admit it, verifying
    /// again only the bodies `rewrite` reports it changed, by index into the
    /// function list it leaves.
    ///
    /// `rewrite` rewrites bodies, leaving the declarations of the functions
    /// that stay as admitted, and may remove a function no remaining body
    /// names, with its declaration, as [`Self::pruned`]'s symbol pass does:
    /// the call-graph pass of a pipeline erases each function its walk left
    /// dead. A debug build re-verifies the whole program, which catches a
    /// change `rewrite` did not report and a removal a remaining symbol
    /// still names.
    pub fn rewrite_program(
        mut self,
        rewrite: impl FnOnce(&mut MirProgram) -> Vec<usize>,
    ) -> Result<Self, Vec<String>> {
        let changed = rewrite(&mut self.0);
        if cfg!(debug_assertions) {
            return Self::verified(self.0);
        }
        let findings: Vec<String> = changed
            .into_iter()
            .filter_map(|at| self.0.functions.get(at))
            .flat_map(|(name, function)| {
                verify::verify_concrete_function_in(name, function, &self.0.declarations)
            })
            .collect();
        if findings.is_empty() {
            Ok(self)
        } else {
            Err(findings)
        }
    }

    /// Run `prune` over the admitted program and re-admit it: a symbol
    /// pass that only removes functions and declarations, after pointing
    /// every reference to a removed function at an identical one that
    /// stays, so every remaining body is as admitted up to the functions
    /// it names. A debug build re-verifies the whole program, which catches
    /// a removal a remaining symbol still names.
    pub fn pruned(mut self, prune: impl FnOnce(&mut MirProgram)) -> Result<Self, Vec<String>> {
        prune(&mut self.0);
        if cfg!(debug_assertions) {
            return Self::verified(self.0);
        }
        Ok(self)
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

/// A program's MIR declarations: its own, and those of the package it
/// imports, if any, which a lookup resolves on first use.
///
/// Look a declaration up by name through [`Self::function`] and
/// [`Self::structure`]: `structs` and `functions` hold the program's own
/// declarations alone, and an own declaration hides a package one of the
/// same name.
#[derive(Debug, Clone, Default)]
pub struct MirDeclarations {
    pub structs: Vec<MirStructDeclaration>,
    pub functions: Vec<MirFunctionDeclaration>,
    /// Every trait the program itself declares, sorted by name; an
    /// imported package's resolve through [`Self::trait_declaration`]. A
    /// compiler-known type conforms to a trait [`Self::declares_trait`]
    /// names to none, and to any other by its shape
    /// (`mojito_types::conformance::leaf_conforms`).
    pub traits: Vec<TraitDeclaration>,
    /// The imported package's declarations, attached by
    /// [`link::link_declarations`].
    pub imported: Option<link::ImportedDeclarations>,
    /// The declared lists of the collectors a body binds, which lowering
    /// spells a `*xs` parameter's body type over before the package links;
    /// a phase after the link reads them through
    /// [`Self::collector_decls`].
    pub collectors: variadics::CollectorParams,
}

impl MirDeclarations {
    /// The function declaration lowered as `name`.
    pub fn function(&self, name: &str) -> Option<&MirFunctionDeclaration> {
        self.functions
            .iter()
            .find(|declaration| declaration.lowered_name == name)
            .or_else(|| self.imported.as_ref()?.function(name))
    }

    /// The struct declaration `name`.
    pub fn structure(&self, name: &str) -> Option<&MirStructDeclaration> {
        self.structs
            .iter()
            .find(|declaration| declaration.name == name)
            .or_else(|| self.imported.as_ref()?.structure(name))
    }

    /// The declared lists of `VariadicList` and `VariadicPack`, which a
    /// collector's type is spelled over.
    pub fn collector_decls(&self) -> mojito_types::types::CollectorDecls<'_> {
        mojito_types::types::CollectorDecls {
            list: self.struct_params(LangItem::VariadicList.linked()),
            pack: self.struct_params(LangItem::VariadicPack.linked()),
        }
    }

    /// The declared lists a `VariadicList`'s construction is spelled over:
    /// the struct's and its `@implicit` constructor's.
    pub fn list_decls(&self) -> variadics::ListDecls<'_> {
        variadics::ListDecls {
            list: self.struct_params(LangItem::VariadicList.linked()),
            constructor: self
                .function(mojito_ast::lang_items::LangMethod::VariadicListInit.symbol())
                .map_or(&[][..], |declaration| declaration.param_decls.as_slice()),
        }
    }

    /// The compile-time parameters the struct `name` declares, none for an
    /// undeclared one.
    pub fn struct_params(&self, name: &str) -> &[ParamDecl] {
        self.structure(name)
            .map_or(&[][..], |declaration| declaration.param_decls.as_slice())
    }

    /// The symbol of the lifecycle member `member` (`__deinit__`,
    /// `__copyinit__`, `__moveinit__`) the struct `name` owns, from its
    /// declaration's member table.
    pub fn lifecycle_member(&self, name: &str, member: &str) -> Option<&str> {
        self.structure(name)?.member(member)
    }

    /// The lifecycle member `member` of the struct `ty` names, `None` for a
    /// struct without one or any other type.
    pub fn struct_member(&self, ty: &Ty, member: &str) -> Option<&str> {
        match ty.kind() {
            struct_ty if let Some((name, _)) = struct_ty.as_non_simd_struct() => {
                self.lifecycle_member(name, member)
            }
            _ => None,
        }
    }

    /// The member a call through a bound runs on a `receiver`.
    ///
    /// It is the one the receiver's struct (a reference's referent's, an
    /// instance's template's, a `SIMD` application's among them) records in
    /// its witness tables for the requirement whose dispatch symbol is
    /// `requirement`, as upstream's substitution folds the witness lookup
    /// at any conforming struct; `None` for any other type, or a struct
    /// that records none.
    pub fn witness(&self, receiver: &Ty, requirement: &str) -> Option<&str> {
        match receiver.kind() {
            TyKind::Ref(reference) => self.witness(&reference.referent, requirement),
            TyKind::Struct(name, _) => self
                .structure(mojito_types::types::struct_template(name))?
                .witness(requirement),
            _ => None,
        }
    }

    /// The `__call__` a call through a `def(...)` bound runs on a
    /// `receiver`: the member the receiver's struct (a reference's
    /// referent's, an instance's template's) records for its `def(...)`
    /// conformance, the one requirement of that function-type trait. A
    /// bound spelled over a callee's binders names the requirement under
    /// a signature the struct's table never spells, so the conformance is
    /// found by its trait. `None` for any other type, or a struct
    /// declaring none.
    pub fn callable_witness(&self, receiver: &Ty) -> Option<&str> {
        match receiver.kind() {
            TyKind::Ref(reference) => self.callable_witness(&reference.referent),
            struct_ty if let Some((name, _)) = struct_ty.as_non_simd_struct() => self
                .structure(mojito_types::types::struct_template(name))?
                .callable_witness(),
            _ => None,
        }
    }

    /// The type the associated projection `base.name[args]` names: the
    /// member the struct `base` names (an instance's template's) declares,
    /// at `base`'s arguments; `None` for any other base, or a member the
    /// struct does not declare closed there.
    pub fn associated_type(&self, base: &Ty, name: &str, args: &[TyArg]) -> Option<Ty> {
        let (struct_name, arguments) = base.kind().as_non_simd_struct()?;
        self.structure(mojito_types::types::struct_template(struct_name))?
            .associated_type(arguments, name, args)
    }

    /// The copy initializer a copy construction (`T(copy=x)`) of `ty` runs:
    /// the `__copyinit__` the struct `ty` names (an instance's template's)
    /// records in its member table. `None` for a struct whose copy is its
    /// trivial fieldwise copy, and any other type.
    pub fn copy_initializer(&self, ty: &Ty) -> Option<&str> {
        match ty.kind() {
            TyKind::Struct(name, _) => {
                self.lifecycle_member(mojito_types::types::struct_template(name), "__copyinit__")
            }
            _ => None,
        }
    }

    /// The destructor a drop of a value of type `ty` names: the `__deinit__`
    /// its struct's member table records, `None` for a struct without one
    /// or any other type. Drop producers name it; consumers read the drop.
    pub fn destructor(&self, ty: &Ty) -> Option<&str> {
        self.struct_member(ty, "__deinit__")
    }

    /// Whether the program or its package declares the trait `name`,
    /// decoding nothing.
    pub fn declares_trait(&self, name: &str) -> bool {
        self.own_trait(name).is_some()
            || self
                .imported
                .as_ref()
                .is_some_and(|imported| imported.package().declares_trait(name))
    }

    /// The trait declaration `name`: the program's own, else its package's,
    /// decoded on first use.
    pub fn trait_declaration(&self, name: &str) -> Option<&TraitDeclaration> {
        self.own_trait(name)
            .or_else(|| self.imported.as_ref()?.trait_declaration(name))
    }

    /// Every trait declaration: the program's own, then each of its
    /// package's the program does not declare, decoded on first use.
    pub fn trait_declarations(&self) -> impl Iterator<Item = &TraitDeclaration> {
        let imported = self.imported.iter().flat_map(move |imported| {
            imported
                .package()
                .traits()
                .filter(|name| self.own_trait(name).is_none())
                .filter_map(|name| imported.trait_declaration(name))
        });
        self.traits.iter().chain(imported)
    }

    /// Whether the declared trait `candidate` refines `required`, directly
    /// or through its parents (`Comparable` refines `Equatable`).
    pub fn trait_refines(&self, candidate: &str, required: &str) -> bool {
        mojito_types::conformance::refines(
            &|name| {
                self.trait_declaration(name)
                    .map(|declaration| declaration.refines.as_slice())
            },
            candidate,
            required,
        )
    }

    /// Whether the declared trait `candidate` is the lang trait `item` or
    /// refines it.
    pub fn is_or_refines(&self, candidate: &str, item: LangItem) -> bool {
        candidate == item.linked() || self.trait_refines(candidate, item.linked())
    }

    /// The declaration a value of the struct type `ty` instantiates, beside
    /// the arguments it is read at. Upstream's `SIMD[dt, n]` is its
    /// instance, which the elaborator declares for every closed `SIMD` a
    /// body holds ([`mojito_symbol::symbol::member_table_name`]), read at no
    /// arguments; any other application, and a `SIMD` with no declared
    /// instance (the source program's, or one no body holds), reads the
    /// template it names at its own arguments, a numeric literal's
    /// field-less `IntLiteral` or `FloatLiteral` among them.
    pub fn struct_instance<'t>(&self, ty: &'t Ty) -> Option<(&MirStructDeclaration, &'t [TyArg])> {
        struct_instance_in(ty, |name| self.structure(name))
    }

    /// The declaration position of the field `field` of a value of the
    /// struct type `ty` ([`Self::struct_instance`]).
    pub fn field_position(&self, ty: &Ty, field: &str) -> Option<usize> {
        let (declaration, _) = self.struct_instance(ty)?;
        declaration
            .fields
            .iter()
            .position(|(candidate, _)| candidate == field)
    }

    /// The fields of a value of the declared struct type `ty` at its
    /// arguments ([`Self::struct_instance`],
    /// [`mojito_types::types::struct_field_types`]); `None` for any other
    /// type, or one whose fields its arguments do not close. A struct
    /// applied to its type pack element by element (`Tuple[Int, Int]`)
    /// binds the pack to the list of those types
    /// ([`mojito_types::types::declared_pack_arguments`]), as its
    /// construction does.
    pub fn field_types(&self, ty: &Ty) -> Option<Cow<'_, [(String, Ty)]>> {
        let (declaration, arguments) = self.struct_instance(ty)?;
        let decls = declaration.argument_view();
        let view = declaration.view_arguments(arguments);
        let fields = mojito_types::types::struct_field_types(
            &decls,
            &mojito_types::types::declared_pack_arguments(&declaration.name, &decls, &view),
            &declaration.fields,
        )?;
        let decls = &declaration.param_decls;
        if ParamDecl::mutability_binders(decls).next().is_none() {
            return Some(fields);
        }
        // An origin's `mut=` binder is no argument binder, but a field type
        // may read it (`Span[Self.T, Self.origin]`).
        fields
            .iter()
            .map(|(name, field)| {
                mojito_types::types::bind_instance_mutabilities(decls, arguments, field, &|name| {
                    self.structure(name)
                        .map(|structure| structure.param_decls.as_slice())
                })
                .map(|field| (name.clone(), field))
            })
            .collect::<Option<Vec<_>>>()
            .map(Cow::Owned)
    }

    /// The element types a `kgen.struct.gep` of a pointer to a value of
    /// `ty` indexes, in layout order: a declared struct's fields
    /// ([`Self::field_types`]), a literal struct's elements, or a `SIMD`'s
    /// one `!kgen.simd` field. `None` for any other type.
    pub fn struct_gep_fields(&self, ty: &Ty) -> Option<Vec<Ty>> {
        if let Some(storage) = mojito_types::types::simd_storage(ty) {
            return Some(vec![storage]);
        }
        match ty.kind() {
            TyKind::Tuple(elements) | TyKind::RuntimePack(elements) => Some(elements.clone()),
            _ => self
                .field_types(ty)
                .map(|fields| fields.iter().map(|(_, field)| field.clone()).collect()),
        }
    }

    /// Whether a copy of a value of `ty` is the value itself, as upstream's
    /// parser loads a register-passable trivial value into an SSA value: a
    /// compiler-known type upstream declares `TrivialRegisterPassable`
    /// (`types::trivially_register_passable_leaf`), or a struct that
    /// declares it unconditionally, directly or through a refining trait.
    /// The trait forbids a custom copy constructor or destructor and requires
    /// every field to conform, so such a struct also owns no
    /// `__copyinit__` or `__deinit__` and holds only fields this answers
    /// for, each judged at the struct's arguments ([`Self::field_types`]).
    /// A field the arguments leave open answers no, and a conditional
    /// conformance until the elaborator decides it. A type parameter
    /// answers yes where a bound is or refines `TrivialRegisterPassable`,
    /// since every type it binds is one of these. A `thin` function value
    /// answers yes: it is a bare code pointer, which the pin declares
    /// `TrivialRegisterPassable` (`conforms_to` over a `def(Int) thin ->
    /// Int` is `True`), where a capturing one holds its environment.
    pub fn copy_is_identity(&self, ty: &Ty) -> bool {
        if mojito_types::types::trivially_register_passable_leaf(ty.kind()) {
            return true;
        }
        let name = match ty.kind() {
            TyKind::Func(func) => {
                return matches!(
                    func.environment,
                    mojito_types::origin::CallableEnvironment::Thin
                );
            }
            struct_ty if let Some((name, _)) = struct_ty.as_non_simd_struct() => name,
            TyKind::Param { bounds, .. } => {
                return bounds
                    .iter()
                    .any(|bound| self.is_or_refines(bound, LangItem::TrivialRegisterPassable));
            }
            _ => return false,
        };
        self.structure(name).is_some_and(|declaration| {
            self.declares_trivial_register_passable(declaration)
                && self.field_types(ty).is_some_and(|fields| {
                    fields.iter().all(|(_, field)| self.copy_is_identity(field))
                })
        })
    }

    /// The one field a value of the struct `name` is held as below the MIR
    /// waist, as upstream's `LowerKGENToLLVM` lowers a register-passable
    /// `!kgen.struct` of one element to that element: the pin's
    /// unoptimized LLVM passes `L(TrivialRegisterPassable){v: Int}` as
    /// `i64`, and `R(Movable, RegisterPassable){v: Int}` with a
    /// `__deinit__` as `i64` too. The struct declares `RegisterPassable` or
    /// `TrivialRegisterPassable` unconditionally
    /// ([`MirStructDeclaration::register_passable`], decided on the
    /// template) and has exactly one field; the trait already requires that
    /// field to conform, and the answer is the declaration's, so every
    /// instance of a template, erased ones included, agrees. A lifecycle
    /// member runs on the held value, taking and returning it as its field.
    pub fn register_field(&self, name: &str) -> Option<&(String, Ty)> {
        let declaration = self.structure(name)?;
        match declaration.fields.as_slice() {
            [field] if declaration.register_passable => Some(field),
            _ => None,
        }
    }

    /// Whether `ty` is an instance of a struct carrying
    /// `@__transparent_wrapper` ([`MirStructDeclaration::transparent_wrapper`]),
    /// which upstream's `LowerLIT` replaces by its one field.
    pub fn transparent_wrapper(&self, ty: &Ty) -> bool {
        self.struct_instance(ty)
            .is_some_and(|(declaration, _)| declaration.transparent_wrapper)
    }

    /// Whether a value of `ty` is its one field once upstream's `LowerLIT`
    /// has run (`SingletonTypeHelper`): a register-passable
    /// [`Self::transparent_wrapper`] of one field (`Int`, `Bool`,
    /// `Pointer`), whose creation and field read are no operation there.
    /// Any other struct of one field stays a `!kgen.struct`.
    pub fn flattened_singleton(&self, ty: &Ty) -> bool {
        self.transparent_wrapper(ty)
            && self
                .struct_gep_fields(ty)
                .is_some_and(|fields| fields.len() == 1)
            && self.register_passable(ty)
    }

    /// The type LLVM translation sees for a value of `ty`: a struct whose
    /// declaration ([`Self::struct_instance`]) [`Self::register_field`]
    /// answers for is its one field at the struct's arguments
    /// ([`Self::field_types`]), unwrapped again while the field is such a
    /// struct, as upstream's `LowerKGENToLLVM` lowers it; any other type is
    /// itself. A `SIMD` is its instance's `!kgen.simd` storage field. A
    /// literal struct (`TyKind::Tuple`, upstream's `!kgen.struct`) is never
    /// unwrapped, even of one element. A `Pointer` application is the
    /// opaque pointer in its own address space, `LowerKGENToLLVM`'s
    /// `ptr addrspace(N)` (a `!kgen.pointer` to `None`), whichever instance
    /// the program's one `Pointer` declaration was laid out from.
    /// No origin's `mut=` value changes a layout, so each is deferred.
    pub fn translated_type(&self, ty: &Ty) -> Ty {
        let mut translated = mojito_types::types::map_struct_arguments(ty, &|name, arguments| {
            self.structure(name).map_or_else(
                || arguments.clone(),
                |structure| {
                    mojito_types::types::defer_mutability_arguments(
                        &structure.param_decls,
                        arguments.clone(),
                    )
                },
            )
        });
        loop {
            if let Some((_, space)) = translated.kind().pointer_layout() {
                return Ty::kgen_pointer(Ty::none(), space);
            }
            let Some((declaration, _)) = self.struct_instance(&translated) else {
                return translated;
            };
            let field = self
                .register_field(&declaration.name)
                .and_then(|_| self.field_types(&translated))
                .and_then(|fields| match fields.as_ref() {
                    [(_, field)] => Some(field.clone()),
                    _ => None,
                });
            match field {
                Some(field) => translated = field,
                None => return translated,
            }
        }
    }

    /// The type LLVM translation sees for an LLVM intrinsic call's operand
    /// or result of `ty`: [`Self::translated_type`], with a literal
    /// struct's elements each translated, as `LowerKGENToLLVM` lowers a
    /// `!kgen.struct` element-wise (`vector.deinterleave2`'s result).
    pub fn translated_intrinsic_type(&self, ty: &Ty) -> Ty {
        let translated = self.translated_type(ty);
        match translated.kind() {
            TyKind::Tuple(elements) => TyKind::Tuple(
                elements
                    .iter()
                    .map(|element| self.translated_intrinsic_type(element))
                    .collect(),
            )
            .into(),
            _ => translated,
        }
    }

    /// Whether a value of `ty` is register-passable, as upstream's
    /// `getRegisterPassability` answers anything but `MemoryOnly`: a type
    /// whose copy is the value itself ([`Self::copy_is_identity`]), a
    /// `StringLiteral` or `None`, an MLIR type (`!kgen.string`,
    /// `!kgen.generator`) or a
    /// function value other than a closure's storage (a struct), which
    /// upstream holds as a raw MLIR value, a tuple or pack of
    /// register-passable elements, a type parameter bound by
    /// `RegisterPassable` or a refinement of it, or a struct declaring
    /// `RegisterPassable` or `TrivialRegisterPassable` unconditionally,
    /// directly or through a refining trait, or conditionally where its
    /// conditions hold at the struct's arguments, as upstream's
    /// `getRegisterPassability` judges a conditional conformance at the
    /// instance (`Optional[Int]`). Anything else is memory-only, which
    /// upstream passes to and returns from a call by address: a conditional
    /// conformance its arguments leave open and a type parameter with no
    /// such bound included, as `MemoryOnly` is upstream's default.
    pub fn register_passable(&self, ty: &Ty) -> bool {
        if self.copy_is_identity(ty) {
            return true;
        }
        match ty.kind() {
            kind if kind.is_string_literal() => true,
            TyKind::None
            | TyKind::KgenString
            | TyKind::KgenDeferred
            | TyKind::KgenTarget
            | TyKind::Generator(_)
            | TyKind::PopIntLiteral
            | TyKind::PopFloatLiteral => true,
            TyKind::Func(_) | TyKind::GenericFunc(_) => true,
            TyKind::Tuple(items) | TyKind::RuntimePack(items) => {
                items.iter().all(|item| self.register_passable(item))
            }
            TyKind::PopArray { element, .. } => self.register_passable(element),
            TyKind::Param { bounds, .. } => bounds
                .iter()
                .any(|bound| self.refines_register_passable(bound)),
            struct_ty if let Some((name, arguments)) = struct_ty.as_non_simd_struct() => {
                self.structure(name).is_some_and(|declaration| {
                    declaration.declared.iter().any(|row| {
                        self.refines_register_passable(&row.trait_name)
                            && (matches!(
                                row.conditions.as_slice(),
                                [GenericConstraint::Bool(true)]
                            ) || row_holds_at(
                                &row.conditions,
                                &declaration.argument_view(),
                                &declaration.view_arguments(arguments),
                                &|ty, trait_name| self.passability_conformance(ty, trait_name),
                            ) == Some(true))
                    })
                })
            }
            _ => false,
        }
    }

    /// Whether the struct `name` declares itself register-passable for
    /// every instance: a `RegisterPassable` or `TrivialRegisterPassable`
    /// conformance, direct or through a refining trait, under no
    /// condition, as its declaration records
    /// ([`MirStructDeclaration::register_passable`]). It is upstream's
    /// `getRegisterPassability` of the struct's own `Self`, which judges a
    /// conditional conformance by its generic default, `MemoryOnly`.
    pub fn declares_register_passable(&self, name: &str) -> bool {
        self.structure(name)
            .is_some_and(|declaration| declaration.register_passable)
    }

    /// Whether `ty` conforms to `trait_name` where the trait is one
    /// register-passability decides: `RegisterPassable` by
    /// [`Self::register_passable`], `TrivialRegisterPassable` by
    /// [`Self::copy_is_identity`], and an `IsTrivially*` predicate by
    /// [`Self::trivial_lifecycle`]; `None` for any other trait.
    fn passability_conformance(&self, ty: &Ty, trait_name: &str) -> Option<bool> {
        match LangItem::of_linked(trait_name) {
            Some(LangItem::RegisterPassable) => Some(self.register_passable(ty)),
            Some(LangItem::TrivialRegisterPassable) => Some(self.copy_is_identity(ty)),
            _ => mojito_types::types::trivial_predicate_name(trait_name)
                .and_then(|kind| self.trivial_lifecycle(ty, kind)),
        }
    }

    /// Whether `ty`'s `kind` lifecycle operation is trivial, as upstream's
    /// `IsTrivially*[T]` answers: yes for a `TrivialRegisterPassable` type
    /// ([`Self::copy_is_identity`]), and for a struct whose row for the
    /// predicate holds at its arguments; `None` where the arguments, or a
    /// type parameter, leave it open.
    fn trivial_lifecycle(
        &self,
        ty: &Ty,
        kind: mojito_types::types::TrivialLifecycle,
    ) -> Option<bool> {
        if self.copy_is_identity(ty) {
            return Some(true);
        }
        let (name, arguments) = ty.kind().as_non_simd_struct()?;
        let declaration = self.structure(name)?;
        let spelling = mojito_types::types::trivial_predicate_spelling(kind);
        declaration
            .conformances
            .iter()
            .find(|row| row.trait_name == spelling)
            .map_or(Some(false), |row| {
                row_holds_at(
                    &row.conditions,
                    &declaration.argument_view(),
                    &declaration.view_arguments(arguments),
                    &|ty, trait_name| self.passability_conformance(ty, trait_name),
                )
            })
    }

    /// Record each struct's declaration-level register-passability
    /// ([`MirStructDeclaration::register_passable`]) from its declared rows,
    /// before the elaborator decides any condition.
    fn decide_register_passability(&mut self) {
        let decided: Vec<bool> = self
            .structs
            .iter()
            .map(|declaration| {
                declaration.declared.iter().any(|row| {
                    self.refines_register_passable(&row.trait_name)
                        && matches!(row.conditions.as_slice(), [GenericConstraint::Bool(true)])
                })
            })
            .collect();
        for (declaration, register_passable) in self.structs.iter_mut().zip(decided) {
            declaration.register_passable = register_passable;
        }
    }

    /// Whether `declaration` declares `TrivialRegisterPassable`
    /// unconditionally, directly or through a refining trait, and so owns no
    /// `__copyinit__` or `__deinit__`, which the trait forbids.
    fn declares_trivial_register_passable(&self, declaration: &MirStructDeclaration) -> bool {
        declaration.declared.iter().any(|row| {
            self.is_or_refines(&row.trait_name, LangItem::TrivialRegisterPassable)
                && matches!(row.conditions.as_slice(), [GenericConstraint::Bool(true)])
        }) && ["__copyinit__", "__deinit__"]
            .iter()
            .all(|member| declaration.member(member).is_none())
    }

    /// Whether `trait_name` is or refines `RegisterPassable` or
    /// `TrivialRegisterPassable`.
    fn refines_register_passable(&self, trait_name: &str) -> bool {
        [
            LangItem::RegisterPassable,
            LangItem::TrivialRegisterPassable,
        ]
        .into_iter()
        .any(|item| self.is_or_refines(trait_name, item))
    }

    /// Whether dropping a value of `ty` runs no code, as upstream's
    /// `IsTriviallyDeinitable` answers: a compiler-known scalar
    /// ([`has_no_destructor`]), a pointer or reference, a parametric
    /// function type no runtime value has, a function value that captures
    /// nothing, a `Tuple`'s private storage (upstream's trivially
    /// destructible `!kgen.struct`; the declared `Tuple.__deinit__`
    /// destroys the elements), a pack or `Variant` storage of such types,
    /// as `_DefaultVariantStorage`'s `__unsafe_is_trivially_deinitable`
    /// answers, a `!pop.array`, which never destroys its elements, a struct
    /// with no explicit-destroy obligation whose `IsTriviallyDeinitable` row
    /// holds at its arguments, as upstream's `CheckLifetimes` binds a
    /// destructor's `__unsafe_is_trivially_deinitable` witness to the
    /// instance's parameters and calls none where it is `True`
    /// (`VariadicList[T, False]`), or a struct with no declared destructor
    /// whose every field answers so, judged at the struct's
    /// arguments ([`Self::field_types`]) or, when they leave one open, as
    /// declared. A destructor the struct's `IsTriviallyDeinitable`
    /// conformance conditions on its fields is the synthesized one, which
    /// only destroys them, so it runs no code where they run none: the
    /// conformance holds at those arguments (`P[Int]` over a field `T`). A
    /// struct whose `IsTriviallyDeinitable` row holds no condition, which no
    /// instance satisfies, answers no, whether or not its member table
    /// still lists the destructor an instance inlined everywhere. A type
    /// parameter answers yes where a bound is or refines
    /// `TrivialRegisterPassable`, whose conformer has the synthesized
    /// trivial `__deinit__` and no custom one, so every type it binds
    /// answers yes. Any other type parameter, an associated type, and
    /// anything unknown answer no.
    pub fn drop_runs_no_code(&self, ty: &Ty) -> bool {
        self.drop_runs_no_code_within(ty, &mut Vec::new())
    }

    /// Whether copying a value of `ty` runs no initializer, as upstream's
    /// `IsTriviallyCopyable` answers: a value whose copy is the identity
    /// ([`Self::copy_is_identity`]), a compiler-known value with no
    /// destructor ([`has_no_destructor`]), a pointer or reference, a
    /// function value that captures nothing, compiler-private tuple, pack,
    /// or `Variant` storage of such types, as
    /// `_DefaultVariantStorage`'s `__unsafe_is_trivially_copyable` answers,
    /// a `!pop.array`, whose copy copies its elements' bits, or a
    /// struct whose `IsTriviallyCopyable` row holds at its arguments, which
    /// a struct declaring its own copy initializer never has. Upstream
    /// copies such a value bit for bit, so its lifetime check sees no copy
    /// initialization to turn into a move. Anything else, and a row the
    /// arguments leave open, answers no.
    pub fn copy_runs_no_code(&self, ty: &Ty) -> bool {
        if self.copy_is_identity(ty) || has_no_destructor(ty) {
            return true;
        }
        match ty.kind() {
            TyKind::KgenPointer { .. } | TyKind::Ref(_) | TyKind::LitRefPack { .. } => true,
            TyKind::Func(func) => func.environment.captures().is_none(),
            pointer if pointer.is_pointer() => true,
            TyKind::Tuple(items) | TyKind::RuntimePack(items) | TyKind::Variant(items) => {
                items.iter().all(|item| self.copy_runs_no_code(item))
            }
            TyKind::PopArray { .. } => true,
            struct_ty if let Some((name, arguments)) = struct_ty.as_non_simd_struct() => {
                self.structure(name).is_some_and(|declaration| {
                    declaration.conformances.iter().any(|row| {
                        row.trait_name == "IsTriviallyCopyable"
                            && row_holds_at(
                                &row.conditions,
                                &declaration.argument_view(),
                                &declaration.view_arguments(arguments),
                                &|_, _| None,
                            ) == Some(true)
                    })
                })
            }
            _ => false,
        }
    }

    /// [`Self::drop_runs_no_code`], `visiting` the structs under way: a
    /// recursive struct answers no.
    fn drop_runs_no_code_within(&self, ty: &Ty, visiting: &mut Vec<SymbolRef>) -> bool {
        if has_no_destructor(ty) {
            return true;
        }
        match ty.kind() {
            TyKind::KgenPointer { .. } | TyKind::Ref(_) | TyKind::LitRefPack { .. } => true,
            // A parametric function type no runtime value has, and a
            // function value that captures nothing.
            TyKind::GenericFunc(_) if !ty.is_runtime_function() => true,
            TyKind::Func(func) => func.environment.captures().is_none(),
            pointer if pointer.is_pointer() => true,
            TyKind::Tuple(_) => true,
            TyKind::RuntimePack(items) | TyKind::Variant(items) => items
                .iter()
                .all(|item| self.drop_runs_no_code_within(item, visiting)),
            TyKind::PopArray { .. } => true,
            TyKind::Param { bounds, .. } => bounds
                .iter()
                .any(|bound| self.is_or_refines(bound, LangItem::TrivialRegisterPassable)),
            struct_ty
                if let Some((name, arguments)) = struct_ty.as_non_simd_struct()
                    && !visiting.contains(name) =>
            {
                let Some(declaration) = self.structure(name) else {
                    return false;
                };
                let row = declaration
                    .conformances
                    .iter()
                    .find(|row| row.trait_name == "IsTriviallyDeinitable");
                if declaration.explicit_destroy.is_some() {
                    return false;
                }
                if let Some(holds) = row.and_then(|row| {
                    row_holds_at(
                        &row.conditions,
                        &declaration.argument_view(),
                        &declaration.view_arguments(arguments),
                        &|_, _| None,
                    )
                }) {
                    return holds;
                }
                let fieldwise = row.is_some_and(|row| {
                    !matches!(row.conditions.as_slice(), [] | [GenericConstraint::Bool(_)])
                });
                if declaration.member("__deinit__").is_some() && !fieldwise {
                    return false;
                }
                visiting.push(name.clone());
                let trivial = self
                    .field_types(ty)
                    .unwrap_or(Cow::Borrowed(&declaration.fields))
                    .iter()
                    .all(|(_, field)| self.drop_runs_no_code_within(field, visiting));
                visiting.pop();
                trivial
            }
            _ => false,
        }
    }

    /// The requirement a call through `bounds` selects by its `dispatch`
    /// symbol: one a bound trait declares, or a parent it refines, nearest
    /// first. A compiler-known lifecycle trait no declaration answers is
    /// read by its upstream declaration (`TraitDeclaration::lifecycle`), so
    /// `x.copy()` over `T: Copyable` binds `Copyable`'s `copy`.
    pub fn bound_requirement(
        &self,
        bounds: &[String],
        dispatch: &str,
    ) -> Option<&TraitRequirement> {
        self.declaring_trait(bounds, dispatch)
            .map(|(_, requirement)| requirement)
    }

    /// The requirement `witness` names: its dispatch symbol among the
    /// requirements of its trait, as upstream's `#kgen.get_witness` names
    /// an entry of the conformance's table.
    pub fn witness_requirement(&self, witness: &MirWitness) -> Option<&TraitRequirement> {
        self.bound_requirement(
            std::slice::from_ref(&witness.trait_name),
            &witness.requirement,
        )
    }

    /// [`Self::bound_requirement`], with the name of the trait declaring
    /// it: the trait a witness of the requirement is looked up in.
    pub fn declaring_trait(
        &self,
        bounds: &[String],
        dispatch: &str,
    ) -> Option<(String, &TraitRequirement)> {
        let mut visited = BTreeSet::new();
        let mut pending: VecDeque<&str> = bounds.iter().map(String::as_str).collect();
        while let Some(name) = pending.pop_front() {
            if !visited.insert(name) {
                continue;
            }
            let Some(declaration) = self
                .trait_declaration(name)
                .or_else(|| TraitDeclaration::lifecycle(name))
            else {
                continue;
            };
            if let Some(requirement) = declaration
                .requirements
                .iter()
                .find(|requirement| requirement.dispatch == dispatch)
            {
                return Some((name.to_string(), requirement));
            }
            pending.extend(declaration.refines.iter().map(String::as_str));
        }
        None
    }

    /// The requirement a method or subscript call of the trait-dispatch
    /// symbol `target` binds over a receiver of type `receiver`, as
    /// upstream's `lit.call` names `@Trait::method`: the one the bound it
    /// was selected through declares (`refined_bound`, upstream's downcast
    /// receiver, and the element bound of a pack element receiver), else
    /// the one the receiver type parameter's own bounds
    /// declare, through any reference to it.
    pub fn call_requirement(
        &self,
        target: &str,
        receiver: Option<&Ty>,
        refined_bound: Option<&[String]>,
    ) -> Option<&TraitRequirement> {
        if !mojito_symbol::symbol::is_trait_dispatch_symbol(target) {
            return None;
        }
        let bounds = refined_bound.or_else(|| {
            match receiver.map(|receiver| receiver_value_ty(receiver).kind()) {
                Some(TyKind::Param { bounds, .. }) => Some(bounds.as_slice()),
                _ => None,
            }
        })?;
        self.bound_requirement(bounds, target)
    }

    /// Whether the struct `owner`'s method `method` (its symbol's part after
    /// the receiver separator) is reached from `owner`'s type, so its
    /// member table names its instances: a special method (lifecycle,
    /// operator, or protocol), or a requirement of a trait `owner` declares,
    /// directly or through a parent, as upstream nests these members under
    /// the struct's symbol and its conformances' witness tables. A
    /// conformance to a trait no declaration answers for reaches every
    /// method. A method of no struct is reached from no type.
    pub fn reached_from_type(&self, owner: &str, method: &str) -> bool {
        let Some(declaration) = self.structure(owner) else {
            return false;
        };
        let source = method.split('$').next().unwrap_or(method);
        if source.len() > 4 && source.starts_with("__") && source.ends_with("__") {
            return true;
        }
        let mut visited = BTreeSet::new();
        let mut pending: VecDeque<&str> = declaration
            .declared
            .iter()
            .map(|row| row.trait_name.as_str())
            .collect();
        while let Some(name) = pending.pop_front() {
            if !visited.insert(name) {
                continue;
            }
            let Some(declaration) = self.trait_declaration(name) else {
                if mojito_types::conformance::LIFECYCLE_TRAITS.contains(&name) {
                    continue;
                }
                return true;
            };
            if declaration
                .requirements
                .iter()
                .any(|requirement| requirement.name == source)
            {
                return true;
            }
            pending.extend(declaration.refines.iter().map(String::as_str));
        }
        false
    }

    /// Every declaration, the imported package's decoded and joined to the
    /// program's own: own structs, then the package's in package order;
    /// own functions, then the package's the program does not lower. For a
    /// consumer of the whole program, such as its disassembly.
    #[must_use]
    pub fn materialized(&self) -> Self {
        let mut declarations = Self {
            structs: self.structs.clone(),
            functions: self.functions.clone(),
            traits: self.traits.clone(),
            imported: None,
            collectors: self.collectors.clone(),
        };
        if let Some(imported) = &self.imported {
            imported.materialize_into(&mut declarations);
        }
        declarations
    }

    fn own_trait(&self, name: &str) -> Option<&TraitDeclaration> {
        self.traits
            .binary_search_by(|declaration| declaration.name.as_str().cmp(name))
            .ok()
            .map(|position| &self.traits[position])
    }
}

/// The declaration `structure` finds for a value of the struct type
/// `ty`, beside the arguments it is read at.
///
/// It reads `ty` as [`MirDeclarations::struct_instance`] does: a closed
/// instance's own declaration
/// ([`mojito_symbol::symbol::member_table_name`]) at no arguments, or else
/// the template `ty` names at its own arguments.
pub fn struct_instance_in<'d, 't, D>(
    ty: &'t Ty,
    structure: impl Fn(&str) -> Option<&'d D>,
) -> Option<(&'d D, &'t [TyArg])> {
    let TyKind::Struct(name, arguments) = ty.kind() else {
        return None;
    };
    mojito_symbol::symbol::member_table_name(ty)
        .filter(|instance| **instance != **name)
        .and_then(|instance| structure(&instance))
        .map(|declaration| (declaration, &[][..]))
        .or_else(|| Some((structure(name)?, arguments.as_slice())))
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

/// [`struct_field_index`] over the structs `ty` reaches, each looked up in
/// `declarations`.
pub fn struct_field_index_reaching(
    declarations: &MirDeclarations,
    ty: &Ty,
) -> mojito_native_core::layout::StructFieldIndex {
    let mut index = mojito_native_core::layout::StructFieldIndex::default();
    for (name, fields) in reached_struct_fields(ty, |name| {
        declarations.structure(name).map(|declaration| {
            declaration
                .fields
                .iter()
                .map(|(_, ty)| ty.clone())
                .collect()
        })
    }) {
        index.insert(name, fields);
    }
    index
}

/// Each struct `ty` reaches through its own structure and its structs'
/// field types, beside those field types as `fields` gives them. A struct
/// `fields` does not know ends the walk there.
pub fn reached_struct_fields(
    ty: &Ty,
    mut fields: impl FnMut(&str) -> Option<Vec<Ty>>,
) -> Vec<(String, Vec<Ty>)> {
    let mut reached = Vec::new();
    let mut seen = HashSet::new();
    let mut pending = vec![ty.clone()];
    while let Some(ty) = pending.pop() {
        let named = std::cell::RefCell::new(Vec::new());
        mojito_types::types::mentions(&ty, &|nested| {
            if let Some((name, _)) = nested.kind().as_non_simd_struct() {
                named.borrow_mut().push(name.to_string());
            }
            false
        });
        for name in named.into_inner() {
            if seen.insert(name.clone())
                && let Some(types) = fields(&name)
            {
                pending.extend(types.iter().cloned());
                reached.push((name, types));
            }
        }
    }
    reached
}

/// The variable slot holding `declaration`'s owning (`var`) positional
/// collector. Its elements are destroyed last to first, unlike a `Tuple`'s
/// storage.
#[must_use]
pub fn owned_pack_slot(declaration: &MirFunctionDeclaration) -> Option<VarId> {
    if declaration.variadic.is_none() || declaration.variadic_convention != Some(ArgConvention::Var)
    {
        return None;
    }
    let index = declaration
        .variadic_index
        .unwrap_or(declaration.param_names.len());
    VarId::try_from(usize::from(declaration.has_receiver) + index).ok()
}

/// The compile-time parameters in scope of the body `name`: those of each
/// declaration enclosing it, outermost first, then its own.
///
/// A nested body is a generator over its enclosing declarations' binders
/// and over the binders of the regions it is declared in, which come
/// between them and its own. A closure's body is a method of its storage
/// struct, which `structs` declares, whose own parameters stand for the
/// enclosing binders the closure names: they lead the scope of the method and of
/// the bodies nested in it, which read them by name as a nested body
/// reads its enclosing declarations' (an ordinary method reads its
/// struct's through its receiver alone).
pub fn binder_scope<'a>(
    name: &str,
    lookup: impl Fn(&str) -> Option<&'a MirFunctionDeclaration>,
    structs: impl Fn(&str) -> Option<&'a MirStructDeclaration>,
) -> Vec<&'a ParamDecl> {
    scope_by(name, lookup, structs, |declaration| {
        declaration.argument_binders().collect()
    })
}

/// [`binder_scope`] as a compile-time application of the body `name`
/// binds it.
///
/// Each declaration contributes its [`application_binders`], as upstream
/// applies a nested generator to its enclosing declarations' whole lists,
/// origins erased.
pub fn application_scope<'a>(
    name: &str,
    lookup: impl Fn(&str) -> Option<&'a MirFunctionDeclaration>,
    structs: impl Fn(&str) -> Option<&'a MirStructDeclaration>,
) -> Vec<&'a ParamDecl> {
    scope_by(name, lookup, structs, application_binders)
}

/// The binders of `declaration` an application of a body nested in it
/// binds.
///
/// They are its argument binders and the origin `mut=` binders it owns
/// ([`mojito_symbol::symbol::owns_binder`]), in declared order. A restated
/// struct's `mut=` binder is its instance's, which the body reads through
/// `Self`.
pub fn application_binders(declaration: &MirFunctionDeclaration) -> Vec<&ParamDecl> {
    let decls = &declaration.param_decls;
    decls
        .iter()
        .filter(|decl| {
            decl.is_argument_binder(decls)
                || (decl.is_origin_mutability_binder(decls)
                    && mojito_symbol::symbol::owns_binder(
                        &declaration.lowered_name,
                        &decl.id().owner,
                    ))
        })
        .collect()
}

/// The compile-time parameters of the trait whose member `name` is, or is
/// nested in: upstream's `_Self`, which encloses the member as a struct's
/// binders enclose its methods. `None` for any other body.
pub fn trait_owner_binders<'a>(
    name: &str,
    lookup: impl Fn(&str) -> Option<&'a MirFunctionDeclaration>,
    structs: impl Fn(&str) -> Option<&'a MirStructDeclaration>,
    traits: impl Fn(&str) -> Option<&'a TraitDeclaration>,
) -> Option<&'a [ParamDecl]> {
    let root = enclosing_root(name, &lookup);
    let (owner, _) = mojito_symbol::symbol::split_method_symbol(root)?;
    if structs(owner).is_some() {
        return None;
    }
    traits(owner).map(|declaration| declaration.param_decls.as_slice())
}

/// The binders a compile-time application of the nested body `name` binds
/// before its own parameters, as upstream applies a nested generator to
/// the binders in scope where it is declared.
///
/// They are the struct parameters of the method it is nested in, then its
/// trait owner's ([`trait_owner_binders`]), then its enclosing scope's
/// ([`application_scope`]), each enclosing declaration's own origin `mut=`
/// binders among them, origins erased, each once. An inflated function
/// type's nested callee leads its arguments with these.
pub fn nested_application_scope<'a>(
    name: &str,
    lookup: impl Fn(&str) -> Option<&'a MirFunctionDeclaration> + Copy,
    structs: impl Fn(&str) -> Option<&'a MirStructDeclaration> + Copy,
    traits: impl Fn(&str) -> Option<&'a TraitDeclaration>,
) -> Vec<ParamDecl> {
    let root = enclosing_root(name, &lookup);
    let owner = mojito_symbol::symbol::split_method_symbol(root)
        .and_then(|(owner, _)| structs(owner))
        .map_or_default(|owner| owner.argument_view().into_owned());
    let mut scope: Vec<ParamDecl> = trait_owner_binders(name, lookup, structs, traits)
        .unwrap_or_default()
        .iter()
        .chain(application_scope(name, lookup, structs))
        .cloned()
        .collect();
    let own = lookup(name).map_or(0, |declaration| application_binders(declaration).len());
    scope.truncate(scope.len().saturating_sub(own));
    let mut seen = HashSet::new();
    owner
        .into_iter()
        .chain(scope)
        .filter(|decl| !matches!(decl, ParamDecl::Origin { .. }))
        .filter(|decl| seen.insert(decl.id().clone()))
        .collect()
}

/// Lower `checked` to typed, verified MIR in upstream's structured `hlcf`
/// form.
///
/// That is the form the ownership check (`analysis::check_ownership_program`)
/// and every later phase read.
///
/// # Panics
///
/// Panics if a checked declaration names a parameter absent from its own
/// signature, which `CheckedProgram` construction rules out.
pub fn lower_checked_program(checked: &CheckedProgram) -> MirProgram {
    lower_checked_program_importing(checked, None)
}

/// [`lower_checked_program`] for a program that imports a compiled package.
///
/// A declaration the package compiled is not lowered again, and the
/// package's MIR declarations are attached to the program's before its
/// calls are filled, closed, and verified. The package's functions stay out
/// of the result; a consumer reaches them through the package.
///
/// # Panics
///
/// As [`lower_checked_program`].
pub fn lower_checked_program_importing(
    checked: &CheckedProgram,
    package: Option<&std::sync::Arc<text::package::PackageDeclarations>>,
) -> MirProgram {
    lower_program(checked, package).0
}

/// [`lower_checked_program`], with the functions each lowering unit
/// ([`CheckedProgram::lowering_units`]) lowered to, as a range of the
/// result's functions, in unit order.
///
/// # Panics
///
/// As [`lower_checked_program`].
pub fn lower_checked_program_units(
    checked: &CheckedProgram,
) -> (MirProgram, Vec<std::ops::Range<usize>>) {
    lower_program(checked, None)
}

/// Lower one lowering `unit` of `checked`, pushing the functions it lowers
/// to, and the declarations of each, onto `functions` and `declarations`.
/// A function another unit lifts first is not lowered again.
pub fn lower_unit(
    unit: LoweringUnit<'_>,
    checked: &CheckedProgram,
    functions: &mut Vec<(String, MirFunction)>,
    declarations: &mut MirDeclarations,
    invariant_errors: &mut Vec<String>,
) {
    let overloads = checked.overloads();
    match unit {
        LoweringUnit::Function { root, .. } => {
            let _def = timing::span("def");
            lower_function(root, checked, functions, declarations, invariant_errors);
        }
        LoweringUnit::Method { root, member, .. } => {
            let _struct = timing::span("struct");
            let Some(node) = checked.tables().statement(root) else {
                return;
            };
            let CheckedStmtOp::Struct(declaration) = &node.op else {
                return;
            };
            let Some(m) = declaration.methods.get(member) else {
                return;
            };
            lower_struct_member(
                &StructLowering::new(checked, node.module.as_ref(), &declaration.name),
                StructMember {
                    name: &m.registered,
                    lowered: m.symbol.clone(),
                    signature: &m.signature,
                    params: &m.params,
                    has_self: m.has_self,
                    self_convention: m.self_convention,
                    positional_only: m.positional_only,
                    keyword_only: m.keyword_only,
                    statements: &m.body,
                    defaults: m.params.iter().map(|param| param.default).collect(),
                    inline: m.inline,
                },
                functions,
                declarations,
                invariant_errors,
            );
        }
        LoweringUnit::Wrapper { wrapper, index, .. } => {
            let _struct = timing::span("struct");
            lower_struct_member(
                &StructLowering::new(checked, wrapper.module.as_ref(), &wrapper.declaration),
                StructMember {
                    name: &wrapper.method,
                    lowered: wrapper.lowered_name.clone(),
                    signature: &wrapper.signature,
                    params: &wrapper.params,
                    has_self: true,
                    self_convention: wrapper.self_convention,
                    positional_only: wrapper.positional_only,
                    keyword_only: wrapper.keyword_only,
                    statements: checked.tables().wrapper_roots(index),
                    defaults: Vec::new(),
                    inline: mojito_checked::checked::CheckedDefaultWrapper::INLINE,
                },
                functions,
                declarations,
                invariant_errors,
            );
        }
        LoweringUnit::FieldwiseConstructor { root } => {
            let _struct = timing::span("struct");
            if let Some(node) = checked.tables().statement(root)
                && let CheckedStmtOp::Struct(declaration) = &node.op
            {
                let parameters = checked
                    .generic_parameters_at(&GenericSite::Struct {
                        module: node.module.clone(),
                        declaration: declaration.name.clone(),
                    })
                    .map_or_default(<[ParamDecl]>::to_vec);
                lower_fieldwise_constructor(
                    (declaration, &node.location().without_syntax()),
                    &parameters,
                    functions,
                    declarations,
                );
            }
        }
        // A trait's requirements have no body (`...`); each default is
        // the trait's member, its trait's method, whose receiver is its
        // `_Self` binder's. A requirement's parameter defaults are its
        // declaration's attributes.
        LoweringUnit::TraitMember {
            index,
            root,
            member,
        } => {
            let _other = timing::span("other");
            let Some(node) = checked.tables().statement(root) else {
                return;
            };
            let CheckedStmtOp::Trait(declaration) = &node.op else {
                return;
            };
            let Some(m) = declaration.methods.get(member) else {
                return;
            };
            let Some(default) = &m.default else {
                lower_requirement_defaults(
                    (checked, &declaration.name, index),
                    m,
                    functions,
                    declarations,
                    invariant_errors,
                );
                return;
            };
            lower_struct_member(
                &StructLowering::of_trait(checked, node.module.as_ref(), &declaration.name),
                StructMember {
                    name: &m.name,
                    lowered: m.symbol.clone(),
                    signature: &m.signature,
                    params: &m.params,
                    has_self: true,
                    self_convention: m.self_convention,
                    positional_only: m.positional_only,
                    keyword_only: m.keyword_only,
                    statements: &default.body,
                    defaults: m.params.iter().map(|param| param.default).collect(),
                    inline: default.inline,
                },
                functions,
                declarations,
                invariant_errors,
            );
        }
        LoweringUnit::Destructor { root }
        | LoweringUnit::CopyConstructor { root }
        | LoweringUnit::MoveConstructor { root } => {
            let _struct = timing::span("struct");
            if let Some(node) = checked.tables().statement(root)
                && let CheckedStmtOp::Struct(declaration) = &node.op
            {
                let fields: Vec<(String, Ty)> = declaration
                    .fields
                    .iter()
                    .filter_map(|field| Some((field.name.clone(), field.ty.clone()?)))
                    .collect();
                let member = match unit {
                    LoweringUnit::CopyConstructor { .. } => SynthesizedMember::Copy,
                    LoweringUnit::MoveConstructor { .. } => SynthesizedMember::Move,
                    _ => SynthesizedMember::Destroy,
                };
                let parameters = checked
                    .generic_parameters_at(&GenericSite::Struct {
                        module: node.module.clone(),
                        declaration: declaration.name.clone(),
                    })
                    .map_or_default(<[ParamDecl]>::to_vec);
                lower_synthesized_member(
                    (
                        &declaration.name,
                        &parameters,
                        Some(&node.location().without_syntax()),
                    ),
                    &fields,
                    member,
                    functions,
                    declarations,
                );
            }
        }
        // A module `comptime` declaration has no runtime form, as
        // upstream's `lit.alias.decl` has none: a body's read of it is the
        // parameter value the check recorded, and an application it makes
        // is lifted at module scope.
        LoweringUnit::Constant { root, .. } => {
            let _toplevel = timing::span("toplevel");
            let mut thunks = ComptimeThunks::for_owner("__toplevel__");
            thunks.enter_scope(&EnclosingBinders::default().with_loops(&[]));
            thunks.request_applications(checked, std::slice::from_ref(&root));
            thunks.lower(
                checked,
                overloads,
                functions,
                declarations,
                invariant_errors,
            );
        }
    }
}

/// Lower a package's checked `unit` alone, as its importer does when it
/// first reaches one of the unit's functions.
///
/// It gives each function the unit lowers to, its register types closed
/// against the package's own `declarations`, its control flow structured as
/// the library's ownership-checked MIR holds it, its locations naming
/// source provenance only.
///
/// # Errors
///
/// What the lowering found wrong with the unit.
pub fn lower_package_unit(
    unit: &mojito_checked::unit::UnitProgram,
    declarations: &MirDeclarations,
) -> Result<Vec<(String, MirFunction)>, String> {
    let lowering = unit
        .unit()
        .ok_or_else(|| "the unit's nodes are not of its kind".to_string())?;
    let mut functions = Vec::new();
    let mut invariant_errors = Vec::new();
    // A member's struct decides how its initializers pass their result
    // ([`initializer_byref_result`]), as the program's lowering does.
    let owner = unit_struct_name(&lowering, unit.program())
        .and_then(|name| declarations.structure(&name).cloned());
    lower_unit(
        lowering,
        unit.program(),
        &mut functions,
        &mut MirDeclarations {
            structs: owner.into_iter().collect(),
            collectors: variadics::CollectorParams::of(|name| {
                Some(declarations.struct_params(name)).filter(|params| !params.is_empty())
            }),
            ..MirDeclarations::default()
        },
        &mut invariant_errors,
    );
    fill_omitted_arguments(&mut functions, declarations, &mut invariant_errors);
    for (name, function) in &mut functions {
        close_register_types(name, function, declarations, &mut invariant_errors);
        name_constructors(function, declarations);
        name_teardown_destructors(function, declarations);
        call_subscript_accessors(name, function, declarations, &mut invariant_errors);
        call_resolved_methods(function, declarations);
        retire_unnamed_registers(function);
        let registers = function.n_regs;
        function.spans.0.retain(|reg, _| *reg < registers);
        for (span, _) in function.spans.0.values_mut() {
            span.syntax = None;
        }
    }
    if invariant_errors.is_empty() {
        Ok(functions)
    } else {
        Err(invariant_errors.join("; "))
    }
}

/// The name of the struct a member `unit` lowers belongs to; `None` for a
/// unit no struct holds.
fn unit_struct_name(unit: &LoweringUnit<'_>, checked: &CheckedProgram) -> Option<String> {
    let root = match unit {
        LoweringUnit::Method { root, .. }
        | LoweringUnit::Wrapper { root, .. }
        | LoweringUnit::Destructor { root }
        | LoweringUnit::FieldwiseConstructor { root }
        | LoweringUnit::CopyConstructor { root }
        | LoweringUnit::MoveConstructor { root } => *root,
        LoweringUnit::Function { .. }
        | LoweringUnit::TraitMember { .. }
        | LoweringUnit::Constant { .. } => return None,
    };
    match &checked.tables().statement(root)?.op {
        CheckedStmtOp::Struct(declaration) => Some(declaration.name.clone()),
        _ => None,
    }
}

/// The executable capability a `MakeRef` of the complete typed `place`
/// produces.
///
/// A projection through an existing capability preserves that
/// capability's permission; borrowing ordinary storage creates a new handle
/// with the requested permission (mutable for legacy unchecked HIR).
/// `binds_root` says whether the root slot is a `ref` binding
/// ([`MirFunction::binds_reference`]): only then is a reference-typed root
/// an existing capability, as upstream decides from the declaration; any
/// other root is ordinary storage, a reference value among them.
pub fn mir_place_handle_ty(
    place: &MirPlace,
    binds_root: bool,
    requested: Option<mojito_types::origin::Mutability>,
) -> Option<Ty> {
    let storage = place.ty.clone()?;
    let root = place.root_ty.as_ref()?;
    let source_mutability = match root.kind() {
        TyKind::Ref(reference) if binds_root => Some(reference.mutability.clone()),
        // The whole of a pointer slot is the pointer itself unless the place
        // is reached through it.
        pointer
            if (!place.is_whole_root() || place.through == Some(place.root))
                && let Some(reference) = pointer.pointer_lit_ref() =>
        {
            reference
                .origin
                .pointer_loan_origin()
                .map(|_| reference.mutability)
        }
        _ => None,
    };
    if source_mutability.is_some() && place.is_whole_root() {
        return Some(root.clone());
    }
    let mutability = source_mutability
        .or(requested)
        .unwrap_or(mojito_types::origin::Mutability::Mutable);
    Some(
        TyKind::Ref(mojito_types::origin::RefTy {
            referent: storage,
            origin: mojito_types::origin::Origin::Untracked {
                mutable: mutability != mojito_types::origin::Mutability::Immutable,
            },
            mutability,
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        })
        .into(),
    )
}

/// Whether the storage `place` designates holds a reference that a read
/// goes through and a borrow forwards.
///
/// It is MIR's form of the checker's `place_reference_storage`, decided
/// from the binding as upstream decides it: a whole root holds one when it
/// is a `ref` binding (`binds_root`, upstream's `!lit.ref` binding) and the
/// place designates its slot, of reference type, rather than the referent
/// read through it. No member or element holds one by declaration: a
/// `!lit.ref` field holds a reference value.
pub fn place_holds_reference(place: &MirPlace, binds_root: bool) -> bool {
    binds_root
        && place.proj.is_empty()
        && place
            .ty
            .as_ref()
            .is_some_and(|ty| matches!(ty.kind(), TyKind::Ref(_)))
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

/// The value an operand read or addressed at `place` passes.
///
/// It is the place's type, or the referent of the reference the place
/// holds as a `ref` binding ([`place_holds_reference`]), which a call
/// forwards rather than addresses again.
#[must_use]
pub fn place_value_ty(place: &MirPlace, binds_root: bool) -> Option<&Ty> {
    let ty = place.ty.as_ref()?;
    Some(match ty.kind() {
        TyKind::Ref(reference) if place_holds_reference(place, binds_root) => &reference.referent,
        _ => ty,
    })
}

/// The binders in scope of the body `name` ([`binder_scope`]), each
/// declaration contributing the binders `view` gives of it.
/// The outermost declaration `name` is nested in, or `name` itself.
fn enclosing_root<'n, 'a: 'n>(
    name: &'n str,
    lookup: &impl Fn(&str) -> Option<&'a MirFunctionDeclaration>,
) -> &'n str {
    let mut root = name;
    while let Some(enclosing) =
        lookup(root).and_then(|declaration| declaration.enclosing.as_deref())
    {
        root = enclosing;
    }
    root
}

fn scope_by<'a>(
    name: &str,
    lookup: impl Fn(&str) -> Option<&'a MirFunctionDeclaration>,
    structs: impl Fn(&str) -> Option<&'a MirStructDeclaration>,
    view: impl Fn(&'a MirFunctionDeclaration) -> Vec<&'a ParamDecl>,
) -> Vec<&'a ParamDecl> {
    let mut chain: Vec<Vec<&ParamDecl>> = Vec::new();
    let mut link = lookup(name);
    while let Some(declaration) = link {
        chain.push(view(declaration));
        chain.push(declaration.region_binders.iter().collect());
        link = declaration.enclosing.as_deref().and_then(&lookup);
        if link.is_none()
            && declaration.is_closure_method()
            && let Some((owner, _)) =
                mojito_symbol::symbol::split_method_symbol(&declaration.lowered_name)
            && let Some(storage) = structs(owner)
        {
            chain.push(storage.argument_binders().collect());
        }
    }
    chain.into_iter().rev().flatten().collect()
}

fn lower_program(
    checked: &CheckedProgram,
    package: Option<&std::sync::Arc<text::package::PackageDeclarations>>,
) -> (MirProgram, Vec<std::ops::Range<usize>>) {
    let mut functions = Vec::new();
    let mut declarations = MirDeclarations {
        traits: checked.conformances().traits.clone(),
        ..MirDeclarations::default()
    };
    let mut invariant_errors = Vec::new();
    let overloads = checked.overloads();
    for root in checked.tables().roots() {
        declarations
            .structs
            .extend(struct_declaration(checked, *root, &mut invariant_errors));
    }
    declarations
        .structs
        .extend(inflated_function_declarations(checked));
    declarations.decide_register_passability();
    declarations.collectors = variadics::CollectorParams::of(|name| {
        declarations
            .structure(name)
            .or_else(|| package?.structure(name))
            .map(|declaration| declaration.param_decls.as_slice())
    });
    let units = checked.lowering_units();
    let mut ranges = Vec::with_capacity(units.len());
    let mut lowered = |unit, functions: &mut Vec<_>, declarations: &mut _, errors: &mut _| {
        let start = functions.len();
        lower_unit(unit, checked, functions, declarations, errors);
        ranges.push(start..functions.len());
    };
    let constants = units
        .iter()
        .position(|unit| matches!(unit, LoweringUnit::Constant { .. }))
        .unwrap_or(units.len());
    for unit in &units[..constants] {
        lowered(
            *unit,
            &mut functions,
            &mut declarations,
            &mut invariant_errors,
        );
    }
    let toplevel: Vec<CheckedStmtId> = checked
        .tables()
        .roots()
        .iter()
        .copied()
        .filter(|root| {
            checked.tables().statement(*root).is_some_and(|statement| {
                !matches!(
                    statement.op,
                    CheckedStmtOp::Def(_)
                        | CheckedStmtOp::Struct(_)
                        | CheckedStmtOp::Trait(_)
                        | CheckedStmtOp::Comptime { .. }
                )
            })
        })
        .collect();
    let toplevel_fn = {
        let _toplevel = timing::span("toplevel");
        let mut thunks = ComptimeThunks::for_owner("__toplevel__");
        let cfg = Cfg::build_checked_fn(checked, &[], &toplevel);
        let function = lower_cfg_nested(
            &cfg,
            HashMap::new(),
            &HashMap::new(),
            overloads,
            false,
            &[],
            &[],
            &[],
            &CaptureSlots::default(),
            &EnclosingBinders::default(),
            &mut thunks,
            None,
            None,
        );
        thunks.request_applications(checked, &cfg.body);
        thunks.lower(
            checked,
            overloads,
            &mut functions,
            &mut declarations,
            &mut invariant_errors,
        );
        function
    };
    for unit in &units[constants..] {
        lowered(
            *unit,
            &mut functions,
            &mut declarations,
            &mut invariant_errors,
        );
    }
    functions.push(("__toplevel__".to_string(), toplevel_fn));
    if let Some(compiled) = package {
        link::link_declarations(&mut declarations, compiled);
    }
    adopt_member_defaults(checked, &mut declarations, &mut invariant_errors);
    record_lifecycle_members(&mut declarations);
    fill_omitted_arguments(&mut functions, &declarations, &mut invariant_errors);
    {
        let _close = timing::span("close_register_types");
        for (name, function) in &mut functions {
            close_register_types(name, function, &declarations, &mut invariant_errors);
            name_constructors(function, &declarations);
            name_teardown_destructors(function, &declarations);
            call_subscript_accessors(name, function, &declarations, &mut invariant_errors);
            call_resolved_methods(function, &declarations);
            retire_unnamed_registers(function);
        }
    }
    let mut result = MirProgram {
        functions,
        declarations,
        invariant_errors,
    };
    timing::count(
        "instructions",
        result
            .functions
            .iter()
            .map(|(_, function)| function.instruction_count() as u64)
            .sum(),
    );
    let _verify = timing::span("verify.pre_drop");
    result.invariant_errors.extend(verify::verify(&result));
    (result, ranges)
}

/// Record in each struct declaration's member table the lifecycle members
/// it declares: the functions lowering named `{struct}.{member}`.
fn record_lifecycle_members(declarations: &mut MirDeclarations) {
    let lowered: HashSet<&str> = declarations
        .functions
        .iter()
        .map(|declaration| declaration.lowered_name.as_str())
        .collect();
    let mut found = Vec::new();
    for (position, declaration) in declarations.structs.iter().enumerate() {
        for member in LIFECYCLE_MEMBERS {
            let symbol = format!("{}.{member}", declaration.name);
            if lowered.contains(symbol.as_str()) {
                found.push((position, member, symbol));
            }
        }
    }
    for (position, member, symbol) in found {
        declarations.structs[position].record_member(member, &symbol);
    }
}

/// A lifecycle member the compiler synthesizes for a struct that declares
/// none, as upstream synthesizes a fieldwise `__copyinit__`, `__moveinit__`,
/// and `__del__`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SynthesizedMember {
    /// `{name}.__copyinit__(out self, *, copy: Self)`, copying each field of
    /// `copy` into `self`'s.
    Copy,
    /// `{name}.__moveinit__(out self, deinit existing: Self)`, moving each
    /// field of `existing` into `self`'s.
    Move,
    /// `{name}.__deinit__(deinit self)` with an empty body, which drop
    /// elaboration refines into one named drop per field at entry.
    Destroy,
}

/// Lower the lifecycle `member` the compiler synthesizes for the struct
/// `name` over its `fields` ([`CheckedProgram::synthesizes_destructor`],
/// [`CheckedProgram::synthesizes_copy_constructor`],
/// [`CheckedProgram::synthesizes_move_constructor`]), marked `nodebug` and
/// synthesized. Each field copies or moves by its own constructor, which
/// [`name_constructors`] names on the field's `value.copy`, so a copy, move,
/// or drop of the struct names the synthesized member and reaches its
/// fields' through its body. A field whose copy is the value itself
/// (`types::trivially_register_passable_leaf`) is stored as read. The copy
/// and move constructors restate the struct's `parameters` as a written
/// one does, each an `__init__` overload upstream.
fn lower_synthesized_member(
    (name, parameters, loc): (&str, &[ParamDecl], Option<&SourceSpan>),
    fields: &[(String, Ty)],
    member: SynthesizedMember,
    functions: &mut Vec<(String, MirFunction)>,
    declarations: &mut MirDeclarations,
) {
    let receiver = self_receiver_ty(name, parameters);
    let (symbol, parameter, receiver_convention, keyword_only) = match member {
        SynthesizedMember::Copy => (
            format!("{name}.__copyinit__"),
            Some(("copy", None)),
            ArgConvention::Out,
            Some(0),
        ),
        SynthesizedMember::Move => (
            format!("{name}.__moveinit__"),
            Some(("existing", Some(ArgConvention::Deinit))),
            ArgConvention::Out,
            None,
        ),
        SynthesizedMember::Destroy => (
            format!("{name}.__deinit__"),
            None,
            ArgConvention::Deinit,
            None,
        ),
    };
    let source_param = parameter.is_some();
    // An initializer's `out self` follows its source parameter, as its
    // result ([`lower_struct_member`]); a destructor's `deinit self` is its
    // receiver.
    let initializer = member != SynthesizedMember::Destroy;
    let (self_slot, source_slot): (VarId, VarId) = if initializer { (1, 0) } else { (0, 1) };
    let field_place = |root: VarId, field: &str, ty: &Ty| MirPlace {
        root,
        root_ty: Some(receiver.clone()),
        proj: vec![Proj::Field(field.to_string())],
        projection_tys: vec![ty.clone()],
        ty: Some(ty.clone()),
        through: None,
    };
    let mut instrs = Vec::new();
    let mut reg_types = HashMap::new();
    let register = |ty: &Ty, reg_types: &mut HashMap<u32, Ty>| {
        let reg = Reg(reg_types.len() as u32);
        reg_types.insert(reg.0, ty.clone());
        reg
    };
    for (field, ty) in fields {
        match member {
            SynthesizedMember::Copy => {
                let read = register(ty, &mut reg_types);
                instrs.push(MirInstr::LoadPlace {
                    dest: read,
                    place: field_place(source_slot, field, ty),
                });
                let src = if mojito_types::types::trivially_register_passable_leaf(ty.kind()) {
                    read
                } else {
                    let copy = register(ty, &mut reg_types);
                    instrs.push(MirInstr::CopyValue {
                        dest: copy,
                        value: read,
                        constructor: None,
                    });
                    copy
                };
                instrs.push(MirInstr::Store {
                    place: field_place(self_slot, field, ty),
                    src,
                });
            }
            SynthesizedMember::Move => {
                let moved = register(ty, &mut reg_types);
                instrs.push(MirInstr::MovePlace {
                    dest: moved,
                    place: field_place(source_slot, field, ty),
                });
                instrs.push(MirInstr::Store {
                    place: field_place(self_slot, field, ty),
                    src: moved,
                });
            }
            SynthesizedMember::Destroy => {}
        }
    }
    let (param_name, param_convention) = parameter.unzip();
    let byref_result = initializer && initializer_byref_result(name, false, declarations);
    declarations.functions.push(MirFunctionDeclaration {
        lowered_name: symbol.clone(),
        param_names: param_name.map(str::to_string).into_iter().collect(),
        param_types: vec![receiver.clone(); usize::from(source_param)],
        defaults: vec![None; usize::from(source_param)],
        required: vec![true; usize::from(source_param)],
        variadic: None,
        variadic_convention: None,
        variadic_index: None,
        kw_variadic: None,
        kw_variadic_convention: None,
        positional_only: None,
        keyword_only,
        param_decls: if member == SynthesizedMember::Destroy {
            Vec::new()
        } else {
            parameters.to_vec()
        },
        has_receiver: !initializer,
        receiver_convention: (!initializer).then_some(receiver_convention),
        param_conventions: param_convention.into_iter().collect(),
        ret_ty: if initializer {
            receiver.clone()
        } else {
            Ty::none()
        },
        returns_reference: false,
        result_convention: ResultConvention::slot_if(byref_result),
        raises: false,
        error_ty: None,
        ref_params: vec![false; usize::from(source_param)],
        receiver_ref: None,
        availability: Vec::new(),
        enclosing: None,
        region_binders: Vec::new(),
        inline: mojito_checked::declaration::InlineLevel::NoDebug,
        provenance: mojito_checked::declaration::FunctionProvenance::Synthesized,
    });
    let n_vars = 1 + usize::from(source_param);
    let mut var_names: Vec<String> = param_name.map(str::to_string).into_iter().collect();
    var_names.insert(self_slot as usize, "self".to_string());
    let (body, n_regs) = initializer_body(
        instrs,
        &mut reg_types,
        initializer.then_some((self_slot, &receiver, byref_result)),
        loc,
    );
    functions.push((
        symbol,
        MirFunction {
            body,
            n_regs,
            n_vars,
            var_names,
            n_params: n_vars - usize::from(initializer && !byref_result),
            var_tys: (0..n_vars)
                .map(|index| (index as VarId, receiver.clone()))
                .collect(),
            reg_types,
            ..MirFunction::default()
        },
    ));
}

/// Whether an initializer of the struct `owner`, raising or not, passes
/// its `out self` result in memory, as upstream's signature makes an `out`
/// result a `byref_result` input
/// ([`MirFunctionDeclaration::byref_result`]): when the struct does not
/// declare itself register-passable for every instance
/// ([`MirDeclarations::declares_register_passable`]), or when it raises.
fn initializer_byref_result(owner: &str, raises: bool, declarations: &MirDeclarations) -> bool {
    raises || !declarations.declares_register_passable(owner)
}

/// A synthesized body of `instrs` over `reg_types`, each op at `loc`, and
/// its register count. An initializer's `(self_slot, self_ty,
/// byref_result)` returns its `out self` slot's value at the exit unless
/// the result is passed in memory, handing the slot over with no move
/// initializer, as upstream's result slot is the result; every other body
/// returns nothing.
fn initializer_body(
    instrs: Vec<MirInstr>,
    reg_types: &mut HashMap<u32, Ty>,
    initializer: Option<(VarId, &Ty, bool)>,
    loc: Option<&SourceSpan>,
) -> (MirBlock, u32) {
    let mut instrs = instrs;
    let term = if let Some((self_slot, self_ty, false)) = initializer {
        let result = Reg(reg_types.len() as u32);
        reg_types.insert(result.0, self_ty.clone());
        instrs.push(MirInstr::UseVar {
            dest: result,
            var: self_slot,
            mode: UseMode::Forward,
            constructor: None,
        });
        MirTerm::Return(Some(result))
    } else {
        MirTerm::Return(None)
    };
    let body = MirBlock {
        instrs: instrs
            .into_iter()
            .map(|instr| MirOp::located(instr, loc.cloned().map(MirLoc::from).as_ref()))
            .collect(),
        term,
    };
    (body, reg_types.len() as u32)
}

/// Lower the fieldwise `__init__` the compiler synthesizes for the
/// `@fieldwise_init` struct `declaration`
/// ([`CheckedProgram::synthesizes_fieldwise_constructor`]), as upstream's
/// `StructEmitter::synthesizeFieldwiseInit` does: marked `nodebug` and
/// synthesized, its compile-time interface the struct's `parameters` as a
/// written constructor's is, one positional-or-keyword parameter per field
/// named after it, with the convention the check recorded, and an
/// `out self` it stores each argument into. An owned (`var`) argument
/// moves in by its type's move constructor, which [`name_constructors`]
/// names, and a read one is copied as the value itself.
fn lower_fieldwise_constructor(
    (declaration, loc): (&mojito_checked::checked::CheckedStruct, &SourceSpan),
    parameters: &[ParamDecl],
    functions: &mut Vec<(String, MirFunction)>,
    declarations: &mut MirDeclarations,
) {
    let fields: Vec<FieldwiseParameter<'_>> = declaration
        .fields
        .iter()
        .filter_map(|field| {
            Some(FieldwiseParameter {
                field: field.name.as_str(),
                parameter: field.name.as_str(),
                ty: field.ty.clone()?,
                convention: field.fieldwise_convention,
            })
        })
        .collect();
    lower_fieldwise_members(
        (&declaration.name, parameters, Some(loc)),
        &fields,
        functions,
        declarations,
    );
}

/// One parameter of a synthesized fieldwise `__init__`: the field it
/// initializes, its own name, the field's type, and its convention.
struct FieldwiseParameter<'a> {
    field: &'a str,
    parameter: &'a str,
    ty: Ty,
    convention: Option<ArgConvention>,
}

/// Lower the fieldwise `__init__` of the struct `name` over its `fields`,
/// [`lower_fieldwise_constructor`]'s body. A `ref` parameter, as a
/// closure storage's by-reference capture takes its `!lit.ref` field, is
/// declared at the field's type.
fn lower_fieldwise_members(
    (name, parameters, loc): (&str, &[ParamDecl], Option<&SourceSpan>),
    parameter_fields: &[FieldwiseParameter<'_>],
    functions: &mut Vec<(String, MirFunction)>,
    declarations: &mut MirDeclarations,
) {
    let receiver = self_receiver_ty(name, parameters);
    let fields: Vec<(&str, Ty, Option<ArgConvention>)> = parameter_fields
        .iter()
        .map(|field| (field.field, field.ty.clone(), field.convention))
        .collect();
    // A `ref` parameter, as a closure storage's by-reference capture takes
    // its `!lit.ref` field, binds the field's referent.
    let referent = |ty: &Ty, convention: Option<ArgConvention>| match ty.kind() {
        TyKind::Ref(reference) if convention == Some(ArgConvention::Ref) => {
            Some(reference.referent.clone())
        }
        _ => None,
    };
    let param_types: Vec<Ty> = fields
        .iter()
        .map(|(_, ty, convention)| referent(ty, *convention).unwrap_or_else(|| ty.clone()))
        .collect();
    // An immutable reference field stores an immutable handle, which an
    // immutable argument can lend.
    let mutable = |ty: &Ty| {
        !matches!(ty.kind(), TyKind::Ref(reference)
            if reference.mutability == mojito_types::origin::Mutability::Immutable)
    };
    let mut instrs = Vec::new();
    let mut reg_types = HashMap::new();
    // The `out self` result follows the parameters ([`lower_struct_member`]).
    let self_slot = fields.len() as VarId;
    for (position, (field, ty, convention)) in fields.iter().enumerate() {
        let reg = Reg(reg_types.len() as u32);
        let var = position as VarId;
        let place = MirPlace {
            root: self_slot,
            root_ty: Some(receiver.clone()),
            proj: vec![Proj::Field((*field).to_string())],
            projection_tys: vec![ty.clone()],
            ty: Some(ty.clone()),
            through: None,
        };
        if let Some(referent) = referent(ty, *convention) {
            let mutable = mutable(ty);
            let reference: Ty = TyKind::Ref(mojito_types::origin::RefTy {
                referent: referent.clone(),
                origin: mojito_types::origin::Origin::Untracked { mutable },
                mutability: if mutable {
                    mojito_types::origin::Mutability::Mutable
                } else {
                    mojito_types::origin::Mutability::Immutable
                },
                address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
            })
            .into();
            reg_types.insert(reg.0, reference);
            instrs.push(MirInstr::MakeRef {
                dest: reg,
                place: MirPlace {
                    root: var,
                    root_ty: Some(referent.clone()),
                    proj: Vec::new(),
                    projection_tys: Vec::new(),
                    ty: Some(referent),
                    through: Some(var),
                },
            });
            // The reference value is the field's value, stored as upstream's
            // `lit.ref.store` of the argument into the field's GER.
            instrs.push(MirInstr::Store { place, src: reg });
            continue;
        }
        reg_types.insert(reg.0, ty.clone());
        instrs.push(MirInstr::UseVar {
            dest: reg,
            var,
            mode: if is_owned(convention) {
                UseMode::Move
            } else {
                UseMode::Copy
            },
            constructor: None,
        });
        instrs.push(MirInstr::Store { place, src: reg });
    }
    let symbol = format!("{name}.__init__");
    let conventions: Vec<Option<ArgConvention>> = fields.iter().map(|field| field.2).collect();
    let ref_params: Vec<bool> = fields
        .iter()
        .map(|(_, ty, convention)| referent(ty, *convention).is_some())
        .collect();
    let arity = fields.len();
    let byref_result = initializer_byref_result(name, false, declarations);
    declarations.functions.push(MirFunctionDeclaration {
        lowered_name: symbol.clone(),
        param_names: parameter_fields
            .iter()
            .map(|field| field.parameter.to_string())
            .collect(),
        param_types: fields
            .iter()
            .zip(&param_types)
            .map(|((_, ty, convention), referent_ty)| {
                if referent(ty, *convention).is_some() {
                    ty.clone()
                } else {
                    referent_ty.clone()
                }
            })
            .collect(),
        defaults: vec![None; arity],
        required: vec![true; arity],
        variadic: None,
        variadic_convention: None,
        variadic_index: None,
        kw_variadic: None,
        kw_variadic_convention: None,
        positional_only: None,
        keyword_only: None,
        param_decls: parameters.to_vec(),
        has_receiver: false,
        receiver_convention: None,
        param_conventions: conventions,
        ret_ty: receiver.clone(),
        returns_reference: false,
        result_convention: ResultConvention::slot_if(byref_result),
        raises: false,
        error_ty: None,
        ref_params,
        receiver_ref: None,
        availability: Vec::new(),
        enclosing: None,
        region_binders: Vec::new(),
        inline: mojito_checked::declaration::InlineLevel::NoDebug,
        provenance: mojito_checked::declaration::FunctionProvenance::Synthesized,
    });
    let n_vars = 1 + arity;
    let var_names: Vec<String> = parameter_fields
        .iter()
        .map(|field| field.parameter)
        .chain(std::iter::once("self"))
        .map(str::to_string)
        .collect();
    let (body, n_regs) = initializer_body(
        instrs,
        &mut reg_types,
        Some((self_slot, &receiver, byref_result)),
        loc,
    );
    let var_types = param_types.into_iter().chain(std::iter::once(receiver));
    functions.push((
        symbol,
        MirFunction {
            body,
            n_regs,
            n_vars,
            var_names,
            n_params: arity + usize::from(byref_result),
            var_tys: (0..).zip(var_types).collect(),
            reg_types,
            ..MirFunction::default()
        },
    ));
}

/// The MIR declaration of the struct the statement node `root` declares, if
/// it declares one.
fn struct_declaration(
    checked: &CheckedProgram,
    root: CheckedStmtId,
    invariant_errors: &mut Vec<String>,
) -> Option<MirStructDeclaration> {
    let s = checked.tables().statement(root)?;
    let CheckedStmtOp::Struct(declaration) = &s.op else {
        return None;
    };
    let mojito_checked::checked::CheckedStruct {
        name,
        fields,
        transparent_wrapper,
        ..
    } = &**declaration;
    Some(MirStructDeclaration {
        name: name.clone(),
        module: checked
            .struct_modules()
            .get(name)
            .cloned()
            .unwrap_or_default(),
        fields: fields
            .iter()
            .map(|field| {
                (
                    field.name.clone(),
                    checked_or_record(
                        field.ty.as_ref(),
                        &format!("field '{}' of struct '{name}'", field.name),
                        invariant_errors,
                    ),
                )
            })
            .collect(),
        param_decls: checked
            .generic_parameters_at(&GenericSite::Struct {
                module: s.module.clone(),
                declaration: name.clone(),
            })
            .map_or_default(<[ParamDecl]>::to_vec),
        explicit_destructors: checked
            .struct_destructors()
            .get(name)
            .cloned()
            .unwrap_or_default(),
        provided_defaults: checked
            .provided_defaults()
            .get(name)
            .cloned()
            .unwrap_or_default(),
        explicit_destroy: checked
            .explicit_destroy_types()
            .get(name)
            .map(mojito_checked::declaration::ExplicitDestroyObligation::of),
        conformances: checked
            .conformances()
            .structs
            .get(name)
            .cloned()
            .unwrap_or_default(),
        declared: checked
            .conformances()
            .declared
            .get(name)
            .cloned()
            .unwrap_or_default(),
        register_passable: false,
        transparent_wrapper: *transparent_wrapper,
        associated_types: checked
            .conformances()
            .associated
            .get(name)
            .cloned()
            .unwrap_or_default(),
        parameterized_associated_types: checked
            .conformances()
            .parameterized_associated
            .get(name)
            .cloned()
            .unwrap_or_default(),
        associated_values: checked
            .conformances()
            .associated_values
            .get(name)
            .cloned()
            .unwrap_or_default(),
        parameterized_associated_values: checked
            .conformances()
            .parameterized_values
            .get(name)
            .cloned()
            .unwrap_or_default(),
        members: Vec::new(),
        witness_tables: checked
            .conformances()
            .witness_tables
            .get(name)
            .cloned()
            .unwrap_or_default(),
    })
}

/// The MIR declaration of each type a function inflated to where the
/// program binds a `def(...)` bound with it
/// ([`mojito_checked::checked::ImplicitOp::Inflate`]), as
/// upstream declares `inflated$<signature>`: one value parameter naming
/// the callee, which is its `__call__` witness, no field, no member, and
/// trivial lifecycles. Every signature recorded under one name is equal up
/// to its own binders (`mojito_symbol::symbol::inflated_function_name`), so
/// any one of them declares it.
fn inflated_function_declarations(checked: &CheckedProgram) -> Vec<MirStructDeclaration> {
    let signatures: std::collections::BTreeMap<String, Ty> = checked
        .expressions()
        .iter()
        .filter_map(|expression| match &expression.op {
            CheckedOp::Implicit {
                op: mojito_checked::checked::ImplicitOp::Inflate { ty, signature },
                ..
            } => {
                let (name, _) = ty.kind().as_non_simd_struct()?;
                Some((name.to_string(), signature.clone()))
            }
            _ => None,
        })
        .collect();
    let holds = |trait_name: &str| mojito_checked::checked::StructConformance {
        trait_name: trait_name.to_string(),
        conditions: vec![GenericConstraint::Bool(true)],
    };
    signatures
        .into_iter()
        .map(|(name, signature)| MirStructDeclaration {
            param_decls: vec![ParamDecl::Value {
                id: mojito_types::param_expr::ParamId::new(&name, 0),
                name: mojito_symbol::symbol::INFLATED_CALLEE.to_string(),
                ty: signature,
                default: None,
                callable_default: None,
                infer_only: false,
                keyword_only: false,
                variadic: false,
                constraints: Vec::new(),
            }],
            name,
            module: String::new(),
            fields: Vec::new(),
            explicit_destructors: HashMap::new(),
            provided_defaults: Vec::new(),
            explicit_destroy: None,
            conformances: [
                "Copyable",
                "ImplicitlyCopyable",
                "Movable",
                "Deinitable",
                "IsTriviallyCopyable",
                "IsTriviallyMovable",
                "IsTriviallyDeinitable",
            ]
            .into_iter()
            .map(holds)
            .collect(),
            declared: mojito_symbol::symbol::INFLATED_FUNCTION_CONFORMANCES
                .into_iter()
                .chain(["Deinitable"])
                .map(holds)
                .collect(),
            register_passable: true,
            transparent_wrapper: false,
            associated_types: Vec::new(),
            parameterized_associated_types: Vec::new(),
            associated_values: Vec::new(),
            parameterized_associated_values: Vec::new(),
            members: Vec::new(),
            witness_tables: Vec::new(),
        })
        .collect()
}

/// A parameter's default metadata: a folded literal, or a `Construct` when the
/// checker recorded an `@implicit` conversion at the default's node (so the
/// omitted-arg slot materializes by running the converting constructor, e.g.
/// a `None` default for `Optional[T]`). Any other default is `None` here;
/// [`lower_default`] lowers it as code.
fn mir_default(checked: &CheckedProgram, default: CheckedNodeId) -> Option<CheckedConst> {
    // An index normalization of the default is a construction through its
    // `__mlir_index__`, as a converting constructor's is.
    match &checked.expression(default)?.op {
        CheckedOp::Implicit {
            op: mojito_checked::checked::ImplicitOp::IndexOf { method },
            operand,
        } => Some(CheckedConst::Construct {
            target: SymbolRef::new(method.as_str()),
            arg: Box::new(CheckedConst::from_node(checked.tables(), *operand)?),
            parameter: None,
            instantiated_args: Vec::new(),
        }),
        CheckedOp::Implicit {
            op: mojito_checked::checked::ImplicitOp::Construct(conversion),
            operand,
        } => Some(CheckedConst::Construct {
            target: conversion.constructor.clone(),
            arg: Box::new(CheckedConst::from_node(checked.tables(), *operand)?),
            parameter: conversion.source_literal.clone(),
            instantiated_args: conversion.instantiated_args.clone(),
        }),
        _ => CheckedConst::from_node(checked.tables(), default),
    }
}

/// Lower the `def` whose statement node is `root`: its declaration, its
/// parameter defaults, and its body.
fn lower_function(
    root: CheckedStmtId,
    checked: &CheckedProgram,
    functions: &mut Vec<(String, MirFunction)>,
    declarations: &mut MirDeclarations,
    invariant_errors: &mut Vec<String>,
) {
    let Some(s) = checked.tables().statement(root) else {
        return;
    };
    let CheckedStmtOp::Def(def) = &s.op else {
        return;
    };
    let mojito_checked::checked::CheckedDef {
        name,
        symbol: lowered_name,
        signature,
        params,
        positional_only,
        keyword_only,
        body: statements,
        inline,
        ..
    } = &**def;
    let overloads = checked.overloads();
    let named_result = params
        .iter()
        .find(|p| matches!(p.convention, Some(ArgConvention::Out)));
    // ABI parameters lead the variable table; the named result is a
    // callee-local uninitialized slot and is never passed by callers.
    let caller_params: Vec<_> = params
        .iter()
        .filter(|p| !matches!(p.convention, Some(ArgConvention::Out)))
        .collect();
    let mut names: Vec<String> = caller_params.iter().map(|p| p.name.clone()).collect();
    if let Some(result) = named_result {
        names.push(result.name.clone());
    }
    let param_decls = signature.parameters.clone();
    // Every binder but an origin, each origin's `mut=` binder among them,
    // which the body's types and lifted expressions read.
    let enclosing_binders = EnclosingBinders::of(value_and_type_binders(&signature.parameters));
    let ptys = caller_params
        .iter()
        .map(|p| {
            let param = params
                .iter()
                .position(|candidate| std::ptr::eq(candidate, *p))
                .expect("caller parameter belongs to declaration");
            body_parameter_ty(
                p,
                checked_or_record(
                    signature.param(param),
                    &format!("parameter '{}' of function '{name}'", p.name),
                    invariant_errors,
                ),
                declarations.collectors.decls(),
            )
        })
        .collect();
    let owned = caller_params
        .iter()
        .map(|p| is_owned(&p.convention))
        .collect();
    let refp = caller_params
        .iter()
        .map(|p| is_ref(&p.convention))
        .collect();
    let variadic_idx = params.iter().position(|p| p.kind == ParamKind::Variadic);
    let kw_variadic_idx = params.iter().position(|p| p.kind == ParamKind::KwVariadic);
    let regular: Vec<_> = params
        .iter()
        .filter(|p| {
            p.kind == ParamKind::Regular && !matches!(p.convention, Some(ArgConvention::Out))
        })
        .collect();
    let ret_ty = checked_or_record(
        signature.result.as_ref(),
        &format!("return type of function '{name}'"),
        invariant_errors,
    );
    let effect = effect_or_record(signature, &format!("function '{name}'"), invariant_errors);
    let ref_argument = |index: usize| effect.ref_arguments.get(index).cloned().flatten();
    let inferred: Vec<_> = caller_params
        .iter()
        .map(|p| {
            regular
                .iter()
                .position(|candidate| std::ptr::eq(*candidate, *p))
                .and_then(ref_argument)
                .map(|reference| reference.mutability)
        })
        .collect();
    let defaults = regular
        .iter()
        .map(|p| {
            let param = params
                .iter()
                .position(|candidate| std::ptr::eq(candidate, *p))
                .unwrap_or(params.len());
            lower_default(
                DefaultLowering {
                    checked,
                    overloads,
                    owner: lowered_name,
                    parameter: p,
                    default: p.default,
                    binders: &enclosing_binders,
                    ty: signature.default_param(param),
                },
                functions,
                declarations,
                invariant_errors,
            )
        })
        .collect();
    declarations.functions.push(MirFunctionDeclaration {
        lowered_name: lowered_name.clone(),
        param_names: regular.iter().map(|p| p.name.clone()).collect(),
        param_types: regular
            .iter()
            .enumerate()
            .map(|(index, p)| {
                declared_argument_ty(
                    checked_or_record(
                        signature.param(
                            params
                                .iter()
                                .position(|candidate| std::ptr::eq(candidate, *p))
                                .unwrap_or(params.len()),
                        ),
                        &format!("parameter '{}' of function '{name}'", p.name),
                        invariant_errors,
                    ),
                    ref_argument(index),
                )
            })
            .collect(),
        defaults,
        required: regular.iter().map(|p| p.default.is_none()).collect(),
        variadic: variadic_idx.map(|i| {
            checked_or_record(
                signature.param(i),
                &format!("variadic parameter of function '{name}'"),
                invariant_errors,
            )
        }),
        variadic_convention: variadic_idx.and_then(|i| params[i].convention),
        variadic_index: runtime_variadic_index(params, variadic_idx),
        kw_variadic: kw_variadic_idx.map(|i| {
            checked_or_record(
                signature.param(i),
                &format!("keyword variadic parameter of function '{name}'"),
                invariant_errors,
            )
        }),
        kw_variadic_convention: kw_variadic_idx.and_then(|i| params[i].convention),
        positional_only: regular_marker_index(params, *positional_only),
        keyword_only: effective_keyword_only_index(params, *keyword_only, variadic_idx),
        param_decls,
        has_receiver: false,
        receiver_convention: None,
        param_conventions: regular.iter().map(|p| p.convention).collect(),
        ret_ty: ret_ty.clone(),
        returns_reference: effect.returns_reference,
        result_convention: ResultConvention::Direct,
        raises: effect.raises,
        error_ty: effect.error.clone(),
        ref_params: regular.iter().map(|p| is_ref(&p.convention)).collect(),
        receiver_ref: None,
        availability: Vec::new(),
        enclosing: None,
        region_binders: Vec::new(),
        inline: *inline,
        provenance: mojito_checked::declaration::FunctionProvenance::Source,
    });
    lower_fn_nested(
        FunctionLowering {
            checked,
            name: lowered_name,
            parameter_names: &names,
            parameter_types: ptys,
            enclosing_binders,
            owned_parameters: owned,
            reference_parameters: refp,
            handle_binders: inferred,
            returns_reference: effect.returns_reference,
            ret_ty,
            raises: effect.raises,
            error_ty: effect.error,
            named_result: named_result.map(|p| p.name.as_str()),
            receiver_result: false,
            result_convention: ResultConvention::Direct,
            statements,
            returned: None,
            overloads,
            callables: &HashMap::new(),
        },
        functions,
        declarations,
        invariant_errors,
    );
}

/// The type of `self` in a member of struct `name` declaring `parameters`,
/// upstream's `Self`: the struct applied to every declared parameter
/// ([`ParamDecl::self_arguments`]), which each instance substitutes as any
/// other type.
fn self_receiver_ty(name: &str, parameters: &[ParamDecl]) -> Ty {
    TyKind::Struct(SymbolRef::new(name), ParamDecl::self_arguments(parameters)).into()
}

/// Lower struct `structure`'s member `m`: its declaration, its parameter
/// defaults, and its body.
fn lower_struct_member<P: DeclaredParam>(
    structure: &StructLowering<'_>,
    m: StructMember<'_, P>,
    functions: &mut Vec<(String, MirFunction)>,
    declarations: &mut MirDeclarations,
    invariant_errors: &mut Vec<String>,
) {
    let StructLowering {
        checked,
        overloads,
        module,
        name,
        ..
    } = *structure;
    let module = module.cloned();
    let method_name = m.name;
    let source_mangled = format!("{name}.{method_name}");
    let mangled = m.lowered;
    let variadic_idx = m
        .params
        .iter()
        .position(|param| param.kind() == ParamKind::Variadic);
    let kw_variadic_idx = m
        .params
        .iter()
        .position(|param| param.kind() == ParamKind::KwVariadic);
    let regular: Vec<_> = m
        .params
        .iter()
        .filter(|param| {
            param.kind() == ParamKind::Regular
                && !matches!(param.convention(), Some(ArgConvention::Out))
        })
        .collect();
    let signature = m.signature;
    let ret_ty = checked_or_record(
        signature.result.as_ref(),
        &format!("return type of method '{source_mangled}'"),
        invariant_errors,
    );
    let effect = effect_or_record(
        signature,
        &format!("method '{source_mangled}'"),
        invariant_errors,
    );
    let ref_argument = |index: usize| effect.ref_arguments.get(index).cloned().flatten();
    let mut param_decls = signature.parameters.clone();
    if mojito_symbol::symbol::is_initializer_member(method_name) {
        // A constructor's compile-time interface is the struct's
        // parameter list, a copy or move constructor's too, as each is
        // an `__init__` overload upstream: an explicit
        // `Array[Int, 3](fill=7)` call supplies the struct arguments,
        // and the VM reifies the constructed value's `value_params` in
        // this declaration order.
        let struct_decls = checked
            .generic_parameters_at(&GenericSite::Struct {
                module,
                declaration: name.to_string(),
            })
            .map_or_default(<[ParamDecl]>::to_vec);
        param_decls = struct_decls.into_iter().chain(param_decls).collect();
    }
    let struct_declared = &structure.binders();
    // `Self`'s binders: every struct parameter but an origin, each origin's
    // `mut=` binder among them, which a member's types and lifted
    // expressions read.
    let enclosing_binders = EnclosingBinders::of(
        value_and_type_binders(struct_declared)
            .chain(value_and_type_binders(&signature.parameters)),
    );
    let defaults = regular
        .iter()
        .map(|param| {
            let position = m
                .params
                .iter()
                .position(|candidate| std::ptr::eq(candidate, *param))
                .unwrap_or(m.params.len());
            lower_default(
                DefaultLowering {
                    checked,
                    overloads,
                    owner: &mangled,
                    parameter: param,
                    default: m.defaults.get(position).copied().flatten(),
                    binders: &enclosing_binders,
                    ty: signature.default_param(position),
                },
                functions,
                declarations,
                invariant_errors,
            )
        })
        .collect();
    // An initializer's `out self` is its result, as upstream's `out`
    // argument is the signature's result argument: no receiver slot leads
    // its body, and its struct is the declared result, passed in memory
    // ([`initializer_byref_result`]) or returned as the value.
    let out_self = m.has_self && m.self_convention == Some(ArgConvention::Out);
    let receiver_ty = m.has_self.then(|| {
        signature.receiver.clone().unwrap_or_else(|| {
            if structure.is_trait {
                TraitDeclaration::self_type(name)
            } else {
                self_receiver_ty(name, struct_declared)
            }
        })
    });
    let byref_result = out_self && initializer_byref_result(name, effect.raises, declarations);
    let ret_ty = match &receiver_ty {
        Some(self_ty) if out_self => self_ty.clone(),
        _ => ret_ty,
    };
    let has_receiver = m.has_self && !out_self;
    declarations.functions.push(MirFunctionDeclaration {
        lowered_name: mangled.clone(),
        param_names: regular
            .iter()
            .map(|param| param.name().to_string())
            .collect(),
        param_types: regular
            .iter()
            .enumerate()
            .map(|(index, param)| {
                declared_argument_ty(
                    checked_or_record(
                        signature.param(
                            m.params
                                .iter()
                                .position(|candidate| std::ptr::eq(candidate, *param))
                                .unwrap_or(m.params.len()),
                        ),
                        &format!("parameter '{}' of method '{source_mangled}'", param.name()),
                        invariant_errors,
                    ),
                    ref_argument(usize::from(m.has_self) + index),
                )
            })
            .collect(),
        defaults,
        required: regular.iter().map(|param| !param.has_default()).collect(),
        variadic: variadic_idx.map(|index| {
            checked_or_record(
                signature.param(index),
                &format!("variadic parameter of method '{source_mangled}'"),
                invariant_errors,
            )
        }),
        variadic_convention: variadic_idx.and_then(|index| m.params[index].convention()),
        variadic_index: runtime_variadic_index(m.params, variadic_idx),
        kw_variadic: kw_variadic_idx.map(|index| {
            checked_or_record(
                signature.param(index),
                &format!("keyword variadic parameter of method '{source_mangled}'"),
                invariant_errors,
            )
        }),
        kw_variadic_convention: kw_variadic_idx.and_then(|index| m.params[index].convention()),
        positional_only: regular_marker_index(m.params, m.positional_only),
        keyword_only: effective_keyword_only_index(m.params, m.keyword_only, variadic_idx),
        param_decls,
        has_receiver,
        receiver_convention: m.self_convention.filter(|_| has_receiver),
        param_conventions: regular.iter().map(DeclaredParam::convention).collect(),
        ret_ty: ret_ty.clone(),
        returns_reference: effect.returns_reference,
        result_convention: ResultConvention::slot_if(byref_result),
        raises: effect.raises,
        error_ty: effect.error.clone(),
        ref_params: regular
            .iter()
            .map(|param| is_ref(&param.convention()))
            .collect(),
        receiver_ref: has_receiver.then(|| ref_argument(0)).flatten(),
        availability: effect.availability.clone(),
        enclosing: None,
        region_binders: Vec::new(),
        inline: m.inline,
        provenance: mojito_checked::declaration::FunctionProvenance::Source,
    });
    // A method's receiver `self` is the implicit first parameter,
    // followed by the declared params.
    let mut names: Vec<String> = Vec::new();
    let mut ptys: Vec<Ty> = Vec::new();
    let mut owned: Vec<bool> = Vec::new();
    let mut refp: Vec<bool> = Vec::new();
    let receiver = usize::from(m.has_self);
    let handle = |index: usize| ref_argument(index).map(|reference| reference.mutability);
    let mut inferred = Vec::new();
    if let Some(self_ty) = receiver_ty.filter(|_| has_receiver) {
        inferred.push(handle(0));
        names.push("self".to_string());
        ptys.push(self_ty);
        owned.push(is_owned(&m.self_convention));
        refp.push(is_ref(&m.self_convention));
    }
    // The named result follows the ABI parameters: an initializer's
    // `out self`, or a declared `out` parameter.
    let named_result = m
        .params
        .iter()
        .find(|param| DeclaredParam::is_named_result(*param))
        .map(DeclaredParam::name)
        .or_else(|| out_self.then_some("self"));
    let caller_params = || {
        m.params
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.is_named_result())
    };
    names.extend(caller_params().map(|(_, p)| p.name().to_string()));
    names.extend(named_result.map(str::to_string));
    ptys.extend(caller_params().map(|(param, p)| {
        body_parameter_ty(
            p,
            checked_or_record(
                signature.param(param),
                &format!("parameter '{}' of method '{source_mangled}'", p.name()),
                invariant_errors,
            ),
            declarations.collectors.decls(),
        )
    }));
    owned.extend(caller_params().map(|(_, p)| is_owned(&p.convention())));
    refp.extend(caller_params().map(|(_, p)| is_ref(&p.convention())));
    inferred.extend(caller_params().map(|(_, p)| {
        regular
            .iter()
            .position(|candidate| std::ptr::eq(*candidate, p))
            .and_then(|position| handle(receiver + position))
    }));
    lower_fn_nested(
        FunctionLowering {
            checked,
            name: &mangled,
            parameter_names: &names,
            parameter_types: ptys,
            enclosing_binders,
            owned_parameters: owned,
            reference_parameters: refp,
            handle_binders: inferred,
            returns_reference: effect.returns_reference,
            ret_ty,
            raises: effect.raises,
            error_ty: effect.error,
            named_result,
            receiver_result: out_self,
            result_convention: ResultConvention::slot_if(byref_result),
            statements: m.statements,
            returned: None,
            overloads,
            callables: &HashMap::new(),
        },
        functions,
        declarations,
        invariant_errors,
    );
}

/// The struct or trait a member of which MIR lowers.
#[derive(Clone, Copy)]
struct StructLowering<'a> {
    checked: &'a CheckedProgram,
    overloads: &'a std::sync::Arc<mojito_checked::package::ProgramOverloads>,
    module: Option<&'a String>,
    name: &'a str,
    /// Whether `name` is a trait, whose one binder `_Self`
    /// ([`TraitDeclaration::self_binder`]) encloses its members.
    is_trait: bool,
}

impl<'a> StructLowering<'a> {
    /// The struct `name` of `module`, as `checked` lowers its members.
    const fn new(checked: &'a CheckedProgram, module: Option<&'a String>, name: &'a str) -> Self {
        Self {
            checked,
            overloads: checked.overloads(),
            module,
            name,
            is_trait: false,
        }
    }

    /// The trait `name` of `module`, as `checked` lowers its members.
    const fn of_trait(
        checked: &'a CheckedProgram,
        module: Option<&'a String>,
        name: &'a str,
    ) -> Self {
        Self {
            is_trait: true,
            ..Self::new(checked, module, name)
        }
    }

    /// The compile-time parameters enclosing its members: a struct's
    /// declared ones, a trait's `_Self`.
    fn binders(&self) -> Vec<ParamDecl> {
        if self.is_trait {
            return vec![TraitDeclaration::self_binder(self.name)];
        }
        self.checked
            .generic_parameters_at(&GenericSite::Struct {
                module: self.module.cloned(),
                declaration: self.name.to_string(),
            })
            .map_or_default(<[ParamDecl]>::to_vec)
    }
}

/// A struct member as MIR lowers it: a method the struct spells, or the
/// wrapper of a trait default it inherits, whose parameters are a resolved
/// signature's ([`mojito_checked::checked::CheckedDefaultWrapper`]).
struct StructMember<'a, P> {
    /// The name it is registered and counted under.
    name: &'a str,
    /// The symbol it lowers to.
    lowered: String,
    /// Its checked signature, at its position among the struct's members.
    signature: &'a mojito_checked::checked::CheckedSignature,
    params: &'a [P],
    has_self: bool,
    self_convention: Option<ArgConvention>,
    positional_only: Option<usize>,
    keyword_only: Option<usize>,
    /// Its body's statement nodes.
    statements: &'a [CheckedStmtId],
    /// Each parameter's checked default node.
    defaults: Vec<Option<CheckedNodeId>>,
    inline: mojito_checked::declaration::InlineLevel,
}

/// A declaration parameter whose default [`lower_default`] lowers: `default`
/// is its default's checked node, `ty` its checked type, and `binders` the
/// binders in scope at the declaration, which the default function lacks.
/// Lower the parameter defaults of `m`, the bodiless `index`-th method of
/// the trait `name`, onto its requirement's declaration
/// ([`TraitRequirement::defaults`]), as upstream's requirement function type
/// carries each default attribute: a literal or a conversion of one as its
/// constant, any other default as the lifted `$default$Trait.method$param`
/// function over the binders it reads, its trait's `_Self` (the default's
/// `Self`) and the requirement's own, which a call through the bound
/// leaving the slot out applies.
fn lower_requirement_defaults(
    (checked, name, index): (&CheckedProgram, &str, usize),
    m: &mojito_checked::checked::CheckedTraitMethod,
    functions: &mut Vec<(String, MirFunction)>,
    declarations: &mut MirDeclarations,
    invariant_errors: &mut Vec<String>,
) {
    let overloads = checked.overloads();
    let binders = EnclosingBinders::of(&[TraitDeclaration::self_binder(name)])
        .with(value_and_type_binders(&m.signature.parameters));
    let regular: Vec<(usize, &mojito_checked::checked::CheckedFnParam)> = m
        .params
        .iter()
        .enumerate()
        .filter(|(_, param)| {
            param.kind == ParamKind::Regular
                && !matches!(param.convention, Some(ArgConvention::Out))
        })
        .collect();
    let self_type = TraitDeclaration::self_type(name);
    let defaults: Vec<Option<CheckedConst>> = regular
        .iter()
        .map(|(position, param)| {
            let ty = m
                .signature
                .default_param(*position)
                .and_then(|ty| crate::mir::call_defaults::replace_abstract_self(ty, &self_type));
            lower_default(
                DefaultLowering {
                    checked,
                    overloads,
                    owner: &m.symbol,
                    parameter: *param,
                    default: param.default,
                    binders: &binders,
                    ty: ty.as_ref(),
                },
                functions,
                declarations,
                invariant_errors,
            )
        })
        .collect();
    // A package's unit lowers apart from its trait's declaration, which
    // already holds the defaults the package's lowering gave it.
    let Some(declaration) = declarations
        .traits
        .iter_mut()
        .find(|declaration| declaration.name == name)
    else {
        return;
    };
    let requirement = declaration
        .requirements
        .get_mut(index)
        .filter(|requirement| {
            requirement.name == m.name
                && requirement
                    .param_names
                    .iter()
                    .eq(regular.iter().map(|(_, param)| &param.name))
        });
    match requirement {
        Some(requirement) => requirement.defaults = defaults,
        None => invariant_errors.push(format!(
            "trait '{name}' declares no requirement '{}' at method {index} for its defaults",
            m.name
        )),
    }
}

struct DefaultLowering<'a, P> {
    checked: &'a CheckedProgram,
    overloads: &'a std::sync::Arc<mojito_checked::package::ProgramOverloads>,
    owner: &'a str,
    parameter: &'a P,
    default: Option<CheckedNodeId>,
    binders: &'a EnclosingBinders,
    ty: Option<&'a Ty>,
}

impl<P> Clone for DefaultLowering<'_, P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P> Copy for DefaultLowering<'_, P> {}

/// A parameter's default metadata ([`mir_default`]), or, for any other
/// default, the zero-parameter function `$default$<owner>$<parameter>`
/// lowered from the expression, whose compile-time application a call
/// leaving the slot out materializes. A
/// default naming a binder in scope (`Self.n * 2`, an enclosing `n`) reads
/// it as the function's own: the function declares those binders, and the
/// elaborator instantiates it with its owner instance's arguments.
fn lower_default<P: DeclaredParam>(
    request: DefaultLowering<'_, P>,
    functions: &mut Vec<(String, MirFunction)>,
    declarations: &mut MirDeclarations,
    invariant_errors: &mut Vec<String>,
) -> Option<CheckedConst> {
    let DefaultLowering {
        checked,
        overloads,
        owner,
        parameter,
        default: node,
        binders,
        ty,
    } = request;
    let node = node?;
    if let Some(constant) = mir_default(checked, node) {
        return Some(constant);
    }
    let ty = ty?;
    let binders = binders.read_by(checked.tables(), node);
    let function = mojito_symbol::symbol::lifted_default_name(owner, parameter.name());
    lower_expression_thunk(
        ExpressionThunk {
            checked,
            overloads,
            name: &function,
            prologue: &[],
            node,
            binders: &binders,
            ty,
            callables: &HashMap::new(),
        },
        functions,
        declarations,
        invariant_errors,
    );
    Some(CheckedConst::Evaluate {
        function: SymbolRef::new(function),
        arguments: Vec::new(),
    })
}

/// A zero-parameter function returning one checked expression over the
/// binders in scope: an evaluated default (`$default$…`), or a `comptime if`
/// condition or a `comptime for` display the elaborator runs
/// (`$comptime$…`). `prologue` holds the local `comptime` display bindings
/// the expression reads, which the function binds before it returns, and
/// `node` is the expression's checked node.
#[derive(Clone, Copy)]
struct ExpressionThunk<'a> {
    checked: &'a CheckedProgram,
    overloads: &'a std::sync::Arc<mojito_checked::package::ProgramOverloads>,
    name: &'a str,
    prologue: &'a [CheckedStmtId],
    node: CheckedNodeId,
    binders: &'a EnclosingBinders,
    ty: &'a Ty,
    /// The nested `def`s the expression calls directly.
    callables: &'a HashMap<mojito_types::origin::OwnerId, NestedInfo>,
}

/// Lower `<prologue>; return <node>` as the function `name`, whose
/// compile-time parameters are the binders and whose value binders are frame
/// locals, and declare it. HIR lowers the returned value from its node.
fn lower_expression_thunk(
    thunk: ExpressionThunk<'_>,
    functions: &mut Vec<(String, MirFunction)>,
    declarations: &mut MirDeclarations,
    invariant_errors: &mut Vec<String>,
) {
    let ExpressionThunk {
        checked,
        overloads,
        name,
        prologue,
        node,
        binders,
        ty,
        callables,
    } = thunk;
    lower_fn_nested(
        FunctionLowering {
            checked,
            name,
            parameter_names: &[],
            parameter_types: Vec::new(),
            enclosing_binders: binders.clone(),
            owned_parameters: Vec::new(),
            reference_parameters: Vec::new(),
            handle_binders: Vec::new(),
            returns_reference: false,
            ret_ty: ty.clone(),
            raises: false,
            error_ty: None,
            named_result: None,
            receiver_result: false,
            result_convention: ResultConvention::Direct,
            statements: prologue,
            returned: Some(node),
            overloads,
            callables,
        },
        functions,
        declarations,
        invariant_errors,
    );
    declarations.functions.push(MirFunctionDeclaration {
        lowered_name: name.to_string(),
        param_names: Vec::new(),
        param_types: Vec::new(),
        defaults: Vec::new(),
        required: Vec::new(),
        variadic: None,
        variadic_convention: None,
        variadic_index: None,
        kw_variadic: None,
        kw_variadic_convention: None,
        positional_only: None,
        keyword_only: None,
        param_decls: binders.declarations.clone(),
        has_receiver: false,
        receiver_convention: None,
        param_conventions: Vec::new(),
        ret_ty: ty.clone(),
        returns_reference: false,
        result_convention: ResultConvention::Direct,
        raises: false,
        error_ty: None,
        ref_params: Vec::new(),
        receiver_ref: None,
        availability: Vec::new(),
        enclosing: None,
        region_binders: Vec::new(),
        inline: mojito_checked::declaration::InlineLevel::Automatic,
        provenance: mojito_checked::declaration::FunctionProvenance::Source,
    });
}

/// The functions one function's lowering lifts for its compile-time
/// expressions, each under the name the check gave it
/// (`$comptime$<owner>$c<k>`), over the binders its application names: an
/// expression the check lifted from a `comptime if` leaf, a type or a
/// parameter argument, or a local `comptime` value (`h(L[0])`, `y >= 1.5`),
/// a `comptime for`'s spelled `__iter__()` call
/// (`ComptimeIteration::initial`), each lifted once the owner's body is
/// lowered ([`Self::request_applications`]), and a local `comptime` binding
/// of a display (`comptime L = [n, n + 1]`), which has no runtime form and
/// is lifted once, under the name the check gave its sequence, for the loop
/// headers over its name and the reads of an element or the length. A
/// function that reads the display's name begins by binding the display.
/// MIR names no function of its own: every branch, loop header, and
/// parameter constant carries the check's expression, whose applications
/// the elaborator demands and runs.
#[derive(Default)]
struct ComptimeThunks {
    owner: String,
    requests: Vec<ThunkRequest>,
    /// The owner's local `comptime` bindings lowered so far that denote no
    /// parameter expression, the displays among them, in declaration order
    /// ([`Self::bind_evaluated`]): a thunk that reads one begins by binding
    /// it.
    evaluated: Vec<EvaluatedBinding>,
    /// The owner's local `comptime` bindings of a parameter expression
    /// lowered so far ([`Self::bind_value`]), which every thunk requested
    /// after them reads ([`EnclosingBinders::comptime_bindings`]).
    bound_values: Vec<(
        mojito_types::origin::OwnerId,
        mojito_types::param_expr::ParamExpr,
    )>,
    /// The binders in scope at each block lowered so far, one entry per
    /// distinct set ([`Self::enter_scope`]): the owner's, and those under
    /// each nest of `comptime for` loops.
    scopes: Vec<EnclosingBinders>,
    /// The owner's nested `def`s that capture nothing
    /// ([`Self::inherit_callables`]): a thunk calls each directly, as the
    /// generator over the binders the thunk itself declares.
    callables: HashMap<mojito_types::origin::OwnerId, NestedInfo>,
}

/// A local `comptime` binding of a display the elaborator evaluates
/// (`comptime L = [n, n + 1]`), which references its value's node as an SSA
/// use names its definition.
#[derive(Clone)]
struct DisplayBinding<'a> {
    owner: mojito_types::origin::OwnerId,
    name: String,
    /// The display's value, built in place where it crosses
    /// (`materialize[L]()`).
    value: Node<'a>,
    ty: Ty,
    /// The binders in scope where the binding is declared.
    binders: EnclosingBinders,
    /// How many evaluated bindings were declared before it.
    preceding: usize,
}

/// One lifted expression: the thunk's name, the node of the expression it
/// returns at `ty`, the binders in scope there, and the evaluated bindings
/// declared before it.
struct ThunkRequest {
    name: String,
    node: CheckedNodeId,
    binders: EnclosingBinders,
    ty: Ty,
    evaluated: Vec<EvaluatedBinding>,
}

/// A local `comptime` binding that denotes no parameter expression: its
/// owner and its statement node, which a thunk that reads the binding lowers
/// in its prologue.
#[derive(Clone)]
struct EvaluatedBinding {
    owner: mojito_types::origin::OwnerId,
    id: CheckedStmtId,
}

impl ComptimeThunks {
    fn for_owner(owner: &str) -> Self {
        Self {
            owner: owner.to_string(),
            ..Self::default()
        }
    }

    /// Record a local `comptime` binding of a display, declared by
    /// statement node `id`, and lift the display as the function the check named in
    /// `sequence`, its application to the binders in scope at the binding,
    /// which a type or a parameter argument that reads an element or the
    /// length carries.
    /// The function's parameters are the binders the application names, in
    /// its argument order.
    fn bind_display(
        &mut self,
        id: CheckedStmtId,
        binding: &DisplayBinding<'_>,
        sequence: &mojito_types::param_expr::ParamExpr,
    ) -> Result<(), String> {
        let mojito_types::param_expr::ParamKind::Apply { function, args, .. } = sequence.kind()
        else {
            return Err(format!(
                "comptime display `{}` denotes `{sequence}`, not an application",
                binding.name
            ));
        };
        let declarations = args
            .iter()
            .map(|arg| {
                arg.as_decl_ref()
                    .and_then(|reference| {
                        binding
                            .binders
                            .declarations
                            .iter()
                            .find(|declaration| declaration.binder().id == reference.id)
                    })
                    .cloned()
                    .ok_or_else(|| {
                        format!(
                            "comptime display `{}` is applied to `{arg}`, which is no binder \
                             in scope",
                            binding.name
                        )
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.requests.push(ThunkRequest {
            name: function.to_string(),
            node: binding.value.id(),
            binders: EnclosingBinders {
                declarations,
                comptime_bindings: self.bound_values.clone(),
                lifted: true,
                ..binding.binders.clone()
            },
            ty: binding.ty.clone(),
            evaluated: self.evaluated[..binding.preceding].to_vec(),
        });
        self.bind_evaluated(binding.owner, id);
        Ok(())
    }

    /// Record that the local `comptime` binding `owner`, declared by
    /// statement node `id`, denotes no parameter expression: a thunk that
    /// reads it evaluates the statement first.
    fn bind_evaluated(&mut self, owner: mojito_types::origin::OwnerId, id: CheckedStmtId) {
        self.evaluated.push(EvaluatedBinding { owner, id });
    }

    /// Record that the local `comptime` binding `owner` denotes `value`
    /// (`comptime k = n + 1`), for the thunks that read it.
    fn bind_value(
        &mut self,
        owner: mojito_types::origin::OwnerId,
        value: mojito_types::param_expr::ParamExpr,
    ) {
        self.bound_values.push((owner, value));
    }

    /// The expression the local `comptime` binding `owner` denotes.
    fn bound_value(
        &self,
        owner: mojito_types::origin::OwnerId,
    ) -> Option<mojito_types::param_expr::ParamExpr> {
        comptime_binding_value(&self.bound_values, owner)
    }

    /// Record the binders in scope at a block being lowered.
    fn enter_scope(&mut self, binders: &EnclosingBinders) {
        let known = |scope: &EnclosingBinders| {
            scope.declarations.len() == binders.declarations.len()
                && scope
                    .declarations
                    .iter()
                    .zip(&binders.declarations)
                    .all(|(known, entered)| known.binder().id == entered.binder().id)
        };
        if !self.scopes.iter().any(known) {
            self.scopes.push(binders.clone());
        }
    }

    /// Request the function of each expression of the owner's `body` the
    /// check lifted by name, the operand of a parameter constant
    /// ([`CheckedOp::ParamConstant`]'s `lifted`): a
    /// type or a parameter argument, or a local `comptime` value, that
    /// computes an `Int` or a `Bool` some way the parameter domain does not
    /// express. The function's parameters are the binders the application
    /// names, in its argument order, out of the narrowest scope that
    /// declares them all; it reads every local `comptime` binding of the
    /// body. An application inside a nested `def` or closure is that
    /// declaration's, which reads the bindings of its own body.
    fn request_applications(&mut self, checked: &CheckedProgram, body: &[CheckedStmtId]) {
        let tables = checked.tables();
        let mut found = Vec::new();
        // A `comptime for`'s iterator starts with its iteration's initial
        // application, requested where the walk reaches the construction
        // spelled for the iterable.
        let mut iterations = HashMap::new();
        tables.walk(body, &mut |reached| match reached {
            Walked::Statement(statement) => match &statement.op {
                CheckedStmtOp::Def(_) | CheckedStmtOp::Struct(_) | CheckedStmtOp::Trait(_) => {
                    WalkResult::SkipBodies
                }
                CheckedStmtOp::ComptimeFor {
                    iter,
                    iteration: Some(iteration),
                    ..
                } => {
                    iterations.insert(tables.core(*iter), iteration.initial.clone());
                    WalkResult::Advance
                }
                _ => WalkResult::Advance,
            },
            Walked::Expression(node) => {
                // The lifted function returns the value of the constant's
                // operand: the expression under its implicit operations,
                // but for its consumer's uses over the constant.
                if let CheckedOp::ParamConstant {
                    value,
                    lifted: Some(operand),
                    ..
                } = &node.op
                {
                    found.push((*operand, value.clone()));
                }
                found.extend(
                    iterations
                        .remove(&node.id)
                        .map(|initial| (node.id, initial)),
                );
                WalkResult::Advance
            }
        });
        for (node, application) in found {
            let Some(node) = tables.expression(node) else {
                continue;
            };
            let mojito_types::param_expr::ParamKind::Apply { function, args, .. } =
                application.kind()
            else {
                continue;
            };
            // A call the check applied by the callee's own name lifts
            // nothing.
            let lifted = mojito_symbol::symbol::lifted_owner(function).is_some_and(|owner| {
                !matches!(owner, mojito_symbol::symbol::LiftedOwner::Default { .. })
            });
            if !lifted
                || self
                    .requests
                    .iter()
                    .any(|request| request.name == *function)
            {
                continue;
            }
            // A display constant's function returns the display at its own
            // type, whatever list the application denotes.
            let Some(ty) = application.meta().as_value().or(node.ty.as_ref()).cloned() else {
                continue;
            };
            // A callable binder is an argument like any other value binder:
            // the thunk takes it as a parameter and calls its constant.
            let declared = |scope: &EnclosingBinders| {
                args.iter()
                    .map(|arg| {
                        let reference = arg.as_decl_ref()?;
                        scope
                            .declarations
                            .iter()
                            .chain(&scope.callables)
                            .find(|declaration| declaration.binder().id == reference.id)
                            .cloned()
                    })
                    .collect::<Option<Vec<_>>>()
            };
            let Some((scope, declarations)) = self
                .scopes
                .iter()
                .filter_map(|scope| Some((scope, declared(scope)?)))
                .min_by_key(|(scope, _)| scope.declarations.len())
            else {
                continue;
            };
            self.requests.push(ThunkRequest {
                name: function.to_string(),
                node: node.id,
                binders: EnclosingBinders {
                    declarations,
                    comptime_bindings: self.bound_values.clone(),
                    lifted: true,
                    ..scope.clone()
                },
                ty,
                evaluated: self.evaluated.clone(),
            });
        }
    }

    /// Keep the entries of the owner's nested-callable `registry` a thunk
    /// calls directly: a `def` with neither storage nor captures. A
    /// capturing one has no compile-time value, which the check rejects.
    fn inherit_callables(&mut self, registry: &HashMap<mojito_types::origin::OwnerId, NestedInfo>) {
        self.callables = registry
            .iter()
            .filter(|(_, info)| info.storage.is_none() && info.captures.is_empty())
            .map(|(binding, info)| (*binding, info.clone()))
            .collect();
    }

    /// Lower every requested thunk, each `return <expression>` at its type
    /// over the binders its request recorded, after the evaluated bindings
    /// the expression reads.
    fn lower(
        self,
        checked: &CheckedProgram,
        overloads: &std::sync::Arc<mojito_checked::package::ProgramOverloads>,
        functions: &mut Vec<(String, MirFunction)>,
        declarations: &mut MirDeclarations,
        invariant_errors: &mut Vec<String>,
    ) {
        for request in &self.requests {
            // A function the check named is lifted by the first owner that
            // spells its expression.
            if declarations
                .functions
                .iter()
                .any(|declared| declared.lowered_name == request.name)
            {
                continue;
            }
            let prologue = thunk_prologue(checked, request.node, &request.evaluated);
            lower_expression_thunk(
                ExpressionThunk {
                    checked,
                    overloads,
                    name: &request.name,
                    prologue: &prologue,
                    node: request.node,
                    binders: &request.binders,
                    ty: &request.ty,
                    callables: &self.callables,
                },
                functions,
                declarations,
                invariant_errors,
            );
        }
    }
}

/// The statement nodes of the `evaluated` bindings a thunk returning the
/// expression of node `node` reads, in declaration order: the ones the
/// expression names, and the ones their values name in turn.
fn thunk_prologue(
    checked: &CheckedProgram,
    node: CheckedNodeId,
    evaluated: &[EvaluatedBinding],
) -> Vec<CheckedStmtId> {
    let mut read = bindings_read(checked.tables(), node);
    let mut statements = Vec::new();
    for binding in evaluated.iter().rev() {
        if read.contains(&binding.owner) {
            if let Some(CheckedStmtOp::Comptime { value, .. }) =
                checked.tables().statement(binding.id).map(|node| &node.op)
            {
                read.extend(bindings_read(checked.tables(), *value));
            }
            statements.push(binding.id);
        }
    }
    statements.reverse();
    statements
}

/// The call the check selected for an expression whose op is `op`
/// ([`mojito_checked::checked::CheckedCallee::contract`]).
fn selected_call(
    op: &mojito_checked::checked::CheckedOp,
) -> Option<mojito_checked::checked::CheckedCallContract> {
    op.callee()?.contract.as_deref().cloned()
}

/// The function an expression whose op is `op` names: its selected call's
/// target, else the callable the check resolved it to.
fn callable_target(op: &mojito_checked::checked::CheckedOp) -> Option<SymbolRef> {
    op.callee()?.function().map(SymbolRef::new)
}

/// The callable the check resolved an expression whose op is `op` to,
/// when it records no selected call.
fn resolved_callable(op: &mojito_checked::checked::CheckedOp) -> Option<SymbolRef> {
    op.callee()?.target.as_deref().map(SymbolRef::new)
}

/// Whether checked type `ty` is a pointer whose provenance designates a
/// single checked place.
fn origin_bearing_pointer(ty: Option<&Ty>) -> bool {
    ty.and_then(Ty::pointer_lit_ref)
        .is_some_and(|reference| reference.origin.single_place())
}

/// Every binder of a declared list but an origin, each origin's `mut=`
/// binder among them: what a body's types and lifted expressions read, as
/// upstream's instance binds every declared parameter.
fn value_and_type_binders(declarations: &[ParamDecl]) -> impl Iterator<Item = &ParamDecl> {
    declarations.iter().filter(|decl| !decl.is_origin())
}

/// The checked bindings the name nodes at and under node `node` read.
fn bindings_read(
    tables: &mojito_checked::checked::CheckedTables,
    node: CheckedNodeId,
) -> HashSet<mojito_types::origin::OwnerId> {
    let mut owners = HashSet::new();
    tables.walk_expression(node, &mut |reached| {
        if let Walked::Expression(node) = reached
            && matches!(node.op, CheckedOp::Identifier(..))
        {
            owners.extend(node.binding);
        }
        WalkResult::Advance
    });
    owners
}

/// `ty`, a declaration's checked type for `description`; when the check
/// recorded none, an invariant error and no type.
fn checked_or_record(ty: Option<&Ty>, description: &str, invariant_errors: &mut Vec<String>) -> Ty {
    ty.cloned().unwrap_or_else(|| {
        invariant_errors.push(format!("missing checked type for {description}"));
        Ty::none()
    })
}

/// The type a declaration declares a runtime argument of checked type `ty`
/// at: a `ref` argument's `!lit.ref` type `reference` over it, as upstream
/// types the argument, every other one's `ty`.
pub(crate) fn declared_argument_ty(ty: Ty, reference: Option<mojito_types::origin::RefTy>) -> Ty {
    match reference {
        Some(reference) => Ty::lit_ref(mojito_types::origin::RefTy {
            referent: ty,
            ..reference
        }),
        None => ty,
    }
}

/// The checked effect `signature` holds for the declaration `description`;
/// when the check recorded none, an invariant error and no effect.
fn effect_or_record(
    signature: &mojito_checked::checked::CheckedSignature,
    description: &str,
    invariant_errors: &mut Vec<String>,
) -> mojito_checked::checked::DeclarationEffect {
    signature.effect.clone().unwrap_or_else(|| {
        invariant_errors.push(format!("missing checked effect for {description}"));
        mojito_checked::checked::DeclarationEffect::default()
    })
}

/// A walrus over a place whose stored value is being lowered: its value
/// node, the walrus's type, and the copy of the value it yields, taken once
/// the store lowers that value.
struct WalrusYield {
    value: mojito_checked::checked::CheckedNodeId,
    ty: Option<Ty>,
    copy: Option<Reg>,
}

/// Flattens nested `Expr`s into the instruction list of the region being
/// built, which `f.body` holds while it builds.
struct Flatten<'a> {
    f: &'a mut MirFunction,
    /// An expression thunk's result, which its value converts to as it
    /// returns, since no check recorded the conversion on the expression;
    /// `None` for any other body.
    thunk_result: Option<Ty>,
    next_reg: u32,
    /// Interner: a variable name's first appearance assigns its `VarId`.
    vars: Vec<String>,
    /// Checked storage type for each interned variable. This is populated from
    /// checked parameters/uses and `HirInstr::Bind` before places are emitted.
    var_types: HashMap<VarId, Ty>,
    /// Runtime slots assigned to checked binding identities that do not have a
    /// statement-level HIR declaration, notably comprehension generators.
    owner_vars: HashMap<mojito_types::origin::OwnerId, VarId>,
    /// Nested `def`s in scope (name → lifted target + captures); a call to one is
    /// rewritten to the mangled function with its captures prepended, and the
    /// nested `def` statement itself lowers to nothing.
    nested: HashMap<mojito_types::origin::OwnerId, NestedInfo>,
    /// The program's overload sets, which name a function value, an
    /// overloaded call's lowered symbol, and a fieldwise constructor's
    /// parameters; shared by every function lowered from one program.
    overloads: std::sync::Arc<mojito_checked::package::ProgramOverloads>,
    /// The program's checked tables, shared with HIR construction.
    checked: &'a std::sync::Arc<mojito_checked::checked::CheckedTables>,
    /// The HIR being lowered, whose blocks a region op's regions name.
    cfg: &'a Cfg,
    /// The next loop label free in this function: a `try` part's HIR
    /// numbers its loops from here.
    next_label: u32,
    /// The local `comptime` display bindings in the scopes enclosing the
    /// block being lowered, in declaration order: a `try` region sees its
    /// enclosing scopes' and its own, and its own go out of scope with it,
    /// as the check scopes them.
    displays: Vec<DisplayBinding<'a>>,
    /// The slot each local-name node of the CFG being lowered reads
    /// ([`Cfg::slots`]), which spells that name in this frame.
    slots: HashMap<mojito_checked::checked::CheckedNodeId, VarId>,
    /// Local reference slot to its frozen owner place and permission.
    aliases: HashMap<VarId, MirLoan>,
    /// A borrowed loop's retained-source slot to the place it borrows, until
    /// `GetIter` reads it: a raising `__iter__` is called on it.
    iteration_sources: HashMap<VarId, MirPlace>,
    /// A raise edge's error slot to the conversion its error takes to
    /// the error type the context propagates, which its error region runs
    /// before the raise.
    raise_conversions: HashMap<
        VarId,
        (
            mojito_checked::checked::ConversionMaterialization,
            SourceSpan,
        ),
    >,
    runtime_aliases: std::collections::HashSet<VarId>,
    /// The frame's `read` parameters, whose storage lends only an
    /// immutable reference.
    read_parameters: std::collections::HashSet<VarId>,
    /// The frame's `ref` parameters, each with the binder its storage
    /// lends a reference as mutable as: the origin binder its clause names,
    /// a bare `ref`'s implicit `x_is_origin` among them.
    handle_binders: HashMap<VarId, mojito_types::origin::Mutability>,
    /// Persistent owner loans carried by reference-bearing aggregate variables.
    /// The runtime value contains the handles; this map transfers their static
    /// loans when an aggregate is moved or forwarded into a new binding.
    aggregate_loans: HashMap<VarId, Vec<MirLoan>>,
    /// The loans a view-constructor conversion's storage (`$conv_view_r` or its call-result slot) holds
    /// on a source that is not a named place (an accessor's reference result,
    /// an intrinsic subscript element), keyed by the converted expression's
    /// HIR address: a binding of the converted value inherits them. An entry
    /// lives as long as the lowering of one HIR expression or statement.
    conversion_view_loans: HashMap<usize, Vec<MirLoan>>,
    /// The operands, by HIR address, of the `rebind`s whose values are being
    /// lowered, with each one's target: the operand's place is read
    /// retyped to it, as upstream's reference overload rebinds the pointer
    /// it returns ([`Node::rebound_place`]).
    rebound_operands: Vec<(usize, Ty)>,
    /// Hidden `$arg_loan_r` slots created for loan-carrying temporary call
    /// arguments while lowering the current statement. Flushed as `KeepAlive`
    /// uses at the statement's end so the anchored loans live through the
    /// consuming call — the temporary's upstream lifetime is the full
    /// statement.
    pending_argument_anchors: Vec<VarId>,
    /// The call expressions of the current statement whose invalidation
    /// facts their own call boundary emitted, by HIR address: an enclosing
    /// call that takes one as an argument does not emit them again.
    emitted_call_invalidations: HashSet<usize>,
    /// The source locations of those calls: a receiver the check spelled
    /// over one (a trait-dispatched `copy` of a call's result) carries its
    /// facts, which the call already emitted.
    emitted_call_sites: HashSet<(Option<String>, mojito_common::token::Span)>,
    /// Write-back places materialized inside the operation being lowered,
    /// innermost last, each awaiting its setter call
    /// ([`write_back::PendingWriteBack`]).
    pending_write_backs: Vec<write_back::PendingWriteBack<'a>>,
    /// The open calls' setup frames, innermost last. A frame holds the
    /// deferred reads of exactly one call's immediate by-value place
    /// arguments ([`calls::CallSetup`]).
    call_setups: Vec<calls::CallSetup>,
    /// The call-result slot each memory-returned result register was bound
    /// to ([`call_results::CValue`]), so no result is bound twice.
    call_result_slots: HashMap<u32, VarId>,
    /// The by-value operand being lowered whose reference result is read at
    /// its call's setup ([`calls::SetupReference`]).
    setup_reference: Option<calls::SetupReference>,
    /// How many call operands enclose the expression being lowered: a frame
    /// belongs to the operands lowered at the depth it was opened at.
    argument_depth: usize,
    /// True only while lowering the argument list of a call that carries no
    /// other channel for a temporary argument's loans — a plain, method, or
    /// callable-value call without checker-selected `ref`-argument borrows or
    /// recorded transfer effects. Constructions aggregate their arguments'
    /// loans into the result, and the excluded callees install them at their
    /// borrow or transfer destinations; anchoring there adds a conflicting
    /// duplicate borrow.
    allow_argument_anchors: bool,
    /// How each call operand lowered so far binds its parameter, keyed by
    /// node address: the convention its call's selected callee declares
    /// for it, which the call records before its operands are lowered
    /// ([`Flatten::bind_call_operands`]).
    operand_bindings: HashMap<usize, call_results::OperandBinding>,
    /// Accumulated transferred loans per interior destination domain
    /// (`(root, path)`), so repeated transfers into one domain merge while
    /// sibling domains keep independent generations.
    transfer_domain_loans: HashMap<(VarId, Vec<mojito_types::origin::OriginSeg>), Vec<MirLoan>>,
    /// The enclosing struct's binders, then the function's own: a bracket
    /// argument forwarding a type binder (`hash[Self.H](key)`) records the
    /// binder it names, and one built from value binders (`f[1 + n]()`) the
    /// expression over them, the innermost declaration winning a shared
    /// spelling.
    enclosing_binders: EnclosingBinders,
    /// The `comptime if` conditions this function lifts as thunks.
    comptime_thunks: ComptimeThunks,
    /// The enclosing `comptime for` variables this function declares as
    /// compile-time parameters (a thunk lifted from a condition inside the
    /// loops), read as references to the index binders they denote.
    parameter_reads: HashMap<mojito_types::origin::OwnerId, mojito_types::param_expr::ParamRef>,
    returns_reference: bool,
    /// The walrus over a place whose stored value is being lowered.
    walrus_yield: Option<WalrusYield>,
    /// The destination each walrus of the statement being lowered yields,
    /// its store lowered ([`Self::walrus_destination`]).
    walrus_destinations: HashMap<mojito_checked::checked::CheckedNodeId, MirPlace>,
    /// The number of the next `try` this function lowers, its label:
    /// `LowerSemanticCF`'s `tryCounter`.
    next_try: u32,
    /// The `try` a raise lowered here names, and its handlers' error
    /// slots: the nearest whose body encloses it, as `emitRaise` builds
    /// `lit.try.raise` to it and `findNearestErrorSlot` finds its `$err`;
    /// `None` outside every `try` body, where a raise leaves the function.
    raise_target: Option<TryTarget>,
    /// The location an op lowered now takes when it defines no register
    /// with a span: the statement or expression being lowered, as an MLIR
    /// builder carries the location of the ops it creates.
    loc: Option<SourceSpan>,
}

/// A `try` the raises of its body name: its label, each handler's error
/// slot by handler index, and the check's routes from a raised type to
/// its handler, empty when there is one handler.
#[derive(Debug, Clone)]
struct TryTarget {
    label: TryLabel,
    slots: Vec<VarId>,
    routes: Vec<mojito_checked::checked::CheckedRaiseRoute>,
}

impl TryTarget {
    /// The target of a `try` with the one handler slot `slot`.
    fn single(label: TryLabel, slot: VarId) -> Self {
        Self {
            label,
            slots: vec![slot],
            routes: Vec::new(),
        }
    }

    /// The handler a raise of `raised`, its type before conversion,
    /// enters, and that handler's slot, as upstream's raise site carries
    /// the handler index `finalizeErrorSlotsForHandler` stamped on it.
    fn handler(&self, raised: Option<&Ty>) -> (u32, VarId) {
        let handler = if self.routes.is_empty() {
            0
        } else {
            let raised = raised.expect("a raise in a routed try has its checked type");
            self.routes
                .iter()
                .find(|route| route.raised == *raised)
                .expect("the check routes every type a try body raises")
                .handler
        };
        (handler, self.slots[handler as usize])
    }
}

/// The expression the local `comptime` binding `owner` denotes among
/// `bindings`.
fn comptime_binding_value(
    bindings: &[(mojito_types::origin::OwnerId, ParamExpr)],
    owner: mojito_types::origin::OwnerId,
) -> Option<ParamExpr> {
    bindings
        .iter()
        .find(|(binding, _)| *binding == owner)
        .map(|(_, value)| value.clone())
}

impl<'a> Flatten<'a> {
    /// Record `var` as a `ref` binding ([`MirFunction::ref_bindings`]): its
    /// slot holds a run-time reference its reads go through. The record is
    /// the function's, so leaving a `try` part does not undo it.
    fn bind_reference(&mut self, var: VarId) {
        self.runtime_aliases.insert(var);
        self.f.ref_bindings.insert(var);
    }

    /// Whether the storage `place` designates holds a reference as a `ref`
    /// binding ([`place_holds_reference`]).
    fn place_holds_reference(&self, place: &MirPlace) -> bool {
        place_holds_reference(place, self.f.binds_reference(place.root))
    }

    /// Load the handle the `!lit.ref` field `place` stores, as upstream
    /// loads a by-reference capture out of closure storage: a `ref.make` of
    /// the field's slot, typed `ref (ref T)`, and a `ref.read` of that
    /// borrow, typed as the field's `!lit.ref`.
    fn load_field_handle(&mut self, location: SourceSpan, place: MirPlace) -> Reg {
        let root = place.root;
        let slot_ty = mir_place_handle_ty(
            &place,
            self.f.binds_reference(root),
            Some(mojito_types::origin::Mutability::Immutable),
        )
        .unwrap_or_else(Ty::error);
        let handle = place.ty.clone().unwrap_or_else(Ty::error);
        let borrow = self.fresh_typed(location.clone(), Some(root), slot_ty);
        self.emit(MirInstr::MakeRef {
            dest: borrow,
            place,
        });
        self.read_stored_handle(location, root, borrow, handle)
    }

    /// Emit a `ref.read` of `borrow`, a borrow of a `!lit.ref` field's slot
    /// in `root`, typed `handle`: the reference the field stores.
    fn read_stored_handle(
        &mut self,
        location: SourceSpan,
        root: VarId,
        borrow: Reg,
        handle: Ty,
    ) -> Reg {
        let read = self.fresh_typed(location, Some(root), handle);
        self.emit(MirInstr::ReadRef {
            dest: read,
            reference: borrow,
        });
        read
    }

    /// The value an operand at `place` passes ([`place_value_ty`]).
    fn place_value_ty<'p>(&self, place: &'p MirPlace) -> Option<&'p Ty> {
        place_value_ty(place, self.f.binds_reference(place.root))
    }

    /// [`Self::place_holds_reference`] for a HIR place, before it lowers:
    /// a whole `ref` binding of reference type.
    fn hir_place_holds_reference(&self, place: &hir::HirPlace) -> bool {
        place.projections.is_empty()
            && matches!(place.ty.kind(), TyKind::Ref(_))
            && self
                .owner_vars
                .get(&place.owner)
                .is_some_and(|var| self.f.binds_reference(*var))
    }

    /// Whether a variable's slot is typed as a pointer, so a projected
    /// place rooted at it addresses the pointee.
    fn pointer_valued_slot(&self, var: VarId) -> bool {
        self.var_types.get(&var).is_some_and(Ty::is_pointer)
    }

    /// Emit the `ref.make` of the referent a by-reference binding (a `mut`
    /// parameter, a capture's reference slot) binds, as upstream's
    /// assignment stores through the parameter's `!lit.ref`. The handle is
    /// typed as a reference to the slot's storage: for a pointer parameter
    /// that is the caller's pointer, never the pointee a pointer slot read
    /// through itself designates.
    fn binding_reference(&mut self, var: VarId, span: SourceSpan) -> Reg {
        let storage = MirPlace::root(var, self.var_types.get(&var).cloned());
        let handle_ty = mir_place_handle_ty(
            &storage,
            self.f.binds_reference(var),
            Some(mojito_types::origin::Mutability::Mutable),
        )
        .unwrap_or_else(Ty::error);
        let handle = self.fresh_typed(span, Some(var), handle_ty);
        let mut place = storage;
        place.through = Some(var);
        self.emit(MirInstr::MakeRef {
            dest: handle,
            place,
        });
        handle
    }

    /// A `var self` or `deinit self` call whose receiver the checker
    /// satisfied by implicit copy: an `ImplicitlyCopyable` nominal receiver
    /// runs its copy lifecycle (`__init__(copy:)`) into a fresh temporary the
    /// callee consumes, so the original place keeps its own storage and its
    /// ordinary drop. Under `deinit`, a copy owning droppable storage lives
    /// in a call-result slot whose address the call consumes, as upstream
    /// passes the copy's temporary as the `DeinitMem` operand
    /// ([`Self::consumed_copy`]). Scalars and other non-nominal values copy
    /// by plain read.
    fn copy_consuming_receiver(
        &mut self,
        receiver: Node<'a>,
        recv: Reg,
        recv_place: Option<&MirPlace>,
        deinit: bool,
    ) -> (Reg, Option<MirPlace>) {
        // The copy has its source's exact type — the receiver place's when
        // the register is a place read (the verifier types that register
        // from the place): the checker's expression type can spell the same
        // nominal type with a different argument representation (a public
        // tuple binding keeps a literal element the expression defaulted),
        // which the verifier's equality check would reject.
        let ty = self
            .f
            .reg_types
            .get(&recv.0)
            .cloned()
            .or_else(|| recv_place.and_then(|place| place.ty.clone()))
            .or_else(|| receiver.ty());
        match ty {
            Some(ty) if ty.kind().is_non_simd_struct() => {
                let copied = self.fresh_typed(receiver.location(), None, ty.clone());
                self.emit(MirInstr::CopyValue {
                    dest: copied,
                    value: recv,
                    constructor: None,
                });
                self.consumed_copy(receiver, copied, ty, deinit)
            }
            _ => (recv, None),
        }
    }

    /// `copied`, a fresh copy of type `ty` a consuming receiver takes. A
    /// memory-only `deinit` receiver's copy owning droppable storage is in a
    /// call-result slot of its own, passed as a `ref.make` of the slot,
    /// which the call consumes; any other stays in its register, which a `var` receiver takes as an owned
    /// argument does, so no slot outlives the call to be destroyed again.
    fn consumed_copy(
        &mut self,
        receiver: Node<'a>,
        copied: Reg,
        ty: Ty,
        deinit: bool,
    ) -> (Reg, Option<MirPlace>) {
        if !deinit || receiver.consumes_by_value() || !calls::owns_droppable_storage(&ty) {
            return (copied, None);
        }
        let slot = self.call_result_slot(copied, ty, true);
        let lowered = self.read_c(receiver, call_results::CValue::Slot(slot));
        self.consume_receiver(receiver.location(), lowered, false)
    }

    /// Peel container slots that themselves store reference handles until one
    /// read through the returned handle yields `target`. This distinguishes
    /// writing a `List[ref T]` element's referent from replacing the stored
    /// `ref T` handle.
    fn peel_reference_handle_to(&mut self, mut handle: Reg, target: &Ty, site: &SourceSpan) -> Reg {
        while let Some(TyKind::Ref(outer)) = (self.f.reg_types.get(&handle.0).cloned())
            .as_ref()
            .map(Ty::kind)
        {
            if outer.referent == *target {
                break;
            }
            let TyKind::Ref(inner) = outer.referent.kind() else {
                break;
            };
            let dest = self.fresh_typed(site.clone(), None, TyKind::Ref(inner.clone()).into());
            self.emit(MirInstr::ReadRef {
                dest,
                reference: handle,
            });
            handle = dest;
        }
        handle
    }

    fn reference_handle(&mut self, expression: Node<'a>) -> Reg {
        // A `rebind` of a reference is its operand's handle, whose place is
        // read retyped.
        if let Some(handle) = self.through_rebind(expression, Self::reference_handle) {
            return handle;
        }
        // A materialized borrow-source temporary: store it in its hidden owned
        // slot (registered under the checker-minted owner) and hand back a
        // fresh handle to that slot — the auto-borrow a `ref` binding of the
        // temporary would produce. A module constant read as a receiver is
        // materialized the same way, under the constant's owner.
        let constant = expression.constant_param_value();
        let owner = expression
            .materialized_owner()
            .or_else(|| constant.then(|| expression.owner()).flatten());
        if let Some(owner) = owner {
            let variable = if let Some(variable) = self.owner_vars.get(&owner).copied() {
                variable
            } else {
                let value = match expression.recorded_value().filter(|_| constant) {
                    Some(value) => self.param_value_register(expression, value),
                    None => self.expr_op(expression),
                };
                let ty = self
                    .f
                    .reg_types
                    .get(&value.0)
                    .cloned()
                    .or_else(|| expression.ty());
                // A construction's call leaves its result register for its
                // binding to type; the hidden slot is that binding.
                if let Some(ty) = &ty {
                    self.f
                        .reg_types
                        .entry(value.0)
                        .or_insert_with(|| ty.clone());
                }
                let variable = match ty {
                    Some(ty) if self.enclosing_binders.lifted => {
                        let variable = self.var(&format!("$mat_r{}", value.0));
                        self.bind_comptime_memory(
                            expression.location(),
                            variable,
                            value,
                            ty,
                            mojito_types::origin::Mutability::Mutable,
                        );
                        variable
                    }
                    _ => {
                        let indirect = !constant && expression.unconverted_indirect_result();
                        let variable =
                            self.temporary_storage(expression, value, indirect, "$mat_r");
                        // The slot carries the loans the temporary holds, as
                        // a borrow-source slot does: a pointer's keep its
                        // pointee's storage alive while the slot is read.
                        let loans = self.aggregate_borrows_unmaterialized(expression);
                        self.establish_storage_loans(expression, variable, loans);
                        variable
                    }
                };
                self.owner_vars.insert(owner, variable);
                variable
            };
            let place = self.hidden_slot_place(variable);
            let dest = self.fresh(expression.location(), Some(variable));
            self.emit(MirInstr::MakeRef {
                dest,
                place: place.clone(),
            });
            if let Some(ty) = mir_place_handle_ty(&place, self.f.binds_reference(place.root), None)
            {
                self.f.reg_types.insert(dest.0, ty);
            }
            return dest;
        }
        if let Some(reference) = expression.reference_result() {
            if let Some(place) = self.lower_projected_reference_place(expression) {
                let dest = self.fresh_typed(
                    expression.location(),
                    Some(place.root),
                    TyKind::Ref(reference).into(),
                );
                self.emit(MirInstr::MakeRef { dest, place });
                return dest;
            }
            let mut result = self.expr_op(expression);
            self.f
                .reg_types
                .insert(result.0, TyKind::Ref(reference).into());
            // A reference-returning subscript over reference-valued storage has
            // an outer handle to the container slot and an inner handle stored
            // in that slot. Peel only the outer layers that expression typing
            // read through. The returned register remains a handle whose single
            // read produces the checker's ordinary expression type.
            if let Some(checked) = expression.ty() {
                result = self.peel_reference_handle_to(result, &checked, &expression.location());
            }
            return result;
        }
        if let Some(name) = self.name_spelled(expression) {
            let var = self.expression_var(&name, expression);
            if let Some(loan) = self.aliases.get(&var).cloned() {
                let handle_ty = self
                    .var_types
                    .get(&var)
                    .filter(|ty| self.f.binds_reference(var) && matches!(ty.kind(), TyKind::Ref(_)))
                    .cloned()
                    .or_else(|| {
                        mir_place_handle_ty(
                            &loan.place,
                            self.f.binds_reference(loan.place.root),
                            Some(if loan.mutable {
                                mojito_types::origin::Mutability::Mutable
                            } else {
                                mojito_types::origin::Mutability::Immutable
                            }),
                        )
                    })
                    .unwrap_or_else(Ty::error);
                let dest =
                    self.fresh_typed(expression.location(), Some(loan.place.root), handle_ty);
                self.emit(MirInstr::MakeRef {
                    dest,
                    place: loan.place,
                });
                return dest;
            }
            if self.runtime_aliases.contains(&var) {
                let mut place = MirPlace::root(var, self.var_types.get(&var).cloned());
                place.through = Some(var);
                let handle_ty = mir_place_handle_ty(&place, self.f.binds_reference(var), None)
                    .unwrap_or_else(Ty::error);
                let dest = self.fresh_typed(expression.location(), Some(var), handle_ty);
                self.emit(MirInstr::MakeRef { dest, place });
                return dest;
            }
            // An owned variable auto-borrows where storage expects a handle
            // (a `ref` ctor field fed a bare place); a variable that itself
            // stores a handle instead falls through to the plain load below.
            let var_ty = self.var_types.get(&var).cloned();
            if !self.f.binds_reference(var) {
                let place = MirPlace::root(var, var_ty);
                let handle_ty = mir_place_handle_ty(
                    &place,
                    false,
                    expression.borrow_mutability().map(|mutable| {
                        if mutable {
                            mojito_types::origin::Mutability::Mutable
                        } else {
                            mojito_types::origin::Mutability::Immutable
                        }
                    }),
                )
                .unwrap_or_else(Ty::error);
                let dest = self.fresh_typed(expression.location(), Some(var), handle_ty);
                self.emit(MirInstr::MakeRef { dest, place });
                return dest;
            }
        }
        if matches!(
            expression.op(),
            CheckedOp::Member { .. } | CheckedOp::Index { .. }
        ) || expression.variant_projection().is_some()
        {
            // A reference-producing projection may begin with a nominal
            // accessor call (`return self.entries[i].value`). Forward through
            // that selected call's materialized handle just as a `ref` binding
            // or `mut`/`ref` actual does; rebuilding the syntax as a raw List or
            // Dict place would bypass the checked accessor contract.
            if let Some(place) = self.lower_projected_reference_place(expression) {
                let handle_ty =
                    mir_place_handle_ty(&place, self.f.binds_reference(place.root), None)
                        .unwrap_or_else(Ty::error);
                let dest = self.fresh_typed(expression.location(), Some(place.root), handle_ty);
                self.emit(MirInstr::MakeRef { dest, place });
                return dest;
            }
            let place = self.place(expression);
            let handle_ty = mir_place_handle_ty(
                &place,
                self.f.binds_reference(place.root),
                expression.borrow_mutability().map(|mutable| {
                    if mutable {
                        mojito_types::origin::Mutability::Mutable
                    } else {
                        mojito_types::origin::Mutability::Immutable
                    }
                }),
            )
            .unwrap_or_else(Ty::error);
            let stored_ty = place.ty.clone().unwrap_or_else(Ty::error);
            let holds_reference = self.place_holds_reference(&place);
            let storage = self.fresh_typed(expression.location(), Some(place.root), handle_ty);
            // A call whose result this borrows emitted its own effects at
            // its boundary.
            if !self.emitted_call_effects(expression) {
                self.emit_interior_invalidations(expression, None);
            }
            self.emit(MirInstr::MakeRef {
                dest: storage,
                place,
            });
            // A slot that stores a handle forwards it (read the stored
            // reference); an owned member/element auto-borrows, so the storage
            // borrow itself is the requested handle.
            if !holds_reference {
                return storage;
            }
            let dest = self.fresh_typed(expression.location(), None, stored_ty);
            self.emit(MirInstr::ReadRef {
                dest,
                reference: storage,
            });
            return dest;
        }
        // A reference-valued field load produces the stored frame/slot handle.
        self.expr_op(expression)
    }

    fn fresh(&mut self, span: SourceSpan, origin: Option<VarId>) -> Reg {
        let r = self.next_reg;
        self.next_reg += 1;
        self.f.spans.0.insert(r, (span.without_syntax(), origin));
        Reg(r)
    }

    /// [`Self::fresh`] for a synthetic register with no checked expression
    /// node: the caller supplies the register's type directly. Loan and
    /// consumption markers, which never hold a runtime value, use `TyKind::None`.
    fn fresh_typed(&mut self, span: SourceSpan, origin: Option<VarId>, ty: Ty) -> Reg {
        let r = self.fresh(span, origin);
        self.f.reg_types.insert(r.0, ty);
        r
    }

    /// Emit `i`, followed by its error region ([`Self::error_region`])
    /// when it raises.
    fn emit(&mut self, i: MirInstr) {
        let op = self.op(i);
        self.emit_op(op);
    }

    /// [`Self::emit`] for an op lowered before, at its own location.
    fn emit_op(&mut self, op: MirOp) {
        let raises = op.raise_edge().cloned();
        self.f.body.instrs.push(op);
        self.error_region(raises);
    }

    /// Emit a raising call whose error region the caller emits once the
    /// call's tail is in place.
    fn emit_call(&mut self, i: MirInstr) {
        let op = self.op(i);
        self.f.body.instrs.push(op);
    }

    /// `i` as an op at its location: its first result's span, else the
    /// location of the construct being lowered ([`Self::loc`]).
    fn op(&self, i: MirInstr) -> MirOp {
        let mut results = Vec::new();
        verify::instruction_result_regs(&i, &mut results);
        let loc = results
            .first()
            .and_then(|reg| self.f.spans.0.get(&reg.0))
            .map(|(span, _)| span)
            .or(self.loc.as_ref())
            .cloned()
            .map(MirLoc::from);
        MirOp::located(i, loc.as_ref())
    }

    /// The instruction of the last op lowered into the region being built.
    fn last_instr(&self) -> Option<&MirInstr> {
        self.f.body.instrs.last().map(|op| &op.instr)
    }

    /// `instrs` as ops, each at its location ([`Self::op`]).
    fn ops(&self, instrs: impl IntoIterator<Item = MirInstr>) -> Vec<MirOp> {
        instrs.into_iter().map(|i| self.op(i)).collect()
    }

    /// Run `lower` with `loc` as the location of the ops it lowers.
    fn at<T>(&mut self, loc: SourceSpan, lower: impl FnOnce(&mut Self) -> T) -> T {
        let saved = self.loc.replace(loc.without_syntax());
        let value = lower(self);
        self.loc = saved;
        value
    }

    /// The raise edge of a raising instruction about to be lowered, from its
    /// checked error type: a fresh `flag` register the instruction defines
    /// and the error slot it writes, the one `findNearestErrorSlot` finds,
    /// as upstream's throwing call returns its error flag and takes that
    /// slot as its `ByRefError` argument. The first raise naming a `try`
    /// types its slot. `None` for a non-raising instruction.
    fn raises(&mut self, ty: Option<Ty>, span: SourceSpan) -> Option<Raises> {
        let ty = ty?;
        let flag = self.fresh_typed(span, None, Ty::bool());
        let error = match &self.raise_target {
            Some(target) => Some(target.handler(Some(&ty)).1),
            None => self.f.error_slot.and_then(ErrorSlot::var),
        }
        .unwrap_or_else(|| self.edge_error_slot(flag, &ty));
        self.var_types.entry(error).or_insert_with(|| ty.clone());
        Some(Raises {
            ty,
            flag,
            error: ErrorSlot::Var(error),
        })
    }

    /// A fresh slot of type `ty` for the error of the raise edge on
    /// `flag` to write, which its error region reads on from.
    fn edge_error_slot(&mut self, flag: Reg, ty: &Ty) -> VarId {
        let slot = self.var(&format!("$edge_error{}", flag.0));
        self.var_types.insert(slot, ty.clone());
        slot
    }

    /// The raise edge of the raising call `call`, as [`Self::raises`]
    /// builds it from the error `ty` the call raises, with the conversion
    /// the checker recorded for its error to the context's error type.
    fn call_raises(&mut self, call: Node<'_>, ty: Option<Ty>) -> Option<Raises> {
        let mut raises = self.raises(ty, call.location());
        self.convert_raised(raises.as_mut(), call.raise_conversion(), call.location());
        raises
    }

    /// Have the error region of `raises` convert its error by
    /// `conversion`, the checker's conversion of it to the error type the
    /// context propagates, at `site`: the edge writes a slot of its own,
    /// which the region reads and converts into the nearest error slot.
    fn convert_raised(
        &mut self,
        raises: Option<&mut Raises>,
        conversion: Option<mojito_checked::checked::ConversionMaterialization>,
        site: SourceSpan,
    ) {
        if let (Some(raises), Some(conversion)) = (raises, conversion) {
            let slot = self.edge_error_slot(raises.flag, &raises.ty.clone());
            raises.error = ErrorSlot::Var(slot);
            self.raise_conversions.insert(slot, (conversion, site));
        }
    }

    /// Emit a raising instruction's error region once its call tail
    /// (keep-alives, transferred loans, a consumed receiver) is in place:
    /// an `if` on its flag whose `then` region marks the error slot the
    /// instruction wrote initialized and raises, as upstream's
    /// `addErrorRegions` follows each throwing call, so `CheckLifetimes`
    /// sees the slot initialized on the raise path alone. The raise names
    /// the `try` whose body encloses it, or leaves the function, through
    /// the slot the instruction wrote, or, when its error converts, through
    /// the nearest slot, which the region stores the converted error into;
    /// drop elaboration destroys at the arm's entry what that raise holds.
    fn error_region(&mut self, raises: Option<Raises>) {
        let Some(raises) = raises else {
            return;
        };
        let Some(error_slot) = raises.error.var() else {
            return;
        };
        let outer = std::mem::take(&mut self.f.body.instrs);
        self.emit_call(MirInstr::MarkInitialized {
            place: MirPlace::root(error_slot, Some(raises.ty.clone())),
        });
        let term = match self.raise_conversions.remove(&error_slot) {
            Some((conversion, site)) => {
                let error = self.converted_error(error_slot, &raises.ty, conversion, site);
                let (exit, term) = self.raise_exit(error, Some(&raises.ty));
                let exit = self.ops(exit);
                self.f.body.instrs.extend(exit);
                term
            }
            None => self.raise_term(Some(&raises.ty)),
        };
        let instrs = std::mem::replace(&mut self.f.body.instrs, outer);
        self.emit(MirInstr::If {
            results: Vec::new(),
            cond: raises.flag,
            then: Box::new(MirBlock { instrs, term }),
            elifs: Vec::new(),
            else_args: Vec::new(),
            orelse: Box::new(MirBlock {
                instrs: Vec::new(),
                term: MirTerm::Yield(Vec::new()),
            }),
        });
    }

    /// The error in `slot`, of type `ty`, converted by `conversion` at
    /// `site`, as the error region of a converting raise emits it. A
    /// constructor reading a memory-only error, or reading it as an
    /// element of its collector, takes the slot's address, and the slot
    /// keeps the error, which the raise destroys; any other one takes the
    /// moved error.
    fn converted_error(
        &mut self,
        slot: VarId,
        ty: &Ty,
        conversion: mojito_checked::checked::ConversionMaterialization,
        site: SourceSpan,
    ) -> Reg {
        let raised = if conversion.by_address {
            let place = MirPlace::root(slot, Some(ty.clone()));
            self.place_address(
                site.clone(),
                &place,
                mojito_types::origin::Mutability::Immutable,
            )
        } else {
            let raised = self.fresh_typed(site.clone(), None, ty.clone());
            self.emit(MirInstr::UseVar {
                dest: raised,
                var: slot,
                mode: UseMode::Move,
                constructor: None,
            });
            raised
        };
        let error = self.fresh_typed(site, None, conversion.ty.clone());
        self.emit(MirInstr::Call {
            dest: error,
            func: FuncRef::named(&conversion.constructor),
            raises: None,
            args: vec![raised],
            capture_accesses: Vec::new(),
            param_arg_regs: Vec::new(),
            receiver: None,
            instantiated_args: conversion.instantiated_args,
            spread: None,
            result: None,
        });
        self.record_call(error, Some(SymbolRef::new(conversion.constructor)), 0);
        error
    }

    /// The terminator raising an error of `raised`, its type before
    /// conversion, from where lowering stands, once the error is in the
    /// nearest error slot: inside a `try` body, `lit.try.raise` to the
    /// handler it routes to, and outside every body, `lit.error_return`
    /// through the function's error slot.
    fn raise_term(&self, raised: Option<&Ty>) -> MirTerm {
        match &self.raise_target {
            Some(target) => MirTerm::TryRaise {
                label: target.label,
                handler: target.handler(raised).0,
                values: Vec::new(),
            },
            None => MirTerm::ErrorReturn,
        }
    }

    /// The exit raising the error `src` from where lowering stands, as
    /// `emitRaise` lowers a raise after the error is in the nearest error
    /// slot `findNearestErrorSlot` finds, of the handler `raised`, its type
    /// before conversion, routes it to: the store of `src` into that
    /// slot, then [`Self::raise_term`]. The first raise naming a `try`
    /// types its slot, as upstream's first raise resolves
    /// `__try_error__`'s type; a string raised into an `Error` slot
    /// converts to `Error` first, as the raise converts its value to the
    /// slot's type. A raise out of a nonraising function, which has no
    /// slot, stores nothing, and `verify` reports it.
    fn raise_exit(&mut self, src: Reg, raised: Option<&Ty>) -> (Vec<MirInstr>, MirTerm) {
        let term = self.raise_term(raised);
        let slot = match &self.raise_target {
            Some(target) => Some(target.handler(raised).1),
            None => self.f.error_slot.and_then(ErrorSlot::var),
        };
        let Some(slot) = slot else {
            return (Vec::new(), term);
        };
        let ty = match self.var_types.get(&slot) {
            Some(ty) => Some(ty.clone()),
            None => self.f.reg_types.get(&src.0).cloned().inspect(|ty| {
                self.var_types.insert(slot, ty.clone());
            }),
        };
        let instrs = vec![MirInstr::DefVar {
            var: slot,
            src,
            binding_ty: ty,
            in_place: false,
        }];
        (instrs, term)
    }

    /// The callee for a free call the checker recorded no exact target for: the
    /// plain name when it isn't overloaded (the common case), else a poison
    /// marker — an overloaded call off the checked path must not guess.
    fn overloaded_name(&self, name: &str, argc: usize) -> String {
        if self.overloads.function_is_overloaded(name, argc) {
            mojito_symbol::symbol::unresolved_overload_marker(name, argc)
        } else {
            name.to_string()
        }
    }

    /// Intern a variable name to a stable `VarId` (matches `hir::Lower::var`).
    /// HIR interns every local at its declaring op, which types it.
    fn var(&mut self, name: &str) -> VarId {
        if let Some(i) = self.vars.iter().position(|n| n == name) {
            return i as VarId;
        }
        self.vars.push(name.to_string());
        (self.vars.len() - 1) as VarId
    }

    /// Intern the runtime slot for one checked binding. Same-spelled lexical
    /// declarations deliberately receive different slots.
    pub(super) fn binding_var(
        &mut self,
        binding: mojito_types::origin::OwnerId,
        name: &str,
    ) -> VarId {
        if let Some(var) = self.owner_vars.get(&binding).copied() {
            return var;
        }
        // Function parameters and HIR-declared slots are already interned. An
        // owner first encountered through an explicit-but-unused capture still
        // needs to attach to that existing slot. Opaque binder syntax such as
        // tuple unpacking may retain the source spelling, however, so an
        // already-claimed candidate belongs to a different stable binding and
        // must receive a distinct slot.
        let candidate = self.var(name);
        let var = if self
            .owner_vars
            .iter()
            .any(|(owner, var)| *owner != binding && *var == candidate)
        {
            let runtime_name = format!("{name}{BINDING_SLOT_TAG}{}", binding.0);
            self.var(&runtime_name)
        } else {
            candidate
        };
        self.owner_vars.insert(binding, var);
        var
    }

    fn declare_binding_var(&mut self, binding: mojito_types::origin::OwnerId, name: &str) -> VarId {
        if let Some(var) = self.owner_vars.get(&binding).copied() {
            return var;
        }
        let runtime_name = if self.vars.iter().any(|candidate| candidate == name) {
            format!("{name}{BINDING_SLOT_TAG}{}", binding.0)
        } else {
            name.to_string()
        };
        let var = self.var(&runtime_name);
        self.owner_vars.insert(binding, var);
        var
    }

    /// The slot of `binding` when it is a local or parameter of the function
    /// being lowered; `None` for a module declaration, which has no slot
    /// here.
    fn local_binding_var(
        &mut self,
        binding: mojito_types::origin::OwnerId,
        name: &str,
    ) -> Option<VarId> {
        if let Some(var) = self.owner_vars.get(&binding).copied() {
            return Some(var);
        }
        self.vars
            .iter()
            .take(self.f.n_params)
            .any(|candidate| candidate == name)
            .then(|| self.binding_var(binding, name))
    }

    /// The root place of slot `var`, through the loan it aliases if any.
    fn var_place(&self, var: VarId) -> MirPlace {
        self.aliases.get(&var).map_or_else(
            || MirPlace::root(var, self.var_types.get(&var).cloned()),
            |loan| {
                let mut place = loan.place.clone();
                place.through = Some(var);
                place
            },
        )
    }

    fn binding_place(&mut self, binding: mojito_types::origin::OwnerId, name: &str) -> MirPlace {
        let var = self.binding_var(binding, name);
        self.var_place(var)
    }

    /// A captured binding's place. A slot that no body expression typed —
    /// a scalar value parameter read only by a nested function — takes the
    /// checked capture's storage type.
    fn capture_place(&mut self, capture: &NestedCapture) -> MirPlace {
        let mut place = self.binding_place(capture.binding, &capture.name);
        if place.root_ty.is_none() && place.through.is_none() {
            place.root_ty = Some(capture.ty.clone());
            place.ty = Some(capture.ty.clone());
            self.var_types.insert(place.root, capture.ty.clone());
        }
        // A run-time alias (a loop's reference target) holds a handle: the
        // capture is the referent the handle names.
        if place.through.is_none()
            && self.runtime_aliases.contains(&place.root)
            && let Some(TyKind::Ref(reference)) = place.root_ty.as_ref().map(Ty::kind)
        {
            place.ty = Some(reference.referent.clone());
            place.through = Some(place.root);
        }
        place
    }

    /// The instructions binding each capture slot of a body taking its
    /// closure's `storage` to a reference to the field keeping it: a
    /// reference field's stored handle, read out of a borrow of the field's
    /// slot, else a handle to the owned field.
    fn capture_storage_prologue(&mut self, storage: &CaptureStorage) -> Vec<MirOp> {
        let outer = std::mem::take(&mut self.f.body);
        for CaptureField {
            slot,
            field,
            ty: field_ty,
            mutable,
            reference,
        } in &storage.fields
        {
            let reference_ty: Ty = match field_ty.kind() {
                TyKind::Ref(_) if *reference => field_ty.clone(),
                _ => TyKind::Ref(mojito_types::origin::RefTy {
                    referent: field_ty.clone(),
                    origin: mojito_types::origin::Origin::Untracked { mutable: *mutable },
                    mutability: if *mutable {
                        mojito_types::origin::Mutability::Mutable
                    } else {
                        mojito_types::origin::Mutability::Immutable
                    },
                    address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
                })
                .into(),
            };
            let mut place = MirPlace::root(storage.slot, Some(storage.ty.clone()));
            place.project(Proj::Field(field.clone()), field_ty.clone());
            let dest = if *reference && matches!(field_ty.kind(), TyKind::Ref(_)) {
                self.load_field_handle(storage.location.clone(), place)
            } else {
                let borrow = self.fresh_typed(
                    storage.location.clone(),
                    Some(storage.slot),
                    reference_ty.clone(),
                );
                self.emit(MirInstr::MakeRef {
                    dest: borrow,
                    place,
                });
                borrow
            };
            self.var_types.insert(*slot, reference_ty.clone());
            self.bind_reference(*slot);
            self.emit(MirInstr::DefVar {
                var: *slot,
                src: dest,
                binding_ty: Some(reference_ty),
                in_place: false,
            });
        }
        std::mem::replace(&mut self.f.body, outer).instrs
    }

    /// The place a parameter constant `expression` is read from where a
    /// place is needed ([`CheckedOp::ParamConstant`]): the slot a borrow
    /// holds it in, else, for a module constant (a method's receiver), a
    /// hidden slot of its own under the constant's binding. `None` for a
    /// constant with neither, which is a value only.
    fn param_constant_place(&mut self, expression: Node<'a>) -> Option<MirPlace> {
        if let Some(place) = self.materialized_parameter_place(expression) {
            return Some(place);
        }
        let value = expression.recorded_value()?;
        let owner = expression.checked.binding?;
        let value = self.param_value_register(expression, value);
        self.materialize_borrow_slot(expression, owner, value, false)
            .1
    }

    /// The place name `expression` roots, spelled `name` at runtime: its
    /// node's binding's slot, else the slot of that spelling.
    fn name_place_root(&mut self, name: &str, expression: Node<'a>) -> MirPlace {
        if let Some(place) = self.materialized_parameter_place(expression) {
            return place;
        }
        let node = expression.checked;
        let binding = node.binding;
        let checked_var = binding.map(|owner| self.binding_var(owner, name));
        let var = checked_var.unwrap_or_else(|| self.var(name));
        debug_assert!(
            self.slots.get(&node.id).is_none_or(|slot| *slot == var),
            "HIR's slot for a name is its binding's"
        );
        let mut place = self.var_place(var);
        if place.root_ty.is_none() {
            // HIR's place for a name, whose type the place fact is, exists
            // only where the check bound the name.
            let ty = node
                .binding
                .and_then(|_| node.place_ty.clone())
                .or_else(|| node.ty.clone());
            place.root_ty.clone_from(&ty);
            place.ty.clone_from(&ty);
            if let Some(ty) = ty {
                self.var_types.insert(place.root, ty);
            }
        }
        place
    }

    /// Flatten one or more argument expressions to their result registers.
    fn args(&mut self, args: &[Node<'a>]) -> Vec<Reg> {
        args.iter().map(|&a| self.expr(a)).collect()
    }

    /// The local display bindings of this function the expression of node
    /// `node` reads by name, in declaration order, with the ones those
    /// displays read in turn. Such a binding has no runtime form here.
    fn displays_read(&self, node: CheckedNodeId) -> Vec<DisplayBinding<'a>> {
        if self.displays.is_empty() {
            return Vec::new();
        }
        let mut read = bindings_read(self.checked, node);
        let mut found = Vec::new();
        for display in self.displays.iter().rev() {
            if read.contains(&display.owner) {
                read.extend(bindings_read(self.checked, display.value.id()));
                found.push(display.clone());
            }
        }
        found.reverse();
        found
    }

    /// Lower a compile-time `expression` of this function's body that reads
    /// a local display binding, or that the check compiled to a parameter
    /// expression that applies a function ([`Self::comptime_application`]),
    /// with the parameter expression it denotes.
    /// An `Int` or a `Bool` (`L[0]`, `len(L) + 1`) is the expression the
    /// check compiled, which the elaborator evaluates per instance. Any
    /// other value (`(L[0], L[1])`) is computed here, where it crosses to
    /// runtime, from the displays built in place, and denotes no parameter
    /// expression. `None` for an expression that reads no display.
    fn display_read(&mut self, expression: Node<'a>) -> Option<(Reg, Option<ParamExpr>)> {
        let node = expression.id();
        let displays = self.displays_read(node);
        // An expression the check lifted denotes its application, which the
        // elaborator evaluates per instance.
        if let Some(application) = self.comptime_application(expression) {
            let value = self.param_value_register(expression, application.clone());
            return Some((value, Some(application)));
        }
        if displays.is_empty() {
            return None;
        }
        if !expression
            .ty()
            .is_some_and(|ty| ty.is_int() || ty.is_bool() || ty.kind().is_int_literal())
        {
            for display in &displays {
                self.build_display(display);
            }
            return Some((self.expr(expression), None));
        }
        self.emit(MirInstr::Unsupported(
            "a compile-time read of a display the check compiled no expression for".to_string(),
        ));
        Some((self.fresh(expression.location(), None), None))
    }

    /// The parameter expression the check compiled `expression` to: the
    /// application of the function [`ComptimeThunks::request_applications`]
    /// lifts for it, or an expression that applies one (`lt(4, h(n))`).
    /// `None` inside that function, which computes the expression.
    fn comptime_application(&self, expression: Node<'a>) -> Option<ParamExpr> {
        self.applied(expression.lifted_application())
    }

    /// The lifted `application`, unless it applies the function being
    /// lowered.
    fn applied(&self, application: Option<&ParamExpr>) -> Option<ParamExpr> {
        application
            .filter(|application| {
                !matches!(application.kind(),
                    mojito_types::param_expr::ParamKind::Apply { function, .. }
                        if *function == self.comptime_thunks.owner)
            })
            .cloned()
    }

    /// Build a local display binding into its slot, for the crossing that
    /// reads it next.
    fn build_display(&mut self, binding: &DisplayBinding<'a>) {
        self.with_statement_loans(|this| {
            let built = this.expr(binding.value);
            this.bind_comptime_value(&binding.name, binding.value, Some(binding.owner), built);
        });
    }

    /// The runtime value of a local display binding crossing whole
    /// (`materialize[L]()`): the display built where it crosses, after the
    /// displays it reads.
    fn crossing_display(&mut self, binding: &DisplayBinding<'a>) -> Reg {
        for read in self.displays_read(binding.value.id()) {
            self.build_display(&read);
        }
        self.with_statement_loans(|this| this.expr(binding.value))
    }

    /// The local display binding `expression` names.
    fn named_display(&self, expression: Node<'a>) -> Option<DisplayBinding<'a>> {
        expression
            .is_name()
            .then(|| expression.owner())
            .flatten()
            .and_then(|owner| self.display(owner))
            .cloned()
    }

    /// The display binding in scope `owner` is, if it is one.
    fn display(&self, owner: mojito_types::origin::OwnerId) -> Option<&DisplayBinding<'a>> {
        self.displays.iter().find(|display| display.owner == owner)
    }

    /// Node `id` over the enclosing value binders, through the shared typed
    /// builder: names resolve here, operator semantics and canonical form
    /// are [`ParamContext`]'s. A lifted expression's constant, under its
    /// consumer's uses, is its expression, carrying the application.
    fn value_binder_node(&self, id: mojito_checked::checked::CheckedNodeId) -> Option<ParamExpr> {
        match self
            .checked
            .expression(self.checked.core(id))
            .map(|node| &node.op)
        {
            Some(CheckedOp::ParamConstant {
                value,
                lifted: Some(operand),
                ..
            }) => self.binder_value(*operand, Some(value)),
            _ => self.binder_value(id, None),
        }
    }

    /// [`Self::value_binder_node`] of the expression handle `node`.
    fn node_binder_value(&self, node: Node<'a>) -> Option<ParamExpr> {
        self.value_binder_node(node.id())
    }

    /// [`Self::value_binder_node`] of node `id`, which the check lifted as
    /// `lifted` when it is set.
    fn binder_value(
        &self,
        id: mojito_checked::checked::CheckedNodeId,
        lifted: Option<&ParamExpr>,
    ) -> Option<ParamExpr> {
        // A literal's materialization denotes the literal's value.
        let node = self.checked.expression(self.checked.core(id))?;
        // A compile-time query the checker recorded (`Self.Ts.length`, a
        // `comptime for` index) is its parameter expression.
        if let CheckedOp::ParamConstant { value, .. } = &node.op {
            return Some(value.clone());
        }
        if let Some(value) = self.applied(lifted) {
            return Some(value);
        }
        let context = ParamContext::detached();
        match &node.op {
            CheckedOp::Int(value) => context
                .constant(mojito_types::ct::CtValue::IntLiteral(value.clone()))
                .ok(),
            // A binder, or a local `comptime` binding of an expression over
            // them, which a lifted thunk's binders carry.
            CheckedOp::Identifier(name, _) => self
                .enclosing_binders
                .value(&self.spelling(node, name), false)
                .or_else(|| {
                    node.binding.and_then(|owner| {
                        self.enclosing_binders
                            .comptime_value(owner)
                            .or_else(|| self.comptime_thunks.bound_value(owner))
                    })
                }),
            CheckedOp::Member { object, field, .. }
                if self.checked.expression(*object).is_some_and(|object| {
                    matches!(&object.op, CheckedOp::Identifier(name, _)
                        if self.spelling(object, name) == "Self")
                }) =>
            {
                self.enclosing_binders.value(field, true)
            }
            CheckedOp::Prefix(PrefixOp::Neg, value, ..) => {
                context.neg(&self.value_binder_operand(*value)?).ok()
            }
            CheckedOp::Infix(
                op @ (InfixOp::Add
                | InfixOp::Sub
                | InfixOp::Mul
                | InfixOp::FloorDiv
                | InfixOp::Mod
                | InfixOp::Pow
                | InfixOp::Shl),
                left,
                right,
                ..,
            ) => context
                .infix(
                    *op,
                    &self.value_binder_operand(*left)?,
                    &self.value_binder_operand(*right)?,
                )
                .ok(),
            _ => None,
        }
    }

    /// [`Self::value_binder_node`] of an operator's operand, after the
    /// conversion the checker recorded on it: a `SIMDLength` converted to
    /// a vector beside a scalar is its lane count (`2 * w`).
    fn value_binder_operand(
        &self,
        id: mojito_checked::checked::CheckedNodeId,
    ) -> Option<ParamExpr> {
        let value = self.value_binder_node(id)?;
        let id = self.checked.unlifted(id);
        let expression = self.checked.expression(self.checked.core(id))?;
        let converts = expression
            .ty
            .as_ref()
            .is_some_and(mojito_types::types::is_simd_length)
            && self.checked.expression(id).is_some_and(|node| {
                matches!(
                    &node.op,
                    CheckedOp::Implicit {
                        op: mojito_checked::checked::ImplicitOp::Construct(conversion),
                        ..
                    } if conversion.ty.is_simd()
                )
            });
        if !converts {
            return Some(value);
        }
        mojito_types::types::simd_length_image(&ParamContext::detached(), &value).ok()
    }

    /// The compile-time arguments of `call`, each named by the declared
    /// parameter the check bound it to
    /// ([`mojito_checked::checked::CheckedParameter::declaration`]). A
    /// call's compile-time argument has no run-time form: the call's
    /// instantiated arguments carry it, as `kgen.call`'s callee attribute
    /// carries every parameter, and a pack element's construction carries
    /// its index's expression.
    fn param_arg_regs(call: Node<'a>) -> Vec<MirParamArg> {
        call.parameters()
            .iter()
            .flat_map(|parameter| {
                parameter.arguments.iter().map(|_| MirParamArg {
                    name: parameter.declaration.clone(),
                    value: None,
                    expr: None,
                })
            })
            .collect()
    }

    /// The register of a symbolic `DType` slot (`v.dtype`) as upstream's
    /// `kgen.param.constant` of the slot: a binder read, a `DType`
    /// constant, or a parameter constant the elaborator answers. `None` for
    /// any other shape.
    fn dtype_slot_register(&mut self, expr: &ParamExpr, site: &SourceSpan) -> Option<Reg> {
        if let mojito_types::param_expr::ParamKind::DeclRef(_) = expr.kind() {
            return self.enclosing_value_binder_read(expr, site);
        }
        if let mojito_types::param_expr::ParamKind::Constant(value) = expr.kind()
            && let Some(dtype) = mojito_types::types::dtype_of_value(value)
        {
            let dest = self.fresh_typed(site.clone(), None, Ty::dtype());
            self.emit(MirInstr::Const {
                dest,
                k: Const::Value(mojito_types::types::dtype_value(dtype)),
            });
            return Some(dest);
        }
        // An element or the length of a local display binding, and the lane
        // count of a `SIMDLength`, are parameter constants the elaborator
        // answers.
        let answered = matches!(
            expr.kind(),
            mojito_types::param_expr::ParamKind::ListGet { .. }
                | mojito_types::param_expr::ParamKind::Apply { .. }
        ) || mojito_types::types::simd_length_of_image(expr).is_some();
        let ty = expr.meta().as_value().filter(|_| answered)?;
        let dest = self.fresh_typed(site.clone(), None, ty.clone());
        self.emit(MirInstr::Const {
            dest,
            k: Const::Param(expr.clone()),
        });
        Some(dest)
    }

    /// A read of the enclosing value binder `expr` names, callable or not,
    /// when it is exactly such a reference: upstream's `kgen.param.constant`
    /// of the binder.
    fn enclosing_value_binder_read(&mut self, expr: &ParamExpr, site: &SourceSpan) -> Option<Reg> {
        let mojito_types::param_expr::ParamKind::DeclRef(reference) = expr.kind() else {
            return None;
        };
        let ty = self
            .enclosing_binders
            .values
            .iter()
            .rfind(|(binder, _)| binder == reference)
            .map(|(_, ty)| ty.clone())
            .or_else(|| self.enclosing_binders.callable_binder(reference))?;
        Some(self.param_value_register_at(site.clone(), Some(ty), expr.clone()))
    }

    /// Intern a fresh synthetic variable (a `$`-prefixed name never produced by
    /// the parser), used to hold a conditional expression's memory-only
    /// result.
    fn fresh_var(&mut self) -> VarId {
        let id = self.vars.len();
        self.vars.push(format!("$sc{id}"));
        id as VarId
    }
}

/// A nested `def` lifted to a top-level function: the mangled name it becomes and
/// the enclosing locals it captures. A statement-declared body takes its
/// closure's storage ([`Self::storage`]); a lambda's takes its captures as
/// leading reference parameters, its closure value's environment.
#[derive(Clone)]
struct NestedInfo {
    binding: mojito_types::origin::OwnerId,
    source_name: String,
    /// The lifted body every call and closure names: its storage's method
    /// when it has storage ([`ClosureStorage::method`]), else the generator
    /// nested in its enclosing declaration.
    mangled: String,
    /// True when this declaration belongs to the function currently being
    /// lowered, so its statement builds the storage or slot later uses
    /// read. An inherited entry is reached through a capture of it, as its
    /// declaration's slot lives in an outer frame.
    materialized_here: bool,
    /// True when the declaration has no storage and a sibling captures
    /// it: its statement stores its closure in a slot of its own, which
    /// the sibling's capture names.
    slotted: bool,
    /// The storage struct a capture-list `def` declared by a statement
    /// builds in its slot, as upstream's `ClosureEmitter::emitClosure`
    /// builds `fn::__storage`: the lifted body is its method, taking it as
    /// its `read` `self`, as upstream's `liftClosureIntoMethod` makes it,
    /// and reads each capture through a reference to the field keeping
    /// it. A call by name, or through a sibling capturing it, calls the
    /// method on the storage, and a first-class use makes a closure
    /// capturing it by reference.
    storage: Option<ClosureStorage>,
    /// Captured enclosing-local names, in a deterministic (sorted) order shared by
    /// the lifted function's parameter list and every rewritten call site.
    captures: Vec<NestedCapture>,
    /// The checker's exact type for the nested `def`'s value, used to type
    /// its slot and closure-value registers: its storage struct when it
    /// has one. `None` only on unchecked paths.
    callable_ty: Option<Ty>,
    /// The closure's function type, whose signature a call binds: the
    /// closure trait its storage conforms to
    /// (`CheckedClosureStorage::contract`), else `callable_ty`.
    contract: Option<Ty>,
}

/// The `__storage` struct of a capture-list closure: one field per
/// capture, in capture order, an owned value for a `var` or moved capture
/// and a `ref` for a reference capture, whose referent a captured
/// sibling's storage is when it has one.
#[derive(Clone)]
struct ClosureStorage {
    /// The struct's own `Self` type, `Struct(<lifted>$__storage, binders ++
    /// origins)` with the name the check gave it
    /// (`CheckedClosureStorage::name`): each enclosing binder, then each
    /// origin parameter a reference field refers through, as itself. Its
    /// members take it.
    ty: Ty,
    /// The closure's value at its declaration: `ty` with each origin
    /// parameter applied to the origin it captures
    /// (`CheckedClosureStorage::origin_arguments`), as upstream's
    /// `emitClosureInstance` applies the promoted origins.
    instance_ty: Ty,
    fields: Vec<(String, Ty)>,
    /// The struct's declared list, `ty`'s arguments: the enclosing binders
    /// the closure names, in its fields, its signature, or its body, as the
    /// check collected them (`CheckedClosureUses::binders`), which
    /// `own_storage_binders` (`mir/nested.rs`) declares as its own once its
    /// members are lowered, then the origin parameter each reference field
    /// refers through, already its own.
    param_decls: Vec<ParamDecl>,
    /// `param_decls` declared as the struct's own
    /// (`CheckedClosureUses::parameters`).
    parameters: Vec<ParamDecl>,
    /// The body as the struct's `read`-self method
    /// ([`mojito_symbol::symbol::closure_method_name`]), as upstream's
    /// `liftClosureIntoMethod` makes every closure body.
    method: String,
    /// The declaration the check made: whether a call writes it, its
    /// copyability, and its passability (a call passes a register-passable
    /// storage by value, else by address).
    declared: mojito_checked::checked::CheckedClosureStorage,
}

/// The frame slots a lifted nested body binds its captures to: each
/// capture's checked binding and the slot spelling it, a leading reference
/// parameter of a lambda's body, or a local of a body taking its
/// closure's storage ([`CaptureStorage`]).
#[derive(Default)]
struct CaptureSlots {
    owners: Vec<(mojito_types::origin::OwnerId, VarId)>,
    storage: Option<CaptureStorage>,
}

/// The storage parameter of a lifted body: the frame's last slots, one per
/// capture, each hold a reference to the storage's field keeping it, made
/// at the head of the body, as upstream's `liftClosureIntoMethod` rewires
/// a capture's uses to a `RefStructGEROp` of `self` (and a `RefLoadOp` of
/// a reference capture's stored reference).
struct CaptureStorage {
    /// The storage parameter's slot.
    slot: VarId,
    ty: Ty,
    fields: Vec<CaptureField>,
    location: SourceSpan,
}

/// The field of a [`CaptureStorage`] keeping one capture.
struct CaptureField {
    /// The capture's slot.
    slot: VarId,
    field: String,
    ty: Ty,
    /// Whether a write through the capture may reach an owned field.
    mutable: bool,
    /// Whether the field is declared a reference field
    /// ([`mojito_checked::checked::CheckedStorageField::reference`]), whose
    /// stored handle the capture's slot binds.
    reference: bool,
}

/// [`lower_cfg`] with a nested-`def` registry in scope: a call of a registered
/// nested `def` by name is a direct call of its lifted function (its storage
/// or captures prepended), and a first-class use of it makes its closure.
/// `declared` types the slots the frame's declaration binds before its body
/// runs (parameters, value parameters, a named result); every other slot is
/// typed by the op that declares it as the body lowers. `error` is a
/// raising function's error type, which types the error slot
/// ([`MirFunction::error_slot`]) its raises leave through. The body stays
/// structured, as upstream's generators hold it in `hlcf`: each region, the
/// body included, is one block, which `verify` requires.
#[allow(clippy::too_many_arguments)]
fn lower_cfg_nested(
    cfg: &Cfg,
    declared: HashMap<VarId, Ty>,
    nested: &HashMap<mojito_types::origin::OwnerId, NestedInfo>,
    overloads: &std::sync::Arc<mojito_checked::package::ProgramOverloads>,
    returns_reference: bool,
    reference_parameters: &[bool],
    handle_binders: &[Option<mojito_types::origin::Mutability>],
    owned_parameters: &[bool],
    captures: &CaptureSlots,
    enclosing_binders: &EnclosingBinders,
    comptime_thunks: &mut ComptimeThunks,
    error: Option<Ty>,
    thunk_result: Option<Ty>,
) -> MirFunction {
    let mut mir = MirFunction {
        body: MirBlock::default(),
        n_regs: 0,
        n_vars: cfg.vars.len(),
        var_names: cfg.vars.clone(),
        // A body's capture locals follow its parameters and value
        // parameters.
        n_params: cfg.n_params
            - captures
                .storage
                .as_ref()
                .map_or(0, |storage| storage.fields.len()),
        entry_regs: Vec::new(),
        ref_bindings: BTreeSet::new(),
        var_tys: HashMap::new(),
        error_slot: None,
        spans: SpanTable::default(),
        reg_types: HashMap::new(),
        removed_params: Vec::new(),
        callee_removed_params: Vec::new(),
        callee_removed_args: Vec::new(),
        removed_args: Vec::new(),
        lowered_calls: Vec::new(),
        fresh_splices: Vec::new(),
    };

    {
        let mut fl = Flatten {
            f: &mut mir,
            thunk_result,
            next_reg: 0,
            vars: cfg.vars.clone(),
            var_types: declared,
            owner_vars: captures
                .owners
                .iter()
                .copied()
                .chain(cfg.aliases.iter().map(|(binding, slot)| (*binding, *slot)))
                .collect(),
            nested: nested.clone(),
            enclosing_binders: enclosing_binders.clone(),
            comptime_thunks: std::mem::take(comptime_thunks),
            parameter_reads: enclosing_binders.loop_bindings.iter().cloned().collect(),
            overloads: std::sync::Arc::clone(overloads),
            checked: &cfg.checked,
            cfg,
            next_label: cfg.labels,
            displays: Vec::new(),
            slots: cfg.slots.clone(),
            aliases: HashMap::new(),
            iteration_sources: HashMap::new(),
            raise_conversions: HashMap::new(),
            runtime_aliases: reference_parameters
                .iter()
                .take(cfg.n_params)
                .enumerate()
                .filter_map(|(slot, reference)| reference.then_some(slot as VarId))
                .collect(),
            read_parameters: reference_parameters
                .iter()
                .zip(owned_parameters)
                .take(cfg.n_params)
                .enumerate()
                .filter_map(|(slot, (reference, owned))| {
                    (!reference && !owned).then_some(slot as VarId)
                })
                .collect(),
            handle_binders: handle_binders
                .iter()
                .take(cfg.n_params)
                .enumerate()
                .filter_map(|(slot, mutability)| {
                    mutability
                        .clone()
                        .map(|mutability| (slot as VarId, mutability))
                })
                .collect(),
            aggregate_loans: HashMap::new(),
            conversion_view_loans: HashMap::new(),
            rebound_operands: Vec::new(),
            pending_argument_anchors: Vec::new(),
            emitted_call_invalidations: HashSet::new(),
            emitted_call_sites: HashSet::new(),
            pending_write_backs: Vec::new(),
            call_setups: Vec::new(),
            call_result_slots: HashMap::new(),
            setup_reference: None,
            argument_depth: 0,
            allow_argument_anchors: false,
            operand_bindings: HashMap::new(),
            transfer_domain_loans: HashMap::new(),
            returns_reference,
            walrus_yield: None,
            walrus_destinations: HashMap::new(),
            next_try: 0,
            raise_target: None,
            loc: None,
        };
        fl.comptime_thunks.enter_scope(&fl.enclosing_binders);
        if let Some(ty) = error {
            let slot = fl.var("$error");
            fl.var_types.insert(slot, ty);
            fl.f.error_slot = Some(ErrorSlot::Var(slot));
        }
        let prologue = captures
            .storage
            .as_ref()
            .map_or_default(|storage| fl.capture_storage_prologue(storage));
        fl.f.body = fl.hir_region(&cfg.root);
        fl.f.body.instrs.splice(0..0, prologue);
        fl.f.n_regs = fl.next_reg;
        // The MIR flattener may intern additional locals beyond the HIR's set
        // (conditional-result / iterator temporaries), so take the final interner.
        fl.f.n_vars = fl.vars.len();
        fl.f.var_names.clone_from(&fl.vars);
        fl.f.var_tys.clone_from(&fl.var_types);
        *comptime_thunks = std::mem::take(&mut fl.comptime_thunks);
    } // `fl` (the &mut borrow of `mir`) ends here

    mir
}

/// `*args` is inserted among regular incoming arguments before the collector is
/// materialized, so only preceding non-`out` regular parameters determine its
/// insertion point.
#[allow(
    clippy::single_option_map,
    reason = "all 14 call sites thread Option<usize> through unchanged"
)]
fn runtime_variadic_index<P: DeclaredParam>(params: &[P], marker: Option<usize>) -> Option<usize> {
    marker.map(|index| {
        params[..index]
            .iter()
            .filter(|parameter| {
                parameter.kind() == ParamKind::Regular
                    && !matches!(parameter.convention(), Some(ArgConvention::Out))
            })
            .count()
    })
}

/// Translate a declaration-side parameter type into the type of the single
/// runtime slot visible in the function body. Variadic element types are ABI
/// descriptors: the call matcher uses them per supplied argument, then binds a
/// single aggregate in the callee
/// ([`mojito_types::types::variadic_collector_type`] for a positional one,
/// the owning `StringDict` for a keyword one).
fn body_parameter_ty<P: DeclaredParam>(
    parameter: &P,
    ty: Ty,
    collectors: mojito_types::types::CollectorDecls<'_>,
) -> Ty {
    match (parameter.kind(), ty.kind()) {
        (ParamKind::Variadic, _) => {
            mojito_types::types::variadic_collector_type(collectors, ty, parameter.convention())
        }
        (ParamKind::KwVariadic, _) => TyKind::Struct(
            SymbolRef::from(LangItem::StringDict),
            vec![mojito_types::types::TyArg::Ty(ty)],
        )
        .into(),
        _ => ty,
    }
}

/// The declared list of the generic callable `callable`, or of the one a
/// reference to it (a captured callable) refers to.
fn generic_callable_param_decls(callable: &Ty) -> Vec<ParamDecl> {
    match callable.kind() {
        TyKind::GenericFunc(generic) => generic.decls.clone(),
        TyKind::Param {
            callable_bound: Some(bound),
            ..
        } => generic_callable_param_decls(bound),
        TyKind::Ref(reference) => generic_callable_param_decls(&reference.referent),
        _ => Vec::new(),
    }
}

#[derive(Clone, PartialEq, Eq)]
struct NestedCapture {
    name: String,
    binding: mojito_types::origin::OwnerId,
    ty: Ty,
    kind: mojito_ast::ast::CaptureKind,
    /// The captured binding is a `ref` declaration
    /// ([`mojito_checked::checked::CheckedCapture::binds_reference`]).
    binds_reference: bool,
}

/// The runtime spelling of name node `node`: the slot HIR resolved it to,
/// else `None`, for a name spelled as written or a node that is not a name.
fn name_spelling(
    slots: &HashMap<mojito_checked::checked::CheckedNodeId, VarId>,
    vars: &[String],
    node: &mojito_checked::checked::CheckedExpr,
) -> Option<String> {
    slots
        .get(&node.id)
        .and_then(|slot| vars.get(*slot as usize).cloned())
}

/// Whether some raise in the lowered body `block`, at any depth, names the
/// `try` labeled `label`.
fn raises_to(block: &MirBlock, label: TryLabel) -> bool {
    matches!(block.term, MirTerm::TryRaise { label: found, .. } if found == label)
        || block
            .instrs
            .iter()
            .flat_map(|op| instruction_regions(op))
            .any(|region| raises_to(region, label))
}

/// Fill remaining register types by copying facts already present in the
/// instruction stream: operand register types, typed places, inline element
/// types, slot types, and declaration returns. This pass never re-implements
/// checker inference — a register whose type cannot be copied from an existing
/// fact is reported as an invariant error. Synthetic loan/consumption markers
/// are typed `TyKind::None`. Reference-handle permission follows the place root: a
/// capability root is forwarded (and projections cannot recover stronger
/// permission), while borrowing ordinary storage adds an outer reference layer
/// even when the stored value is itself a reference. Handle loan bookkeeping
/// lives in `EstablishLoans`/`through` metadata, not in the synthetic register
/// origin.
#[allow(clippy::too_many_lines, reason = "TODO: split this pass")]
fn close_register_types(
    name: &str,
    f: &mut MirFunction,
    declarations: &MirDeclarations,
    invariant_errors: &mut Vec<String>,
) {
    fn deref(ty: Ty) -> Ty {
        match ty.kind() {
            TyKind::Ref(reference) => reference.referent.clone(),
            _ => ty,
        }
    }
    fn declared_return(declarations: &MirDeclarations, callee: &str) -> Option<Ty> {
        declarations
            .function(callee)
            .map(|declaration| declaration.ret_ty.clone())
    }
    fn struct_field(declarations: &MirDeclarations, base: &Ty, field: &str) -> Option<Ty> {
        let (name, _) = base.kind().as_non_simd_struct()?;
        declarations
            .structure(name)?
            .fields
            .iter()
            .find(|(candidate, _)| candidate == field)
            .map(|(_, ty)| ty.clone())
    }
    /// The type of an `if`'s or `comptime if`'s `index`th result: its
    /// yielded register's in the first arm that yields one typed, the arms
    /// taken in order and an elif's condition never among them.
    fn yielded_type<'a>(
        mut arms: impl Iterator<Item = &'a MirBlock>,
        index: usize,
        reg_types: &HashMap<u32, Ty>,
    ) -> Option<Ty> {
        arms.find_map(|arm| match &arm.term {
            MirTerm::Yield(values) | MirTerm::ComptimeYield(values) => values
                .get(index)
                .and_then(|value| reg_types.get(&value.0))
                .cloned(),
            _ => None,
        })
    }
    /// `const_ints` holds the compile-time integer registers seen so far,
    /// so a tuple index through a constant register can copy the selected
    /// element type.
    ///
    /// `ref_bindings` are the function's `ref` bindings: a read derefs only
    /// a place that holds a reference by declaration
    /// ([`place_holds_reference`]), never a reference value.
    fn close_blocks(
        block: &MirBlock,
        reg_types: &mut HashMap<u32, Ty>,
        var_tys: &mut HashMap<VarId, Ty>,
        declarations: &MirDeclarations,
        ref_bindings: &BTreeSet<VarId>,
        const_ints: &mut HashMap<u32, i64>,
    ) -> bool {
        let mut changed = false;
        let record = |reg_types: &mut HashMap<u32, Ty>, reg: &Reg, ty: Option<Ty>| {
            if let Some(ty) = ty
                && !reg_types.contains_key(&reg.0)
            {
                reg_types.insert(reg.0, ty);
                true
            } else {
                false
            }
        };
        for instr in &block.instrs {
            let derived: Option<(&Reg, Option<Ty>)> = match &**instr {
                MirInstr::Const { dest, k } => {
                    let ty = match k {
                        Const::Int(value) => {
                            const_ints.insert(dest.0, *value);
                            Some(Ty::int())
                        }
                        Const::Float(_) => Some(Ty::float64()),
                        Const::IntLiteral(value) => Some(Ty::int_literal_of(value)),
                        Const::FloatLiteral(value) => Some(Ty::float_literal_of(value)),
                        Const::Bool(_) => Some(Ty::bool()),
                        Const::Str(text) => Some(Ty::string_literal_of(text)),
                        Const::None => Some(Ty::none()),
                        Const::Dtype(_) => Some(Ty::kgen_dtype()),
                        // A callable constant's type needs the checked
                        // expression; report rather than reconstruct.
                        Const::Function(_) | Const::FunctionInstance { .. } => None,
                        Const::Param(value) => value.meta().as_value().cloned(),
                        Const::Value(value) => mojito_types::param_expr::MetaTy::of_value(value)
                            .as_value()
                            .cloned(),
                        // Typed by its register, as `UninitMemAttr` is.
                        Const::UninitMem => None,
                    };
                    Some((dest, ty))
                }
                MirInstr::MaterializeLiteral { dest, target, .. } => {
                    Some((dest, Some(target.clone())))
                }
                MirInstr::UseVar { dest, var, .. } => Some((
                    dest,
                    var_tys.get(var).cloned().map(|ty| {
                        if ref_bindings.contains(var) {
                            deref(ty)
                        } else {
                            ty
                        }
                    }),
                )),
                MirInstr::DefVar {
                    var,
                    src,
                    binding_ty,
                    ..
                } => {
                    // A synthetic binding (iterator, short-circuit carrier)
                    // has no checked binding type; its slot type is the
                    // initializing register's.
                    if !var_tys.contains_key(var)
                        && let Some(ty) = binding_ty
                            .clone()
                            .or_else(|| reg_types.get(&src.0).cloned())
                    {
                        var_tys.insert(*var, ty);
                        changed = true;
                    }
                    None
                }
                // A whole `ref` binding's slot reads its referent.
                MirInstr::LoadPlace { dest, place } => Some((
                    dest,
                    place.ty.clone().map(|ty| {
                        if place_holds_reference(place, ref_bindings.contains(&place.root)) {
                            deref(ty)
                        } else {
                            ty
                        }
                    }),
                )),
                MirInstr::MovePlace { dest, place } => Some((dest, place.ty.clone())),
                MirInstr::MakeRef { dest, place } => Some((
                    dest,
                    mir_place_handle_ty(place, ref_bindings.contains(&place.root), None),
                )),
                MirInstr::ReadRef { dest, reference } => Some((
                    dest,
                    reg_types
                        .get(&reference.0)
                        .cloned()
                        .map(|ty| match ty.kind() {
                            TyKind::Ref(reference) => reference.referent.clone(),
                            pointer if let Some((element, _)) = pointer.pointer_layout() => {
                                element.clone()
                            }
                            _ => ty,
                        }),
                )),
                MirInstr::CopyValue { dest, value, .. } => {
                    Some((dest, reg_types.get(&value.0).cloned()))
                }
                MirInstr::UnOp { op, dest, a, .. } => Some((
                    dest,
                    match op {
                        PrefixOp::Not => Some(Ty::bool()),
                        _ => reg_types.get(&a.0).cloned(),
                    },
                )),
                MirInstr::BinOp { op, dest, a, b, .. } => Some((
                    dest,
                    match op {
                        InfixOp::Eq
                        | InfixOp::Ne
                        | InfixOp::Lt
                        | InfixOp::Gt
                        | InfixOp::Le
                        | InfixOp::Ge
                        | InfixOp::And
                        | InfixOp::Or
                        | InfixOp::In
                        | InfixOp::NotIn
                        | InfixOp::Is
                        | InfixOp::IsNot => Some(Ty::bool()),
                        _ => reg_types.get(&a.0).or_else(|| reg_types.get(&b.0)).cloned(),
                    },
                )),
                MirInstr::GetField {
                    dest, base, field, ..
                } => Some((
                    dest,
                    reg_types
                        .get(&base.0)
                        .and_then(|base| struct_field(declarations, base, field)),
                )),
                MirInstr::Index {
                    dest, base, index, ..
                } => Some((
                    dest,
                    reg_types.get(&base.0).and_then(|base| match base.kind() {
                        pointer if let Some((element, _)) = pointer.pointer_layout() => {
                            Some(element.clone())
                        }
                        kind if let Some((dtype, _)) = kind.as_simd() => {
                            Some(Ty::simd(dtype, mojito_types::types::SimdWidth::Known(1)))
                        }
                        // A tuple element type needs the compile-time
                        // index the checker already validated.
                        TyKind::Tuple(elements) => const_ints
                            .get(&index.0)
                            .and_then(|value| usize::try_from(*value).ok())
                            .and_then(|value| elements.get(value).cloned())
                            .map(deref),
                        _ => None,
                    }),
                )),
                MirInstr::Call {
                    dest,
                    func: FuncRef(callee),
                    ..
                } => Some((dest, declared_return(declarations, callee))),
                MirInstr::MethodCall {
                    dest,
                    resolved: Some(callee),
                    ..
                } => Some((dest, declared_return(declarations, callee))),
                MirInstr::CallIndirect { dest, callee, .. } => Some((
                    dest,
                    reg_types
                        .get(&callee.0)
                        .and_then(mojito_types::types::callable_contract_ty)
                        .and_then(|ty| match ty.kind() {
                            TyKind::Func(func) => Some(func.ret.clone()),
                            _ => None,
                        }),
                )),
                MirInstr::MakeTuple {
                    dest,
                    element_types: Some(elements),
                    ..
                } => Some((dest, Some(TyKind::Tuple(elements.clone()).into()))),
                MirInstr::MakeTuple {
                    dest,
                    elems,
                    element_types: None,
                } => {
                    // A reference-carrying tuple has no inline element
                    // types; its shape is its element registers' types.
                    let elements: Option<Vec<Ty>> = elems
                        .iter()
                        .map(|element| reg_types.get(&element.0).cloned())
                        .collect();
                    Some((
                        dest,
                        elements.map(|elements| TyKind::Tuple(elements).into()),
                    ))
                }
                MirInstr::MakeVariant {
                    dest, alternatives, ..
                } => Some((dest, Some(TyKind::Variant(alternatives.clone()).into()))),
                MirInstr::MakeSimd {
                    dest, dtype, width, ..
                }
                | MirInstr::SimdCast {
                    dest, dtype, width, ..
                }
                | MirInstr::SimdBitcast {
                    dest, dtype, width, ..
                } => Some((
                    dest,
                    mojito_types::types::simd_ty_from_slots(dtype.clone(), width.clone()).ok(),
                )),
                // A shuffle keeps the source dtype at a known mask's
                // width; a template's result is its checked type.
                MirInstr::SimdShuffle {
                    dest, value, mask, ..
                } => {
                    let dtype = reg_types
                        .get(&value.0)
                        .and_then(|ty| ty.as_simd())
                        .map(|(dtype, _)| dtype);
                    Some((
                        dest,
                        dtype.zip(mask.known()).map(|(dtype, mask)| {
                            Ty::simd(
                                dtype,
                                mojito_types::types::SimdWidth::Known(mask.len() as i64),
                            )
                        }),
                    ))
                }
                // A lane read and a reduction give one lane of the
                // vector's dtype; an insert and a select keep the
                // vector's and the cases' type.
                MirInstr::SimdExtract { dest, value, .. }
                | MirInstr::SimdReduce { dest, value, .. } => Some((
                    dest,
                    reg_types.get(&value.0).and_then(|ty| match ty.kind() {
                        kind if let Some((dtype, _)) = kind.as_simd() => {
                            Some(Ty::simd(dtype, mojito_types::types::SimdWidth::Known(1)))
                        }
                        _ => None,
                    }),
                )),
                MirInstr::SimdInsert { dest, value, .. }
                | MirInstr::Select {
                    dest,
                    on_true: value,
                    ..
                }
                | MirInstr::SimdSelect {
                    dest,
                    on_true: value,
                    ..
                } => Some((dest, reg_types.get(&value.0).cloned())),
                MirInstr::VariantIs { dest, .. } => Some((dest, Some(Ty::bool()))),
                MirInstr::VariantTag { dest, .. } => Some((dest, Some(Ty::int()))),
                MirInstr::VariantCopy { dest, variant, .. } => {
                    Some((dest, reg_types.get(&variant.0).cloned()))
                }
                MirInstr::VariantGet {
                    dest,
                    variant,
                    index,
                }
                | MirInstr::VariantTake {
                    dest,
                    variant,
                    index,
                    ..
                } => Some((
                    dest,
                    reg_types.get(&variant.0).and_then(|ty| match ty.kind() {
                        TyKind::Variant(alternatives) => index
                            .known()
                            .and_then(|index| alternatives.get(index))
                            .cloned(),
                        _ => None,
                    }),
                )),
                MirInstr::EstablishLoans { marker, .. }
                | MirInstr::InvalidateInteriors { marker, .. } => Some((marker, Some(Ty::none()))),
                _ => None,
            };
            if let Some((dest, ty)) = derived {
                changed |= record(reg_types, dest, ty);
            }
            for region in instruction_regions(instr) {
                changed |= close_blocks(
                    region,
                    reg_types,
                    var_tys,
                    declarations,
                    ref_bindings,
                    const_ints,
                );
            }
            let results = match &**instr {
                MirInstr::If {
                    results,
                    then,
                    elifs,
                    orelse,
                    ..
                } => results
                    .iter()
                    .enumerate()
                    .map(|(index, result)| {
                        let arms = std::iter::once(&**then)
                            .chain(elifs.iter().map(|elif| &elif.then))
                            .chain(std::iter::once(&**orelse));
                        (result, yielded_type(arms, index, reg_types))
                    })
                    .collect(),
                MirInstr::ComptimeIf {
                    results,
                    arms,
                    orelse,
                    ..
                } => results
                    .iter()
                    .enumerate()
                    .map(|(index, result)| {
                        let arms = arms.iter().chain(std::iter::once(&**orelse));
                        (result, yielded_type(arms, index, reg_types))
                    })
                    .collect(),
                _ => Vec::new(),
            };
            for (result, ty) in results {
                changed |= record(reg_types, result, ty);
            }
        }

        changed
    }

    fn describe_defining_instr(block: &MirBlock, reg: u32, out: &mut Option<String>) {
        for instr in &block.instrs {
            let mut regs = Vec::new();
            verify::instruction_result_regs(instr, &mut regs);
            if regs.iter().any(|candidate| candidate.0 == reg) {
                let debug = format!("{instr:?}");
                *out = Some(debug.chars().take(80).collect());
                return;
            }
            for region in instruction_regions(instr) {
                describe_defining_instr(region, reg, out);
                if out.is_some() {
                    return;
                }
            }
        }
    }

    let mut reg_types = std::mem::take(&mut f.reg_types);
    let mut var_tys = std::mem::take(&mut f.var_tys);
    // Chains (a handle read of a fresh handle, a call through a just-typed
    // callable) settle in a few passes; the bound keeps lowering total.
    let mut const_ints = HashMap::new();
    for _ in 0..4 {
        if !close_blocks(
            &f.body,
            &mut reg_types,
            &mut var_tys,
            declarations,
            &f.ref_bindings,
            &mut const_ints,
        ) {
            break;
        }
    }
    for reg in 0..f.n_regs {
        if !reg_types.contains_key(&reg) {
            let mut producer = None;
            describe_defining_instr(&f.body, reg, &mut producer);
            invariant_errors.push(format!(
                "fn '{name}': register r{reg} has no checked type ({})",
                producer.as_deref().unwrap_or("no defining instruction")
            ));
        }
    }
    f.reg_types = reg_types;
    f.var_tys = var_tys;
}

/// Give each trait default wrapper's declaration its member's parameter
/// defaults, as upstream's wrapper takes its trait function's signature
/// (`getTraitFunctionSignature`): the member's declaration holds each
/// default once, for every conformer. An evaluated default is applied to
/// the wrapper's instantiation of the member, which its forwarding call
/// records, so the default's function binds its binders from the wrapper's.
fn adopt_member_defaults(
    checked: &CheckedProgram,
    declarations: &mut MirDeclarations,
    invariant_errors: &mut Vec<String>,
) {
    for (index, wrapper) in checked.default_wrappers().iter().enumerate() {
        match member_defaults(checked, declarations, wrapper, index) {
            Ok((defaults, required)) => {
                if let Some(declaration) = declarations
                    .functions
                    .iter_mut()
                    .find(|declaration| declaration.lowered_name == wrapper.lowered_name)
                {
                    declaration.defaults = defaults;
                    declaration.required = required;
                }
            }
            Err(error) => invariant_errors.push(format!(
                "trait default wrapper '{}' of member '{}': {error}",
                wrapper.lowered_name, wrapper.member
            )),
        }
    }
}

/// The defaults and required flags `wrapper` adopts from its member's
/// declaration, its trait's method over the same parameters. The member's
/// instantiation is its forwarding call node's callee application, the
/// call wrapper `index`'s first checked statement makes.
fn member_defaults(
    checked: &CheckedProgram,
    declarations: &MirDeclarations,
    wrapper: &mojito_checked::checked::CheckedDefaultWrapper,
    index: usize,
) -> Result<(Vec<Option<CheckedConst>>, Vec<bool>), String> {
    let own = declarations
        .function(&wrapper.lowered_name)
        .ok_or("its declaration was not lowered")?;
    let member = declarations
        .function(&wrapper.member)
        .ok_or("the member's declaration is not reached")?;
    if !member.has_receiver && !returns_out_self(&wrapper.member, member) {
        return Err("the member takes no receiver".into());
    }
    if member.param_names != own.param_names {
        return Err(format!(
            "parameters {:?} differ from the member's {:?}",
            own.param_names, member.param_names
        ));
    }
    let tables = checked.tables();
    let call = tables
        .wrapper_roots(index)
        .first()
        .and_then(|&root| tables.statement(root))
        .and_then(|statement| match statement.op {
            CheckedStmtOp::Return(Some(call)) | CheckedStmtOp::Expr(call) => {
                tables.expression(call)
            }
            _ => None,
        })
        .ok_or("its body is not one forwarding call")?;
    let instantiation = call
        .op
        .callee()
        .and_then(|callee| callee.instantiated_args.as_deref())
        .unwrap_or_default();
    // The trait's `_Self` is the wrapper's struct, whose `Self` its
    // receiver is.
    let trait_self = mojito_symbol::symbol::split_method_symbol(&wrapper.member)
        .map(|(trait_name, _)| TraitDeclaration::self_binder(trait_name));
    let wrapper_self = TyArg::Ty(self_receiver_ty(
        &wrapper.declaration,
        declarations
            .structure(&wrapper.declaration)
            .map_or(&[][..], |structure| &structure.param_decls),
    ));
    let defaults = member
        .defaults
        .iter()
        .map(|default| match default {
            Some(CheckedConst::Evaluate {
                function,
                arguments,
            }) if arguments.is_empty() => {
                let binders = declarations
                    .function(function)
                    .map_or_default(|thunk| thunk.application_view());
                let arguments = binders
                    .iter()
                    .map(|binder| {
                        if trait_self
                            .as_ref()
                            .is_some_and(|decl| decl.id() == binder.id())
                        {
                            return Ok(wrapper_self.clone());
                        }
                        member
                            .param_decls
                            .iter()
                            .position(|own| own.id() == binder.id())
                            .and_then(|position| instantiation.get(position))
                            .cloned()
                            .ok_or_else(|| {
                                format!(
                                    "the call binds no argument for `{}` of `{function}`",
                                    binder.name()
                                )
                            })
                    })
                    .collect::<Result<_, _>>()?;
                Ok(Some(CheckedConst::Evaluate {
                    function: function.clone(),
                    arguments,
                }))
            }
            default => Ok(default.clone()),
        })
        .collect::<Result<_, String>>()?;
    Ok((defaults, member.required.clone()))
}

/// The invariant construction state shared by every recursive level of a
/// collection comprehension. Only the clause cursor varies as the nested
/// control-flow tree is emitted.
struct ComprehensionPlan<'p, 'a> {
    collection: VarId,
    target: &'p Ty,
    insert: &'p str,
    key: Option<Node<'a>>,
    value: Node<'a>,
    /// The checked clauses, which decide each clause's kind, binder, and
    /// iterable or condition node.
    clauses: &'p [mojito_checked::checked::CheckedComprehensionClause],
    /// The comprehension's handle, whose operands the clauses name.
    node: Node<'a>,
    /// The checked binder of each `for` clause, in clause order.
    bindings: &'p [mojito_checked::checked::CheckedComprehensionBinding],
}

impl<'a> ComprehensionPlan<'_, 'a> {
    /// The handle of clause operand `id`, an operand of the comprehension.
    fn operand(&self, id: mojito_checked::checked::CheckedNodeId) -> Node<'a> {
        self.node
            .operand_of(id)
            .expect("a comprehension clause's node is its operand")
    }
}

/// The binders in scope at a declaration: the enclosing struct's and
/// functions', then its own.
#[derive(Clone, Default)]
struct EnclosingBinders {
    types: Vec<mojito_types::param_expr::ParamRef>,
    /// The non-callable value binders, each with its declared type.
    values: Vec<(mojito_types::param_expr::ParamRef, Ty)>,
    /// The declarations of `types` and `values`, in scope order.
    declarations: Vec<ParamDecl>,
    /// The declarations of the callable value binders, which a call by
    /// name reads as their parameter constants ([`Self::callable`]).
    callables: Vec<ParamDecl>,
    /// The enclosing `comptime for` loops' variables, each checked binding
    /// with the index binder it denotes.
    loop_bindings: Vec<(
        mojito_types::origin::OwnerId,
        mojito_types::param_expr::ParamRef,
    )>,
    /// In a lifted thunk, the local `comptime` bindings of a parameter
    /// expression in the function it was lifted from (`comptime k = n +
    /// 1`), each checked binding with the expression it denotes.
    comptime_bindings: Vec<(mojito_types::origin::OwnerId, ParamExpr)>,
    /// Whether these are a lifted thunk's binders: its body binds each
    /// local `comptime` binding it begins with as an ordinary value.
    lifted: bool,
}

impl EnclosingBinders {
    fn of<'a>(declarations: impl IntoIterator<Item = &'a ParamDecl>) -> Self {
        Self::default().with(declarations)
    }

    /// These binders, then those of a declaration nested inside them.
    fn with<'a>(&self, declarations: impl IntoIterator<Item = &'a ParamDecl>) -> Self {
        let mut binders = self.clone();
        for declaration in declarations {
            if declaration.is_callable_binder() {
                binders.callables.push(declaration.clone());
                continue;
            }
            match declaration {
                ParamDecl::Type { .. } => binders.types.push(declaration.binder()),
                ParamDecl::Value {
                    ty,
                    variadic: false,
                    ..
                } if !declaration.binds_callables() && !declaration.is_pack_list() => {
                    binders.values.push((declaration.binder(), (*ty).clone()));
                }
                // A value pack, and its list binder, has no frame local; a
                // thunk reads it through the parameter constants it binds. A
                // pack of callables is one too. An origin has no value.
                ParamDecl::Value { .. } | ParamDecl::Origin { .. } => {}
            }
            binders.declarations.push(declaration.clone());
        }
        binders
    }

    /// These binders, then the indices of the `comptime for` loops
    /// entered, outermost first.
    fn with_loops(&self, indices: &[LoopIndex]) -> Self {
        let mut binders = self.with(indices.iter().map(|index| &index.declaration));
        binders.loop_bindings.extend(
            indices
                .iter()
                .filter_map(|index| Some((index.binding?, index.declaration.binder()))),
        );
        binders
    }

    /// The binders checked node `node` of `tables` reads
    /// ([`Self::named_by`]), with each binder a read one's type names: what
    /// a function lifted from the node declares, as upstream's default
    /// attribute is a parameter expression over the binders it reads, so a
    /// call binding only those applies it.
    fn read_by(
        &self,
        tables: &mojito_checked::checked::CheckedTables,
        node: CheckedNodeId,
    ) -> Self {
        let read: Vec<&ParamDecl> = self
            .declarations
            .iter()
            .filter(|decl| Self::of([*decl]).named_by(tables, node))
            .collect();
        if read.is_empty() {
            return Self::default();
        }
        let kept = self.declarations.iter().filter(|decl| {
            read.contains(decl)
                || read.iter().any(|reader| {
                    reader
                        .value_element_ty()
                        .is_some_and(|ty| mojito_types::types::names_binder(ty, &decl.binder()))
                })
        });
        Self {
            callables: self.callables.clone(),
            ..Self::of(kept)
        }
    }

    /// Whether checked node `node` of `tables` spells `Self` or one of these
    /// binders: a name or a call it reaches, a bracket argument, a type in
    /// value position, or a parameter constant the check resolved over one
    /// of them, a spelled
    /// construction of an instance over one, or a lambda whose checked
    /// function type mentions one.
    fn named_by(
        &self,
        tables: &mojito_checked::checked::CheckedTables,
        node: CheckedNodeId,
    ) -> bool {
        fn attribute(argument: &CheckedParamArg) -> Option<&TyArg> {
            match argument {
                CheckedParamArg::Attribute { value, .. } => value.as_ref(),
                CheckedParamArg::Named { value, .. } => attribute(value),
                CheckedParamArg::Value(_) => None,
            }
        }
        let attributes_mention = |arguments: &mut dyn Iterator<Item = &CheckedParamArg>| {
            arguments
                .filter_map(attribute)
                .any(|argument| match argument {
                    TyArg::Ty(ty) => self.mentioned_in(ty),
                    TyArg::Val(_) => self.mentioned_in_argument(argument),
                    TyArg::Origin(..) => false,
                })
        };
        let mut names: Vec<String> = Vec::new();
        let mut resolved = false;
        tables.walk_expression(node, &mut |walked| {
            let Walked::Expression(expression) = walked else {
                return WalkResult::Advance;
            };
            if let CheckedOp::Identifier(name, _) | CheckedOp::Call { name, .. } = &expression.op {
                names.push(name.clone());
            }
            resolved |= match &expression.op {
                CheckedOp::TypeValue { ty, .. } => {
                    ty.as_ref().is_some_and(|ty| self.mentioned_in(ty))
                }
                // A lifted expression's constant names what its expression
                // names, which the walk visits.
                CheckedOp::ParamConstant {
                    value,
                    literal_target,
                    lifted: None,
                    ..
                } => {
                    let mut types: Vec<Ty> = [&expression.ty, literal_target]
                        .into_iter()
                        .flatten()
                        .cloned()
                        .collect();
                    value.visit(&mut |node| {
                        types.extend(node.embedded_types().into_iter().cloned());
                    });
                    self.mentioned_in_argument(&TyArg::expr(value.clone()))
                        || types.iter().any(|ty| self.mentioned_in(ty))
                }
                CheckedOp::Lambda { .. } => expression
                    .ty
                    .as_ref()
                    .is_some_and(|ty| self.mentioned_in(ty)),
                // A construction the check spelled for an instance no bracket
                // names (`SIMD(0)` for `Scalar[dtype](0)`) constructs its type.
                CheckedOp::Call {
                    name, param_args, ..
                } if param_args.is_empty()
                    && expression.ty.as_ref().is_some_and(|ty| {
                        mojito_types::types::nominal_parts(ty)
                            .is_some_and(|(constructed, _)| constructed == name)
                            && self.mentioned_in(ty)
                    }) =>
                {
                    true
                }
                CheckedOp::Call { param_args, .. } | CheckedOp::Invoke { param_args, .. } => {
                    attributes_mention(&mut mojito_checked::checked::bracket_arguments(param_args))
                }
                CheckedOp::Index { index, .. } => attributes_mention(&mut std::iter::once(index)),
                CheckedOp::Mlir { op, .. } => op
                    .attributes()
                    .into_iter()
                    .any(|value| self.mentioned_in_argument(&TyArg::expr(value.clone()))),
                CheckedOp::Variant { op, .. } => {
                    let (types, values) = op.attributes();
                    types.into_iter().any(|ty| self.mentioned_in(ty))
                        || values
                            .into_iter()
                            .any(|value| self.mentioned_in_argument(&TyArg::expr(value.clone())))
                }
                _ => false,
            };
            WalkResult::Advance
        });
        resolved
            || names.iter().any(|name| {
                name == "Self"
                    || self
                        .types
                        .iter()
                        .chain(self.values.iter().map(|(binder, _)| binder))
                        .any(|binder| binder.name.as_ref() == name)
            })
    }

    /// Whether resolved type `ty` mentions one of these binders.
    fn mentioned_in(&self, ty: &Ty) -> bool {
        let mut referenced = HashSet::new();
        mojito_types::types::referenced_parameters(ty, &mut referenced);
        mojito_types::types::mentions(
            ty,
            &|ty| matches!(ty.kind(), TyKind::Param { binder, .. } if self.types.contains(binder)),
        ) || self.names_any(&referenced)
    }

    /// Whether resolved value argument `argument` reads one of these
    /// binders.
    fn mentioned_in_argument(&self, argument: &TyArg) -> bool {
        if let Some(ty) = argument.as_type_value() {
            return self.mentioned_in(ty);
        }
        argument.as_residual().is_some_and(|expr| {
            let mut referenced = HashSet::new();
            expr.referenced_parameters(&mut referenced);
            self.names_any(&referenced)
        })
    }

    /// Whether any of `names` spells one of these binders.
    fn names_any(&self, names: &HashSet<String>) -> bool {
        self.types
            .iter()
            .chain(self.values.iter().map(|(binder, _)| binder))
            .any(|binder| names.contains(binder.name.as_ref()))
    }

    /// The declared type of the callable binder `reference` names, the
    /// innermost in scope; `None` for a reference to no callable binder.
    fn callable_binder(&self, reference: &mojito_types::param_expr::ParamRef) -> Option<Ty> {
        self.callables.iter().rev().find_map(|decl| match decl {
            ParamDecl::Value { ty, .. } if decl.binder() == *reference => Some(ty.clone()),
            _ => None,
        })
    }

    /// The expression the local `comptime` binding `owner` denotes.
    fn comptime_value(&self, owner: mojito_types::origin::OwnerId) -> Option<ParamExpr> {
        comptime_binding_value(&self.comptime_bindings, owner)
    }

    /// The reference to `binder`, one of these value binders.
    fn value_of(&self, binder: &mojito_types::param_expr::ParamRef) -> Option<ParamExpr> {
        let (_, ty) = self
            .values
            .iter()
            .find(|(candidate, _)| candidate.id == binder.id)?;
        Some(ParamContext::detached().decl_ref(
            binder.id.clone(),
            &binder.name,
            mojito_types::param_expr::MetaTy::value(ty.clone()),
        ))
    }

    /// The reference a value binder's spelling denotes: `Self.n` names the
    /// struct's, declared first; a bare `n` the innermost declaration's.
    fn value(&self, name: &str, of_self: bool) -> Option<ParamExpr> {
        let mut binders = self.values.iter();
        let named =
            |(binder, _): &&(mojito_types::param_expr::ParamRef, Ty)| binder.name.as_ref() == name;
        let (binder, ty) = if of_self {
            binders.find(named)
        } else {
            binders.rfind(named)
        }?;
        Some(ParamContext::detached().decl_ref(
            binder.id.clone(),
            name,
            mojito_types::param_expr::MetaTy::value(ty.clone()),
        ))
    }

    /// The parameter reference a read of the callable binder `name` is,
    /// the innermost in scope, beside its declared type; `None` for a name
    /// no callable binder declares.
    fn callable(&self, name: &str) -> Option<(ParamExpr, Ty)> {
        self.callables.iter().rev().find_map(|decl| match decl {
            ParamDecl::Value {
                name: declared, ty, ..
            } if declared == name => Some((
                ParamContext::detached().decl_ref(decl.id().clone(), name, decl.binder_meta()),
                ty.clone(),
            )),
            _ => None,
        })
    }
}

mod nested;

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use nested::*;
use node::Node;

/// Whether a conformance row's `conditions` hold at a struct
/// application's `arguments` over its binders `decls`: any condition
/// holding proves it and none means no instance conforms. A conformance
/// of a type is what `conforms` answers for it. `None` where a condition
/// asks what these arguments leave open or what only the elaborator
/// decides (a conformance `conforms` leaves open, a field's facet).
fn row_holds_at(
    conditions: &[GenericConstraint],
    decls: &[ParamDecl],
    arguments: &[TyArg],
    conforms: &dyn Fn(&Ty, &str) -> Option<bool>,
) -> Option<bool> {
    let context = ParamContext::detached();
    let bindings = mojito_types::types::struct_argument_bindings(&context, decls, arguments);
    let packs = struct_pack_arguments(decls, arguments);
    let judge = Judge {
        context: &context,
        bindings: &bindings,
        packs: &packs,
        conforms,
    };
    let mut verdict = Some(false);
    for condition in conditions {
        match judge.holds(condition) {
            Some(true) => return Some(true),
            Some(false) => {}
            None => verdict = None,
        }
    }
    verdict
}

/// The element types a struct application's `arguments` give each of its
/// declared variadic type binders `decls`: every argument from the
/// binder's position on, as a pack's elements trail its application
/// (`Tuple[Int, Bool]`).
fn struct_pack_arguments(
    decls: &[ParamDecl],
    arguments: &[TyArg],
) -> HashMap<mojito_types::param_expr::ParamId, Vec<Ty>> {
    decls
        .iter()
        .enumerate()
        .filter_map(|(position, decl)| match decl {
            ParamDecl::Type {
                id, variadic: true, ..
            } => arguments
                .get(position..)?
                .iter()
                .map(|argument| match argument {
                    TyArg::Ty(ty) => Some(ty.clone()),
                    TyArg::Val(_) | TyArg::Origin(..) => None,
                })
                .collect::<Option<Vec<_>>>()
                .map(|elements| (id.clone(), elements)),
            _ => None,
        })
        .collect()
}

/// The verdict of a conformance row's conditions at one struct
/// application: its binders' `bindings`, its packs' elements `packs`, and
/// the conformances `conforms` decides.
struct Judge<'a> {
    context: &'a ParamContext,
    bindings: &'a mojito_types::param_expr::ParamBindings,
    packs: &'a HashMap<mojito_types::param_expr::ParamId, Vec<Ty>>,
    conforms: &'a dyn Fn(&Ty, &str) -> Option<bool>,
}

impl Judge<'_> {
    /// [`row_holds_at`] of one condition.
    fn holds(&self, condition: &GenericConstraint) -> Option<bool> {
        let (context, bindings) = (self.context, self.bindings);
        let holds = |inner: &GenericConstraint| self.holds(inner);
        match condition {
            GenericConstraint::Conforms {
                operand,
                trait_name,
            } => match operand {
                ConstraintOperand::Param(param) => {
                    (self.conforms)(bindings.types().get(&param.id)?, trait_name)
                }
                ConstraintOperand::Type(ty) => (self.conforms)(ty, trait_name),
                ConstraintOperand::Values(list) => match list.as_ref() {
                    ConstraintOperand::Param(param) => self
                        .packs
                        .get(&param.id)?
                        .iter()
                        .try_fold(true, |all, element| {
                            Some(all && (self.conforms)(element, trait_name)?)
                        }),
                    _ => None,
                },
                _ => None,
            },
            GenericConstraint::Trivial(kind, operand) => {
                let ty = match operand {
                    ConstraintOperand::Param(param) => bindings.types().get(&param.id)?,
                    ConstraintOperand::Type(ty) => ty,
                    _ => return None,
                };
                (self.conforms)(ty, mojito_types::types::trivial_predicate_spelling(*kind))
            }
            GenericConstraint::WithMessage(inner, _) => holds(inner),
            GenericConstraint::Bool(value) => Some(*value),
            GenericConstraint::Not(inner) => holds(inner).map(|value| !value),
            GenericConstraint::And(left, right) => match (holds(left), holds(right)) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            },
            GenericConstraint::Or(left, right) => match (holds(left), holds(right)) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            },
            GenericConstraint::Eq(left, right) | GenericConstraint::Ne(left, right) => {
                let value = |operand: &ConstraintOperand| {
                    let expression = match operand {
                        ConstraintOperand::Expr(expression) => expression.clone(),
                        ConstraintOperand::Value(value) => return Some(value.clone()),
                        ConstraintOperand::Param(param) => bindings.lookup(param)?.clone(),
                        _ => return None,
                    };
                    context
                        .replace(&expression, bindings)
                        .and_then(|replaced| context.fold(&replaced))
                        .ok()?
                        .as_constant()
                        .cloned()
                };
                let (left, right) = (value(left)?, value(right)?);
                let equal = match (integer_value(&left), integer_value(&right)) {
                    (Some(left), Some(right)) => left == right,
                    _ => left == right,
                };
                Some(equal == matches!(condition, GenericConstraint::Eq(..)))
            }
            _ => None,
        }
    }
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
