//! A MIR program into a `builtin.module` of the dialects' ops.
//!
//! Each body is a `kgen.generator`, in `functions` order, whose one block's
//! arguments are the body's entry registers, given the names `r<N>` (MLIR's
//! result names, which `IGNORE_LOC_NAMES` ignores, as it ignores
//! locations). A declaration rides on its body's generator; one without a
//! body is a `kgen.extern_generator` ([`crate::kgen::decl`]). Each trait
//! declaration is a `lit.trait_decl`, in `traits` order
//! ([`crate::lit::traits`]), and then each struct declaration a
//! `lit.struct_decl`, in `structs` order ([`crate::lit::structs`]), before
//! the generators. An imported
//! package crosses by reference: the module names it
//! ([`LinkDependenciesAttr`]), and export reattaches it. Its bodies join
//! the module one at a time, each when the elaboration first reaches it
//! ([`GeneratorModule::materialize`]), a generator carrying the package's
//! declaration. A fragment of ops, a block of a body without its
//! terminator, imports before an op of the module the same way
//! ([`GeneratorModule::import_ops`]), as the elaborator builds a construction
//! in place of a constant.
//!
//! The lowered concrete program crosses the same way, each body a
//! `kgen.func` ([`import_concrete_program`]) whose signature is its entry
//! block's form ([`concrete_signature`]), its declaration's signature
//! beside it as `mojito_declaration`. It imports no package and declares
//! no bodiless function.
//!
//! A region instruction is its `hlcf` or `lit` op, its regions imported in
//! turn: a register its results or a region's arguments define is named
//! `r<N>` too, and a terminator is its op. An op's location fuses its
//! own span, then one per result ([`op_location`]), and a region block's
//! one per argument ([`arguments_location`]); a terminator's is unknown.
//!
//! The lowering to LLVM reads its ops in another form, one location each
//! and no names but the error slots, which
//! [`crate::lowering_detail::place_for_lowering`] gives a module of this
//! form. The elaborator imports its generators placed
//! ([`GeneratorModule::placed`]), one location each, their values named.
//!
//! A constant is a `kgen.param_constant` typed by its register, and the
//! rest of the constant family the `kgen` op of its name or its `mojito`
//! gap ([`crate::kgen::constant`], [`crate::mojito::constant`]).
//!
//! A call is a `kgen.call`, a `kgen.call_indirect`, a `kgen.call_param`,
//! or a `mojito.call_method` ([`crate::kgen::call`]), its results its
//! raise flag, when it raises, and its value. A `kgen.call`'s callee is
//! typed by the callee's declared signature, the program's own
//! declaration or its package's, and a `kgen.call_param`'s witness by its
//! requirement's, each built once.
//!
//! A memory instruction is its `pop` or `kgen` op ([`crate::pop::memory`],
//! [`crate::kgen::memory`]); a pointer conversion is `lit.ref_to_pointer`
//! from a reference to its own pointer ([`crate::lit::pointer`]) and the
//! `mojito.pointer_convert` gap otherwise ([`crate::mojito::memory`]).
//!
//! An aggregate instruction is its `kgen` struct op
//! ([`crate::kgen::aggregate`]), a `struct.extract`'s index a constant
//! typed `index`; a `field.get` and a `closure.make` are the
//! `mojito.field_get` and `mojito.closure_make` gaps
//! ([`crate::mojito::aggregate`]), a closure's function a
//! `kgen.func_symbol` typed as a call's callee is.
//!
//! A scalar instruction is its `pop` op ([`crate::pop::scalar`]), or, over
//! the builtin `index`, MLIR's `index` op ([`crate::index`]): a `binary`
//! or `unary` the op of its operator, a `pop` the op it names, an unsigned
//! compare `index.cmp`, a `builtin.cast` the cast toward or from the
//! builtin type, and a `select` `pop.select`. A `unary not` and a resolved
//! `binary` are the `mojito.not` and `mojito.operator_call` gaps
//! ([`crate::mojito::scalar`]).
//!
//! A `value.copy`, a `value.move`, and a `drop.reg` are the
//! `mojito.value_copy`, `mojito.value_move`, and `mojito.drop_reg` gaps
//! ([`crate::mojito::lifecycle`]), the member each runs a
//! `kgen.func_symbol` typed by its declaration, as a call's callee is;
//! one naming its member in a lowered body is refused.
//!
//! In a body keeping its slots, a `drop.var` and a `drop.place` are the
//! `mojito.destroy` gap, an `ownership.mark_initialized` and an
//! `ownership.mark_destroyed` upstream's `lit.ownership.mark_initialized`
//! and `lit.ownership.mark_destroyed` of the place, and a `consume.var`
//! the latter of the slot ([`crate::lit::ownership`]); a `pointer.take`
//! and a `pointer.destroy` are the `mojito.pointer_take` and
//! `mojito.pointer_destroy` gaps, which `lower-lit` lowers. A subscript is
//! refused:
//! the emitter builds every one that names an accessor as that accessor's
//! call, as upstream's `a[i]` is a
//! `kgen.call` of `__getitem__`, and no body holds a storage `index.get`.
//!
//! An `array.create`, an `array.repeat`, an `array.get`, and an
//! `array.replace` are their `pop` array op ([`crate::pop::array`]), a
//! read's or a replace's index a constant typed `index`, as a
//! `struct.extract`'s is.
//!
//! A SIMD instruction is its `pop` vector op ([`crate::pop::simd`]): a
//! `simd.make` of one element `pop.simd_splat`, a `simd.cast`
//! `pop.cast` under its fast-math flags, and a `simd.shuffle` of two
//! operands `pop.simd_shuffle`, its mask a constant `!pop.array` of
//! `index` lanes or a template's expression. A construction's, a cast's,
//! or a bitcast's slots are its result type's, which export reads back.
//!
//! An `atomic` is its `pop` atomic op ([`crate::pop::atomic`]): a load or
//! store the `pop.load` or `pop.store` carrying its ordering, a closed
//! ordering upstream's `#pop.atomic_ordering` and a template's its
//! expression. An `external_call` is `pop.external_call` and an
//! `llvm.intrinsic` `pop.call_llvm_intrinsic` ([`crate::pop::call`]). One
//! whose op yields nothing has no destination, and its op no result.
//!
//! A `value.rebind` is `kgen.rebind`, and a `comptime.assert`
//! `kgen.param_assert`, its value an `hlcf.comptime_if` condition's
//! attribute and its message a constant typed `!kgen.string`
//! ([`crate::kgen::comptime`]).
//!
//! The registry ([`crate::inventory`]) refuses, by name, every form no op
//! holds yet, worded for the shadow it is in ([`Shadow`]), and import
//! refuses every shape export would not give back.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{PoisonError, RwLock};

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::{StringAttr, TypeAttr};
use pliron::builtin::op_interfaces::{SingleBlockRegionInterface, SymbolOpInterface};
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::types::FunctionType;

use crate::mojito::IndexType;
use pliron::common_traits::Named;
use pliron::context::{Context, Ptr};
use pliron::identifier::{Identifier, Legaliser};
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_ast::ast::{InfixOp, PrefixOp};
use mojito_checked::declaration::{FunctionDeclaration, StructDeclaration};
use mojito_checked::declarations::Declarations;
use mojito_common::token::SourceSpan;
use mojito_ir::parameter_rules::declaration_without_arguments;
use mojito_ir::{
    Const, ErrorSlot, MirCaptureAccess, MirPlace, MirRefinedBound, MirWitness, Proj, Raises, Reg,
};
use mojito_mir::mir::text::instruction_mnemonic;
use mojito_mir::mir::text::package::PackageBodies;
use mojito_mir::mir::{LoweredMir, MirBlock, MirFunction, MirInstr, MirProgram, MirTerm};
use mojito_symbol::symbol::removed_argument_symbol;
use mojito_types::ct::ScalarConversion;
use mojito_types::mlir::{AtomicOp, CmpPredicate, PopOp, SimdReduction};
use mojito_types::origin::CaptureAccess;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{SimdDtype, SimdWidth, Ty, TyKind, kgen_simd_slots};

use crate::export::body_removals;
use crate::header::GeneratorHeader;
use crate::hlcf::ops::{
    BreakOp, ComptimeForBreakOp, ComptimeForContinueOp, ComptimeForOp, ComptimeForSequence,
    ComptimeIfOp, ComptimeYieldOp, ContinueOp, IfElifCondYieldOp, IfOp, LoopOp, MatchCompleteOp,
    MatchNextOp, MatchOp, ReturnOp, UnreachableOp, YieldOp, loop_label_name, new_op, set_label,
};
use crate::index::{
    AddOp as IndexAddOp, AndOp as IndexAndOp, CmpOp as IndexCmpOp, DivSOp as IndexDivSOp,
    MulOp as IndexMulOp, PayloadIndexPred, ShrSOp as IndexShrSOp, SubOp as IndexSubOp,
};
use crate::inventory::{Shadow, shadow_refusal};
use crate::kgen::aggregate::{
    StructConcatOp, StructCreateOp, StructExtractOp, StructLoadIndirectOp,
};
use crate::kgen::call::{CallIndirectOp, CallOp, CallParamOp, FuncSymbolAttr, GetWitnessAttr};
use crate::kgen::comptime::{ParamAssertOp, RebindOp, import_assertion};
use crate::kgen::constant::{
    IsRunInComptimeInterpreterOp, ParamConstantOp, SourceLocOp, import_const, import_constant,
};
use crate::kgen::decl::{import_declaration, undeclared_signature};
use crate::kgen::func::import_generator;
use crate::kgen::memory::{GepIndex, StructGepOp};
use crate::kgen::module::{ATTR_KEY_DEPENDENCIES, LinkDependenciesAttr, load_package};
use crate::kgen::ops::{ExternGeneratorOp, FuncOp, GeneratorOp, Signature, concrete_signature};
use crate::kgen::param::{ParamDeclAttr, import_param};
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::kgen::types::{DeferredType, NoneType, PointerType};
use crate::kgen::variant::{VariantCreateOp, VariantGetOp, VariantIsOp};
use crate::lit::ops::{
    ELSE_REGION, ErrorReturnOp, FINALLY_REGION, FIRST_HANDLER_REGION, TRY_REGION, TryOp,
    TryRaiseOp, TryYieldOp,
};
use crate::lit::origin::PayloadSeg;
use crate::lit::ownership::{MarkDestroyedOp, MarkInitializedOp, OwnershipUseOp};
use crate::lit::pack::{RefPackConcatOp, RefPackCreateOp};
use crate::lit::pointer::{RefToPointerOp, is_reference_pointer};
use crate::lit::structs::{StructDeclOp, import_struct};
use crate::lit::traits::{TraitDeclOp, import_trait};
use crate::lit::var::{Access, GerElement, LoadConsumeOp, RefLoadOp, RefStoreOp, RefStructGerOp};
use crate::location::{Locate, arguments_location, locate_op};
use crate::lowering_detail::{Placement, PlacementFor};
use crate::mojito::aggregate::{ClosureMakeOp, FieldGetOp};
use crate::mojito::call::{
    CallAttr, CallIndirectAttr, CallMethodOp, CallParamAttr, CapturesAttr, MethodCallAttr,
    OptionalBound, OptionalConvention, PayloadCaptureAccess, PayloadResultAdapter,
    import_param_args, import_spread, optional_name, set_captures,
};
use crate::mojito::constant::{LiteralMaterializeOp, SourceSitesAttr, StoreToMemOp};
use crate::mojito::lifecycle::{
    DestroyOp, DropRegOp, PointerDestroyOp, PointerTakeOp, ValueCopyOp, ValueMoveOp,
};
use crate::mojito::loan::{
    InteriorsInvalidateOp, InvalidateAttr, LoansAttr, LoansEstablishOp, OptionalPath, PayloadLoan,
};
use crate::mojito::memory::PointerConvertOp;
use crate::mojito::scalar::{NotOp, OperatorCallAttr, OperatorCallOp, ScalarTruthOp};
use crate::mojito::slot::{
    ATTR_KEY_MOJITO_SLOTS, ATTR_KEY_MOJITO_TUPLE_MAKE, PayloadIntrinsic, PayloadProject,
    PayloadUseMode, PayloadVar, PlaceAttr, RefMakeOp, RefProjectOp, SlotsAttr, StorageGetOp,
    TupleMakeAttr, VarDeclareOp, VarStoreAttr, VarUseAttr, referent, slot_type,
};
use crate::mojito::variant::{VariantCopyOp, VariantTagOp, VariantTakeOp};
use crate::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_DECLARATION, ATTR_KEY_MOJITO_FN_DECL,
    ATTR_KEY_MOJITO_SYMBOL, BodyAttr, CalleeArgs, CalleeParams, PayloadErrorSlot, PayloadParamId,
    TryErrorSlotsAttr,
};
use crate::pop::array::{ArrayCreateOp, ArrayGetOp, ArrayRepeatOp, ArrayReplaceOp};
use crate::pop::atomic::{
    AtomicCmpxchgOp, AtomicRmwOp, FenceOp, Ordering, import_syncscope, set_access_ordering,
    set_syncscope,
};
use crate::pop::call::{CallLlvmIntrinsicOp, ExternalCallOp};
use crate::pop::memory::{
    ArrayGepOp, GlobalConstantOp, LoadOp, PointerBitcastOp, StackAllocLifetimeEndOp,
    StackAllocLifetimeStartOp, StackAllocationOp, StoreOp,
};
use crate::pop::scalar::{
    AbsOp, AddOp, CastFromBuiltinOp, CastToBuiltinOp, CeilOp, CmpOp, DTypeFromUi8Op, DTypeToUi8Op,
    DivOp, FloorDivOp, FloorOp, FmaOp, MaxOp, MinOp, MulOp, NegOp, OffsetOp, PayloadCmpPred,
    PointerToIndexOp, RemOp, RoundOp, SelectOp, ShlOp, ShrOp, SimdAndOp, SimdOrOp, SimdXorOp,
    StringAddressOp, StringSizeOp, SubOp, TruncOp, set_fastmath,
};
use crate::pop::simd::{
    BitcastOp, CastOp as SimdCastOp, ExtractElementOp, InsertElementOp, ReduceAndOp, ReduceOrOp,
    ShuffleOp, SimdSelectOp, SplatOp, import_mask,
};
use crate::pop::variant::{VariantBitcastOp, VariantDiscrGepOp};
use crate::rewriter::{named_values, nested_ops};
use crate::transforms::callees::{PackageCallee, unique_identifier, witness_signature};
use crate::transforms::remove_unused_params::clone_without_removed_arguments;
use crate::types::{ExportContext, import_ty_args, import_type, read};

/// The symbol of a program's module.
pub const MODULE_NAME: &str = "main";

/// The package a program imports: the bundled library's root module,
/// the only package a compiled program links.
pub const STD_PACKAGE: &str = "std";

/// The module standing for `program` in `ctx`, its locations placed by
/// `locate`. A form no op holds yet, and a shape export would not give
/// back, are refused by name.
///
/// It holds the program's own bodies alone; [`GeneratorModule`] also
/// takes its package's as they are reached.
pub fn import_program(
    ctx: &mut Context,
    program: &MirProgram,
    locate: Locate<'_>,
) -> Result<ModuleOp> {
    GeneratorModule::new(ctx, program, locate).map(|built| built.module())
}

/// The module standing for `program` before `lower-memory`.
///
/// It is [`import_program`]'s, but for a body keeping its variable slots:
/// each parameter slot an argument of its generator's entry block, named
/// in its `mojito.slots`, and each other slot a `lit.var.decl` at the
/// block's head ([`crate::lit::var`]).
///
/// # Errors
///
/// Every refusal of [`import_program`] but a body's slots, and a body
/// that does not name and type each slot, or whose error slot is one.
pub fn import_parametric_program(
    ctx: &mut Context,
    program: &MirProgram,
    locate: Locate<'_>,
) -> Result<ModuleOp> {
    let crossing = Crossing {
        locate,
        shadow: Shadow::Parametric,
    };
    GeneratorModule::build(ctx, program, crossing, None).map(|built| built.module)
}

/// The module standing for the lowered concrete `program`, its locations
/// placed by `locate`.
///
/// Each body is a `kgen.func` ([`concrete_signature`]) carrying its source
/// declaration's signature as `mojito_declaration` beside its
/// `mojito.fn_decl`. A program importing a package or
/// declaring a function without a body, which the elaborator never
/// leaves, is refused, as is every form no op holds yet, by name.
pub fn import_concrete_program(
    ctx: &mut Context,
    program: &LoweredMir,
    locate: Locate<'_>,
) -> Result<ModuleOp> {
    import_concrete(ctx, program, locate)
}

/// A program's module of `kgen.generator` ops ([`import_program`]) that
/// takes one more generator after it is built.
///
/// Each body of the package it links is imported at the module's end
/// when the elaboration first reaches it ([`Self::materialize`]), as
/// upstream materializes a package's generator on its first use.
///
/// A package body's generator carries the package's declaration, as an
/// own body's carries the program's, so a pass reads either alike; export
/// declares it as the program's own.
pub struct GeneratorModule<'a> {
    module: ModuleOp,
    declarations: &'a Declarations,
    crossing: Crossing<'a>,
    legalizer: Legaliser,
    callees: Callees<'a>,
    /// The function op each symbol names: a body's generator, or a
    /// bodiless declaration's `kgen.extern_generator`.
    symbols: HashMap<String, Ptr<Operation>>,
    /// Where each generator is placed as it is imported
    /// ([`Self::placed`]); `None` keeps the round trip's form.
    placement: Option<Placement<'a>>,
}

impl<'a> GeneratorModule<'a> {
    /// The module standing for `program`, its locations placed by
    /// `locate`, holding the program's own generators, as
    /// [`import_program`] builds it.
    ///
    /// # Errors
    ///
    /// Every refusal of [`import_program`].
    pub fn new(ctx: &mut Context, program: &'a MirProgram, locate: Locate<'a>) -> Result<Self> {
        let crossing = Crossing {
            locate,
            shadow: Shadow::Elaborated,
        };
        Self::build(ctx, program, crossing, None)
    }

    /// [`Self::new`], each generator placed for `reader` as it is
    /// imported, the program's own and each one it takes after
    /// ([`Placement::place`]): its ops located by `place`, and its call
    /// sites by `locate`. Its values keep their names, and for the VM its
    /// named allocations theirs ([`PlacementFor::Interpreter`]).
    ///
    /// Upstream's elaborator clones generators in the form its lowering
    /// reads, so each instance cloned from one of these carries that form,
    /// and the lowering places only the ops elaboration made in the round
    /// trip's ([`crate::lowering_detail::place_for_lowering`]).
    ///
    /// # Errors
    ///
    /// Every refusal of [`import_program`], and of the placement.
    pub fn placed(
        ctx: &mut Context,
        program: &'a MirProgram,
        locate: Locate<'a>,
        place: Locate<'a>,
        reader: PlacementFor,
    ) -> Result<Self> {
        let crossing = Crossing {
            locate,
            shadow: Shadow::Elaborated,
        };
        Self::build(
            ctx,
            program,
            crossing,
            Some(Placement::of(reader, place, locate)),
        )
    }

    /// The module of a program declaring `declarations`, holding their
    /// traits and structs and no function yet: the emitter defines each
    /// body in it ([`Self::define`]), then declares the rest
    /// ([`Self::declare_bodiless`]). A package the program links is loaded
    /// in `ctx`, which the module names.
    ///
    /// # Errors
    ///
    /// A type's declaration that does not import.
    pub fn declaring(
        ctx: &mut Context,
        declarations: &'a Declarations,
        locate: Locate<'a>,
    ) -> Result<Self> {
        let module = ModuleOp::new(ctx, Identifier::try_from(MODULE_NAME)?);
        if let Some(imported) = &declarations.imported {
            module.get_operation().deref_mut(ctx).attributes.set(
                ATTR_KEY_DEPENDENCIES.clone(),
                LinkDependenciesAttr(vec![STD_PACKAGE.to_string()]),
            );
            load_package(ctx, STD_PACKAGE, imported.clone());
        }
        let mut legalizer = Legaliser::default();
        declare_types(ctx, module.get_body(ctx, 0), &mut legalizer, declarations)?;
        Ok(Self {
            module,
            declarations,
            crossing: Crossing {
                locate,
                shadow: Shadow::Parametric,
            },
            legalizer,
            callees: Callees {
                declarations,
                signatures: HashMap::new(),
            },
            symbols: HashMap::new(),
            placement: None,
        })
    }

    /// Define the function `name` as the detached generator `op`, at the
    /// module's end, its symbol legalized apart from the module's others.
    pub fn define(&mut self, ctx: &mut Context, name: &str, op: Ptr<Operation>) {
        let symbol = self.legalizer.legalise(name);
        if let Some(generator) = Operation::get_op::<GeneratorOp>(op, ctx) {
            generator.set_symbol_name(ctx, symbol);
        }
        op.insert_at_back(self.module.get_body(ctx, 0), ctx);
        self.symbols.insert(name.to_string(), op);
    }

    /// Declare each function of the program's the module defines no body
    /// for, a `kgen.extern_generator` at its end.
    ///
    /// # Errors
    ///
    /// A declaration that does not import.
    pub fn declare_bodiless(&mut self, ctx: &mut Context) -> Result<()> {
        for declaration in &self.declarations.functions {
            if self.symbols.contains_key(&declaration.lowered_name) {
                continue;
            }
            let (signature, extra) = import_declaration(ctx, declaration)?;
            let name = self.legalizer.legalise(&declaration.lowered_name);
            let op = ExternGeneratorOp::new(ctx, name, &signature)?.get_operation();
            op.deref_mut(ctx)
                .attributes
                .set(ATTR_KEY_MOJITO_FN_DECL.clone(), extra);
            op.insert_at_back(self.module.get_body(ctx, 0), ctx);
            self.symbols.insert(declaration.lowered_name.clone(), op);
        }
        Ok(())
    }

    /// The generators the module `module` already holds, declared by
    /// `declarations`: an artifact's, as it was read. The module links no
    /// package. With `place`, each is placed for that reader
    /// ([`Self::placed`]).
    ///
    /// # Errors
    ///
    /// A module linking a package, an op that names no symbol, and a refusal
    /// of the placement.
    pub fn of_module(
        ctx: &Context,
        module: ModuleOp,
        declarations: &'a Declarations,
        locate: Locate<'a>,
        place: Option<(Locate<'a>, PlacementFor)>,
    ) -> Result<Self> {
        if declarations.imported.is_some() {
            return input_err_noloc!("a module linking a package is built from its program");
        }
        let mut built = Self {
            module,
            declarations,
            crossing: Crossing {
                locate,
                shadow: Shadow::Elaborated,
            },
            legalizer: Legaliser::default(),
            callees: Callees {
                declarations,
                signatures: HashMap::new(),
            },
            symbols: HashMap::new(),
            placement: place.map(|(place, reader)| Placement::of(reader, place, locate)),
        };
        for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
            // The names the import legalized, in its order, so a symbol
            // made later is distinct from each.
            for symbol in declared_symbols(ctx, op) {
                built.legalizer.legalise(&symbol);
            }
            let function = Operation::is_op::<GeneratorOp>(op, ctx);
            if function || Operation::is_op::<ExternGeneratorOp>(op, ctx) {
                built.symbols.insert(Signature::of(ctx, op)?.symbol, op);
            }
            if function {
                built.place(ctx, op)?;
            }
        }
        Ok(built)
    }

    /// The module itself.
    pub const fn module(&self) -> ModuleOp {
        self.module
    }

    /// The declarations of the program the module stands for, its
    /// package's behind them.
    pub const fn declarations(&self) -> &'a Declarations {
        self.declarations
    }

    /// The header of each generator the module holds, by name.
    ///
    /// # Errors
    ///
    /// A header that does not read ([`GeneratorHeader::of`]).
    pub fn headers(&self, ctx: &Context) -> Result<BTreeMap<String, GeneratorHeader>> {
        let params = ExportContext::default();
        let mut headers = BTreeMap::new();
        for (name, &op) in &self.symbols {
            if let Some(header) = GeneratorHeader::of(ctx, &params, op)? {
                headers.insert(name.clone(), header);
            }
        }
        Ok(headers)
    }

    /// The symbol of the function op standing for `name`, an instance the
    /// elaboration builds: its name legalized as the module's other
    /// symbols are, distinct from each of theirs, as upstream names each
    /// instance by its own mangled symbol.
    pub fn instance_symbol(&mut self, name: &str) -> Identifier {
        self.legalizer.legalise(name)
    }

    /// Declare `structs` in place of the module's `lit.struct_decl` ops,
    /// each at the end of its body in order, as upstream's elaborator
    /// leaves the struct instances a program reaches beside its function
    /// instances and drops the generators they were made of.
    ///
    /// # Errors
    ///
    /// Every refusal of a struct declaration's import.
    pub fn declare_structs(
        &mut self,
        ctx: &mut Context,
        structs: &[StructDeclaration],
    ) -> Result<()> {
        let block = self.module.get_body(ctx, 0);
        let templates: Vec<Ptr<Operation>> = block
            .deref(ctx)
            .iter(ctx)
            .filter(|op| Operation::is_op::<StructDeclOp>(*op, ctx))
            .collect();
        for op in templates {
            Operation::erase(op, ctx);
        }
        for declaration in structs {
            let op = import_struct(ctx, &mut self.legalizer, declaration)?;
            op.get_operation().insert_at_back(block, ctx);
        }
        Ok(())
    }

    /// The function op the module holds for `name`, if any: its
    /// `kgen.generator`, or its `kgen.extern_generator`.
    pub fn function(&self, name: &str) -> Option<Ptr<Operation>> {
        self.symbols.get(name).copied()
    }

    /// The function op standing for `name`: the module's own, or, the
    /// first time the elaboration reaches it, the body `bodies` holds for
    /// it, imported at the module's end ([`Self::import_package_body`]).
    /// `None` when neither the module nor the package holds a body for it.
    ///
    /// # Errors
    ///
    /// When the package body failed its verification, which
    /// [`PackageBodies::findings`] reports, or does not import.
    pub fn materialize(
        &mut self,
        ctx: &mut Context,
        bodies: &PackageBodies,
        name: &str,
    ) -> Result<Option<Ptr<Operation>>> {
        if let Some(op) = self.function(name) {
            return Ok(Some(op));
        }
        let Some(function) = bodies.get(name) else {
            return Ok(None);
        };
        if let Some(finding) = bodies.findings(name).first() {
            return input_err_noloc!("the package body `{name}` does not verify: {finding}");
        }
        self.import_package_body(ctx, name, function).map(Some)
    }

    /// Import the body `function` of the linked package's function `name`
    /// at the module's end, a `kgen.generator` carrying the package's
    /// declaration of it.
    ///
    /// # Errors
    ///
    /// When the module links no package, or already holds `name`, or the
    /// package declares no `name`; and every refusal of a body's import.
    pub fn import_package_body(
        &mut self,
        ctx: &mut Context,
        name: &str,
        function: &MirFunction,
    ) -> Result<Ptr<Operation>> {
        if self.declarations.imported.is_none() {
            return input_err_noloc!(
                "a module linking no package imports no package body `{name}`"
            );
        }
        if self.symbols.contains_key(name) {
            return input_err_noloc!("the module already holds `{name}`");
        }
        let Some(declaration) = self.declarations.function(name) else {
            return input_err_noloc!("the linked package declares no `{name}`");
        };
        let op = import_function(
            ctx,
            self.crossing,
            &mut self.legalizer,
            &mut self.callees,
            name,
            function,
            Some(declaration),
        )?;
        self.place(ctx, op)?;
        op.insert_at_back(self.module.get_body(ctx, 0), ctx);
        self.symbols.insert(name.to_string(), op);
        Ok(op)
    }

    /// The generator `name` without the arguments its run of
    /// `remove-unused-params` removed, and its declaration: the clone the
    /// module already holds, else one made of the generator at the module's
    /// end, as upstream's `RemoveUnusedParams` adds the `_REMOVED_ARG` clone
    /// of a generator beside it. `declaration` declares the generator, which
    /// the module holds.
    ///
    /// # Errors
    ///
    /// When the module holds no `name`, its body reads an argument it
    /// removed, or the clone's declaration does not import.
    pub fn without_removed_arguments(
        &mut self,
        ctx: &mut Context,
        name: &str,
        declaration: &FunctionDeclaration,
    ) -> Result<(Ptr<Operation>, FunctionDeclaration)> {
        let Some(op) = self.function(name) else {
            return input_err_noloc!("the module holds no generator `{name}`");
        };
        let clone = removed_argument_symbol(name);
        let declaration = FunctionDeclaration {
            lowered_name: clone.clone(),
            ..declaration_without_arguments(declaration, &body_removals(ctx, op).0)
        };
        if let Some(made) = self.function(&clone) {
            return Ok((made, declaration));
        }
        let made = clone_without_removed_arguments(ctx, self.module, op, &declaration)?;
        let symbol = self.legalizer.legalise(&clone);
        if let Some(generator) = Operation::get_op::<GeneratorOp>(made, ctx) {
            generator.set_symbol_name(ctx, symbol);
        }
        self.symbols.insert(clone, made);
        Ok((made, declaration))
    }

    /// Import the ops of `fragment`'s body before `before`, an op of a
    /// function of the generator `name`, as a body's ops import: each
    /// value is named after the register it defines, and the body's
    /// terminator is not imported. The fragment defines every register it
    /// reads, or `operands` gives its value.
    ///
    /// # Errors
    ///
    /// Every refusal of a body's import.
    pub fn import_ops(
        &mut self,
        ctx: &mut Context,
        name: &str,
        fragment: &MirFunction,
        before: Ptr<Operation>,
        operands: &HashMap<u32, Value>,
    ) -> Result<ImportedOps> {
        import_fragment(
            ctx,
            (self.crossing, &mut self.callees),
            (name, fragment),
            before,
            operands.clone(),
        )
    }

    /// The module standing for `program`, as `crossing` says: its traits,
    /// its structs, a function op for each body, then one for each
    /// declaration without a body. A body of its package the program holds,
    /// as a whole program does, carries the package's declaration, as
    /// [`Self::import_package_body`] gives it.
    fn build(
        ctx: &mut Context,
        program: &'a MirProgram,
        crossing: Crossing<'a>,
        placement: Option<Placement<'a>>,
    ) -> Result<Self> {
        if let Some(finding) = program.invariant_errors.first() {
            return input_err_noloc!("a program with an invariant error does not cross: {finding}");
        }
        let declarations = &program.declarations;
        let mut built = Self {
            crossing,
            placement,
            ..Self::declaring(ctx, declarations, crossing.locate)?
        };
        let declared: HashMap<&str, &FunctionDeclaration> = declarations
            .functions
            .iter()
            .map(|declaration| (declaration.lowered_name.as_str(), declaration))
            .collect();
        for (name, function) in &program.functions {
            let op = import_function(
                ctx,
                crossing,
                &mut built.legalizer,
                &mut built.callees,
                name,
                function,
                declared
                    .get(name.as_str())
                    .copied()
                    .or_else(|| declarations.function(name)),
            )?;
            built.place(ctx, op)?;
            op.insert_at_back(built.module.get_body(ctx, 0), ctx);
            built.symbols.insert(name.clone(), op);
        }
        built.declare_bodiless(ctx)?;
        Ok(built)
    }

    /// Place the function op `op` for the lowering when the module places
    /// its generators ([`Self::placed`]).
    fn place(&self, ctx: &Context, op: Ptr<Operation>) -> Result<()> {
        self.placement
            .as_ref()
            .map_or(Ok(()), |placement| placement.place(ctx, op))
    }
}

/// A module holding `declarations`' traits and structs alone.
///
/// A compile-time application's fragment clones its members into it, as
/// upstream's interpreter compiles a concrete function beside the
/// declarations it reads. Its symbols are legalized apart from every other
/// module's, so the fragments a compilation builds leave its own module's
/// names as they are.
///
/// # Errors
///
/// A declaration that does not import.
pub fn fragment_module(ctx: &mut Context, declarations: &Declarations) -> Result<ModuleOp> {
    let module = ModuleOp::new(ctx, Identifier::try_from(MODULE_NAME)?);
    let block = module.get_body(ctx, 0);
    declare_types(ctx, block, &mut Legaliser::default(), declarations)?;
    Ok(module)
}

/// Import the ops of `fragment`'s body as [`GeneratorModule::import_ops`]
/// does, where no module is built.
///
/// The ops go before `before`, an op of the generator `name` of a module
/// declaring `declarations`: a pass rewriting an instruction through
/// MIR's rule imports what it makes.
///
/// # Errors
///
/// Every refusal of a body's import.
pub fn import_instructions<S: std::hash::BuildHasher>(
    ctx: &mut Context,
    declarations: &Declarations,
    (name, fragment): (&str, &MirFunction),
    before: Ptr<Operation>,
    operands: &HashMap<u32, Value, S>,
) -> Result<ImportedOps> {
    let unlocated = |_: &SourceSpan| None;
    let crossing = Crossing {
        locate: &unlocated,
        shadow: Shadow::Elaborated,
    };
    let mut callees = Callees {
        declarations,
        signatures: HashMap::new(),
    };
    import_fragment(
        ctx,
        (crossing, &mut callees),
        (name, fragment),
        before,
        operands.iter().map(|(&reg, &value)| (reg, value)).collect(),
    )
}

/// The ops a fragment imported as ([`GeneratorModule::import_ops`],
/// [`import_instructions`]).
pub struct ImportedOps {
    /// The ops, in the fragment's order.
    pub ops: Vec<Ptr<Operation>>,
    /// The value each register the fragment defines, or reads from its
    /// operands, stands for.
    pub values: HashMap<u32, Value>,
}

/// The given name of register `reg`'s value, `r<N>`, which is already an
/// identifier.
///
/// Each spelling is held once for the process, as MLIR's context interns
/// an identifier, so a cloned or dropped name copies or frees no string.
pub fn register_name(reg: u32) -> Identifier {
    static SPELLINGS: RwLock<Vec<&'static str>> = RwLock::new(Vec::new());
    let index = reg as usize;
    let held = SPELLINGS
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(index)
        .copied();
    let spelling = held.unwrap_or_else(|| {
        let mut spellings = SPELLINGS.write().unwrap_or_else(PoisonError::into_inner);
        while spellings.len() <= index {
            let next = spellings.len();
            spellings.push(Box::leak(format!("r{next}").into_boxed_str()));
        }
        spellings[index]
    });
    Identifier::new(spelling)
}

/// The op a `pointer.convert` of `value` to `ty` is: `lit.ref_to_pointer`
/// from a reference to its own pointer, `mojito.pointer_convert` otherwise.
pub fn pointer_conversion(ctx: &mut Context, value: Value, ty: TypeHandle) -> Ptr<Operation> {
    if is_reference_pointer(ctx, value.get_type(ctx), ty) {
        RefToPointerOp::new(ctx, value, ty).get_operation()
    } else {
        PointerConvertOp::new(ctx, value, ty).get_operation()
    }
}

/// Replace the `mojito.pointer_convert` `op` with the op [`pointer_conversion`]
/// picks for its closed types, keeping its result's name and location.
///
/// MIR has one `pointer.convert`, which the import picks the op of by its
/// types, so a conversion a binding or an elaboration closed to a reference
/// and its own pointer becomes `lit.ref_to_pointer`.
pub fn repick_pointer_conversion(ctx: &mut Context, op: Ptr<Operation>) {
    let (operand, result) = {
        let operation = op.deref(ctx);
        match (operation.operands().next(), operation.results().next()) {
            (Some(operand), Some(result)) => (operand, result),
            _ => return,
        }
    };
    if !is_reference_pointer(ctx, operand.get_type(ctx), result.get_type(ctx)) {
        return;
    }
    let picked = pointer_conversion(ctx, operand, result.get_type(ctx));
    let location = op.deref(ctx).loc().clone();
    picked.deref_mut(ctx).set_loc(location);
    picked.insert_before(ctx, op);
    let replacement = picked.deref(ctx).get_result(0);
    replacement.set_name(ctx, result.given_name(ctx));
    result.replace_all_uses_with(ctx, &replacement);
    Operation::erase(op, ctx);
}

/// Import `staged`, the package function `name`'s body as a call-graph
/// pass reads it at the package seam, at the end of `module`.
///
/// The body is MIR's `PackageBodies::staged`, imported as a
/// `kgen.generator` carrying the package's declaration of it, named apart
/// from the module's symbols, with MIR's count of its registers and the
/// records of the splices its own run of the pass made, read over its
/// values.
///
/// A staged body keeps the count its own run left, past the registers it
/// names, and those records, which a finished body has not: a splice of it
/// numbers the caller's values past that count, and its price reads the
/// records.
///
/// # Errors
///
/// When `declarations` declare no `name`, and every refusal of a body's
/// import.
pub fn import_package_callee(
    ctx: &mut Context,
    module: ModuleOp,
    declarations: &Declarations,
    (name, staged): (&str, &MirFunction),
    locate: Locate<'_>,
) -> Result<PackageCallee> {
    let Some(declaration) = declarations.function(name) else {
        return input_err_noloc!("the linked package declares no `{name}`");
    };
    let mut function = staged.clone();
    let records = std::mem::take(&mut function.fresh_splices);
    let registers = function.n_regs;
    mojito_mir::mir::trim_registers(&mut function);
    let crossing = Crossing {
        locate,
        shadow: Shadow::Elaborated,
    };
    let mut callees = Callees {
        declarations,
        signatures: HashMap::new(),
    };
    let op = import_function(
        ctx,
        crossing,
        &mut Legaliser::default(),
        &mut callees,
        name,
        &function,
        Some(declaration),
    )?;
    let symbol = unique_identifier(ctx, module, name);
    if let Some(generator) = Operation::get_op::<GeneratorOp>(op, ctx) {
        generator.set_symbol_name(ctx, symbol);
    }
    op.insert_at_back(module.get_body(ctx, 0), ctx);
    let values: HashMap<u32, Value> = named_values(ctx, op).into_iter().collect();
    let fresh = records
        .iter()
        .map(|record| record.filter_map_registers(|reg| values.get(&reg.0).copied()))
        .collect();
    Ok(PackageCallee {
        op,
        registers,
        fresh,
    })
}

/// The reference to `place`'s storage from `root`, the slot its root is,
/// in the body `name`, and what the place keeps beyond its steps.
///
/// Each step is one `lit.ref.struct_ger` or `mojito.ref_project`, pushed
/// onto `steps` for the caller to insert before the op accessing it, an
/// index step's operand the value `operand` gives its register. The
/// emitter builds its places through it, as the import does.
///
/// # Errors
///
/// A place whose steps are not each typed, or a type or a parameter that
/// does not import.
pub fn place_reference(
    ctx: &mut Context,
    name: &str,
    (root, place): (Value, &MirPlace),
    operand: &dyn Fn(Reg) -> Result<Value>,
    steps: &mut Vec<Ptr<Operation>>,
) -> Result<(Value, PlaceAttr)> {
    if place.proj.len() != place.projection_tys.len() {
        return input_err_noloc!(
            "`{}` types {} of a place's {} steps",
            name,
            place.projection_tys.len(),
            place.proj.len()
        );
    }
    let mut reference = root;
    for (step, ty) in place.proj.iter().zip(&place.projection_tys) {
        let result = slot_type(ctx, ty)?;
        let ger = |ctx: &mut Context, element| {
            RefStructGerOp::new(ctx, reference, element, result).get_operation()
        };
        let project = |ctx: &mut Context, step, index, alternative| {
            RefProjectOp::new(ctx, reference, step, index, alternative, result).get_operation()
        };
        let op = match step {
            Proj::Field(field) => ger(ctx, GerElement::Field(field.clone())),
            Proj::ConstIndex(index) => ger(ctx, GerElement::Index(GepIndex::Known(*index as u64))),
            Proj::FieldAt(expr) => {
                let index = GepIndex::Expr(import_param(ctx, expr)?);
                ger(ctx, GerElement::Index(index))
            }
            Proj::Index(index) => {
                let index = operand(*index)?;
                project(ctx, PayloadProject::Index, Some(index), None)
            }
            Proj::Variant(alternative) => {
                let alternative = GepIndex::import(ctx, alternative)?;
                project(ctx, PayloadProject::Variant, None, Some(alternative))
            }
            Proj::Rebind => project(ctx, PayloadProject::Rebind, None, None),
        };
        reference = op.deref(ctx).get_result(0);
        steps.push(op);
    }
    let attr = PlaceAttr {
        root_ty: optional_type(ctx, place.root_ty.as_ref())?,
        ty: optional_type(ctx, place.ty.as_ref())?,
        through: place
            .through
            .map_or(OptionalNumber::Absent, OptionalNumber::Some),
    };
    Ok((reference, attr))
}

/// The op computing built-in binary operator `op` of body `body`, as
/// upstream's `emitBinOp` builds it.
///
/// Over `(lhs, rhs)`, typed `result`, it is the `mojito.operator_call`
/// gap for an operator a bound's requirement answers (`resolved`, its
/// `refined_bound`), else MLIR's `index` op over `index` operands
/// (`over_index`), else the `pop` op under fast-math `flags`.
///
/// # Errors
///
/// An unresolved operator carrying a refined bound, a resolved one
/// carrying flags, and an operator no op computes.
pub fn binary_op(
    ctx: &mut Context,
    (op, body): (InfixOp, &str),
    (lhs, rhs): (Value, Value),
    result: TypeHandle,
    (resolved, refined_bound): (Option<&SymbolRef>, Option<&MirRefinedBound>),
    (over_index, flags): (bool, Option<crate::kgen::constant::Constant>),
) -> Result<Ptr<Operation>> {
    match (resolved, flags) {
        (Some(resolved), None) => {
            let gap = OperatorCallAttr {
                operator: op.symbol().to_string(),
                resolved: resolved.as_str().to_string(),
                refined_bound: OptionalBound::import(refined_bound),
            };
            Ok(OperatorCallOp::new(ctx, gap, lhs, rhs, result).get_operation())
        }
        (None, _) if refined_bound.is_some() => input_err_noloc!(
            "`{body}`'s unresolved `binary {}` carries a refined bound",
            op.symbol()
        ),
        (None, None) if over_index => {
            import_index_binary(ctx, op, lhs, rhs, result).ok_or_else(|| {
                pliron::input_error_noloc!(
                    "`{body}`'s `binary {}` over `index` has no `index` op",
                    op.symbol()
                )
            })
        }
        (None, flags) => import_pop_binary(ctx, op, lhs, rhs, result, flags).ok_or_else(|| {
            pliron::input_error_noloc!(
                "`{body}`'s `binary {}` has no `pop` op taking its operands and flags",
                op.symbol()
            )
        }),
        (Some(_), Some(_)) => input_err_noloc!(
            "`{body}`'s resolved `binary {}` carries fast-math flags",
            op.symbol()
        ),
    }
}

/// The op computing built-in prefix operator `op` of body `body` over
/// `operand`, typed `result`, as upstream's `emitUnOp` builds it:
/// `pop.neg` over a value no `index` holds (`over_index`), or `pop.not`.
///
/// # Errors
///
/// An operator no `pop` op computes.
pub fn unary_op(
    ctx: &mut Context,
    (op, body): (PrefixOp, &str),
    operand: Value,
    result: TypeHandle,
    over_index: bool,
) -> Result<Ptr<Operation>> {
    match op {
        PrefixOp::Neg if !over_index => Ok(NegOp::new(ctx, vec![operand], result).get_operation()),
        PrefixOp::Not => Ok(NotOp::new(ctx, operand, result).get_operation()),
        other => input_err_noloc!("`{body}`'s `unary {}` has no `pop` op", other.symbol()),
    }
}

/// The op computing the `pop` operation `op` of body `body` over `values`,
/// typed `result`, under the fast-math `flags` a `pop.fma` carries: an
/// unsigned compare is MLIR's `index.cmp`.
///
/// # Errors
///
/// `pop.div`, which is [`binary_op`]'s, flags on an op that takes none, and
/// a compare of other than two operands.
pub fn pop_op(
    ctx: &mut Context,
    (op, body): (PopOp, &str),
    values: Vec<Value>,
    result: TypeHandle,
    flags: Option<crate::kgen::constant::Constant>,
) -> Result<Ptr<Operation>> {
    if flags.is_some() && op != PopOp::Fma {
        return input_err_noloc!("`{body}`'s `pop {}` carries fast-math flags", op.mnemonic());
    }
    macro_rules! pop {
        ($op:ident) => {
            $op::new(ctx, values, result).get_operation()
        };
    }
    let built = match op {
        PopOp::Div => {
            return input_err_noloc!(
                "`{body}`'s `pop div` is `binary /`, which no lowering spells as a `pop`"
            );
        }
        PopOp::Ult | PopOp::Ule | PopOp::Ugt | PopOp::Uge => {
            let [lhs, rhs] = values.as_slice() else {
                return input_err_noloc!(
                    "`{body}`'s `pop {}` compares two operands",
                    op.mnemonic()
                );
            };
            let predicate = match op {
                PopOp::Ult => PayloadIndexPred::Ult,
                PopOp::Ule => PayloadIndexPred::Ule,
                PopOp::Ugt => PayloadIndexPred::Ugt,
                _ => PayloadIndexPred::Uge,
            };
            IndexCmpOp::new(ctx, predicate, *lhs, *rhs, result).get_operation()
        }
        PopOp::Rem => pop!(RemOp),
        PopOp::Abs => pop!(AbsOp),
        PopOp::Round => pop!(RoundOp),
        PopOp::Floor => pop!(FloorOp),
        PopOp::Ceil => pop!(CeilOp),
        PopOp::Trunc => pop!(TruncOp),
        PopOp::Fma => pop!(FmaOp),
        PopOp::Max => pop!(MaxOp),
        PopOp::Min => pop!(MinOp),
        PopOp::StringSize => pop!(StringSizeOp),
        PopOp::StringAddress => pop!(StringAddressOp),
        PopOp::DtypeToUi8 => pop!(DTypeToUi8Op),
        PopOp::DtypeFromUi8 => pop!(DTypeFromUi8Op),
        PopOp::PointerToIndex => pop!(PointerToIndexOp),
        PopOp::Offset => pop!(OffsetOp),
    };
    if let Some(flags) = flags {
        set_fastmath(ctx, built, flags);
    }
    Ok(built)
}

/// The attributes of an atomic op, each closed or a parameter constant.
#[derive(Clone, Copy)]
pub struct AtomicAttributes<'a> {
    pub ordering: &'a Const,
    pub failure_ordering: Option<&'a Const>,
    pub syncscope: Option<&'a Const>,
}

/// The op computing atomic operation `op` of body `body` at `address` over
/// `values` ([`crate::pop::atomic`]).
///
/// It is a `pop.load` or `pop.store` carrying its ordering, a
/// `pop.atomic_rmw`, a `pop.atomic_cmpxchg`, or a `pop.fence`; a store and
/// a fence yield nothing.
///
/// # Errors
///
/// A `result` type for an op that yields nothing, a missing one for an op
/// that yields, a failure ordering on any op but a cmpxchg, a cmpxchg
/// without one, and an operand count the op does not take.
pub fn atomic_op(
    ctx: &mut Context,
    (op, body): (AtomicOp, &str),
    (address, values): (Option<Value>, &[Value]),
    attributes: AtomicAttributes<'_>,
    result: Option<TypeHandle>,
) -> Result<Ptr<Operation>> {
    let mnemonic = op.mnemonic();
    let refuse = |what: &str| input_err_noloc!("`{body}`'s `atomic {mnemonic}` {what}");
    let failure = match (op, attributes.failure_ordering) {
        (AtomicOp::Cmpxchg { .. }, Some(failure)) => Some(Ordering::import(ctx, failure)?),
        (AtomicOp::Cmpxchg { .. }, None) => {
            return refuse("has no failure ordering, which no lowering spells");
        }
        (_, Some(_)) => return refuse("carries a failure ordering, which only a cmpxchg takes"),
        (_, None) => None,
    };
    let ordering = Ordering::import(ctx, attributes.ordering)?;
    let scope = attributes
        .syncscope
        .map(|scope| import_syncscope(ctx, scope))
        .transpose()?;
    let operation = match (op, address, values, failure, result) {
        (AtomicOp::Load, Some(address), [], None, Some(ty)) => {
            let operation = LoadOp::new(ctx, address, ty).get_operation();
            set_access_ordering(ctx, operation, ordering);
            operation
        }
        (AtomicOp::Store, Some(address), [value], None, None) => {
            let operation = StoreOp::new(ctx, *value, address).get_operation();
            set_access_ordering(ctx, operation, ordering);
            operation
        }
        (AtomicOp::Rmw(bin_op), Some(address), [value], None, Some(ty)) => {
            AtomicRmwOp::new(ctx, bin_op, address, *value, ty, ordering).get_operation()
        }
        (
            AtomicOp::Cmpxchg { weak },
            Some(address),
            [expected, desired],
            Some(failure),
            Some(ty),
        ) => AtomicCmpxchgOp::new(
            ctx,
            address,
            *expected,
            *desired,
            ty,
            (ordering, failure),
            weak,
        )
        .get_operation(),
        (AtomicOp::Fence, None, [], None, None) => FenceOp::new(ctx, ordering).get_operation(),
        _ => return refuse("does not hold the address, values, and result its op names"),
    };
    if let Some(scope) = scope {
        set_syncscope(ctx, operation, scope);
    }
    Ok(operation)
}

/// The op a `builtin.cast` of `value` to `ty` is: `pop.cast_to_builtin`
/// when `to_builtin`, from a `!kgen.simd`, else `pop.cast_from_builtin`.
pub fn builtin_cast(
    ctx: &mut Context,
    value: Value,
    ty: TypeHandle,
    to_builtin: bool,
) -> Ptr<Operation> {
    if to_builtin {
        CastToBuiltinOp::new(ctx, vec![value], ty).get_operation()
    } else {
        CastFromBuiltinOp::new(ctx, vec![value], ty).get_operation()
    }
}

/// The `mojito.body` record of the compile-time parameter `id`.
pub(crate) fn param_id(id: &mojito_types::param_expr::ParamId) -> PayloadParamId {
    PayloadParamId {
        owner: id.owner.to_string(),
        slot: id.slot as u64,
    }
}

/// The names the import legalizes for the module-level op `op`, in its
/// order: its own, and, for a trait, each of its requirements'.
fn declared_symbols(ctx: &Context, op: Ptr<Operation>) -> Vec<String> {
    let requirements = if Operation::is_op::<TraitDeclOp>(op, ctx) {
        nested_ops(ctx, op)
    } else {
        Vec::new()
    };
    std::iter::once(op)
        .chain(requirements)
        .filter_map(|op| {
            op.deref(ctx)
                .attributes
                .get::<StringAttr>(&ATTR_KEY_MOJITO_SYMBOL)
                .map(|symbol| symbol.as_str().to_string())
        })
        .collect()
}

/// Declare each of `declarations`' traits, then each of its structs, at
/// the back of `block`.
fn declare_types(
    ctx: &mut Context,
    block: Ptr<BasicBlock>,
    legalizer: &mut Legaliser,
    declarations: &Declarations,
) -> Result<()> {
    for declaration in &declarations.traits {
        let op = import_trait(ctx, legalizer, declaration)?;
        op.get_operation().insert_at_back(block, ctx);
    }
    for declaration in &declarations.structs {
        let op = import_struct(ctx, legalizer, declaration)?;
        op.get_operation().insert_at_back(block, ctx);
    }
    Ok(())
}

/// How a program crosses: where `locate` places its spans and call sites,
/// and the program it is.
#[derive(Clone, Copy)]
struct Crossing<'a> {
    locate: Locate<'a>,
    shadow: Shadow,
}

/// The module standing for the lowered concrete `program`.
fn import_concrete(
    ctx: &mut Context,
    program: &LoweredMir,
    locate: Locate<'_>,
) -> Result<ModuleOp> {
    if program.declarations.imported.is_some() {
        return input_err_noloc!("a concrete program imports no package");
    }
    let bodies: HashSet<&str> = program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    if let Some(declaration) = program
        .declarations
        .functions
        .iter()
        .find(|declaration| !bodies.contains(declaration.lowered_name.as_str()))
    {
        return input_err_noloc!(
            "a concrete program declares `{}` without a body",
            declaration.lowered_name
        );
    }
    let crossing = Crossing {
        locate,
        shadow: Shadow::Concrete,
    };
    GeneratorModule::build(ctx, program, crossing, None).map(|built| built.module)
}

/// The ops of `fragment`'s body imported before `before`, each value named
/// after the register it defines, the body's terminator left out; the
/// fragment defines every register it reads, or `operands` gives its value.
fn import_fragment(
    ctx: &mut Context,
    (crossing, callees): (Crossing<'_>, &mut Callees<'_>),
    (name, fragment): (&str, &MirFunction),
    before: Ptr<Operation>,
    operands: HashMap<u32, Value>,
) -> Result<ImportedOps> {
    refuse_unlowered(name, fragment)?;
    let mut body = BodyImport {
        name,
        function: fragment,
        crossing,
        callees,
        values: operands,
        slots: Vec::new(),
        steps: Vec::new(),
    };
    let mut ops = Vec::with_capacity(fragment.body.instrs.len());
    for instruction in &fragment.body.instrs {
        let op = import_instruction(ctx, &mut body, instruction)?;
        for step in std::mem::take(&mut body.steps) {
            locate_op(ctx, body.crossing.locate, step, instruction.loc.as_ref());
            step.insert_before(ctx, before);
            ops.push(step);
        }
        locate_op(ctx, body.crossing.locate, op, instruction.loc.as_ref());
        op.insert_before(ctx, before);
        ops.push(op);
    }
    Ok(ImportedOps {
        ops,
        values: body.values,
    })
}

/// The function op standing for the body `function` named `name`,
/// carrying `declaration` when MIR declares it: a `kgen.generator` in
/// `lit_lowered_mir`'s shadow, a `kgen.func` in the concrete one.
fn import_function(
    ctx: &mut Context,
    crossing: Crossing<'_>,
    legalizer: &mut Legaliser,
    callees: &mut Callees<'_>,
    name: &str,
    function: &MirFunction,
    declaration: Option<&FunctionDeclaration>,
) -> Result<Ptr<Operation>> {
    let keeps_slots = crossing.shadow == Shadow::Parametric && keeps_slots(name, function)?;
    if !keeps_slots {
        refuse_unlowered(name, function)?;
    }
    refuse_miscounted_registers(name, function)?;
    let body_signature = mojito_checked::declarations::Signature::of(declaration);
    refuse_unsigned_slots(name, function, body_signature)?;
    let error_slot = PayloadErrorSlot::import(function.error_slot);
    if !keeps_slots && matches!(error_slot, PayloadErrorSlot::Var(_)) {
        return input_err_noloc!("`{name}`'s error slot is a variable, `lower-memory`'s input");
    }
    let (signature, extra) = match declaration {
        Some(declaration) => {
            let (signature, extra) = import_declaration(ctx, declaration)?;
            (signature, Some(extra))
        }
        None => (undeclared_signature(ctx, name)?, None),
    };
    let entry_types = if keeps_slots {
        (0..function.n_params)
            .map(|var| slot_type(ctx, &function.var_tys[&(var as u32)]))
            .collect::<Result<Vec<_>>>()?
    } else {
        function
            .entry_regs
            .iter()
            .map(|reg| register_type(ctx, name, function, *reg))
            .collect::<Result<Vec<_>>>()?
    };
    let results = vec![import_type(ctx, &body_signature.ret_ty())?];
    let function_type = FunctionType::get(ctx, entry_types, results).into();
    let symbol = legalizer.legalise(name);
    let (op, block) = match crossing.shadow {
        Shadow::Elaborated | Shadow::Parametric => {
            let generator = GeneratorOp::new(ctx, symbol, &signature, function_type);
            (generator.get_operation(), generator.body(ctx))
        }
        Shadow::Concrete => {
            let declared = extra.is_some().then_some(signature.func_type_generator);
            let concrete = Signature {
                func_type_generator: concrete_signature(
                    ctx,
                    name,
                    declared,
                    function_type,
                    error_slot != PayloadErrorSlot::Absent,
                )?,
                ..signature.clone()
            };
            let func = FuncOp::new(ctx, symbol, &concrete)?;
            if let Some(declared) = declared {
                func.get_operation()
                    .deref_mut(ctx)
                    .attributes
                    .set(ATTR_KEY_MOJITO_DECLARATION.clone(), TypeAttr::new(declared));
            }
            (func.get_operation(), func.body(ctx))
        }
    };
    let mut body = BodyImport {
        name,
        function,
        crossing,
        callees,
        values: HashMap::new(),
        slots: Vec::new(),
        steps: Vec::new(),
    };
    for (index, reg) in function.entry_regs.iter().enumerate() {
        let argument = block.deref(ctx).get_argument(index);
        body.define(ctx, *reg, argument)?;
    }
    let location = body.defining_location(ctx, &function.entry_regs);
    block.deref_mut(ctx).set_loc(location);
    if keeps_slots {
        let params = declare_slots(ctx, &mut body, block)?;
        if let PayloadErrorSlot::Var(var) = error_slot {
            body.slot(var)?;
        }
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_SLOTS.clone(), params);
    }
    import_block(ctx, &mut body, &function.body, block)?;
    refuse_unnamed_registers(name, function, &body.values)?;
    let body = BodyAttr {
        error_slot,
        removed_params: function.removed_params.iter().map(param_id).collect(),
        callee_removed_params: function
            .callee_removed_params
            .iter()
            .map(|(callee, params)| CalleeParams {
                callee: callee.clone(),
                params: params.iter().map(param_id).collect(),
            })
            .collect(),
        removed_args: function.removed_args.clone(),
        callee_removed_args: function
            .callee_removed_args
            .iter()
            .map(|(callee, args)| CalleeArgs {
                callee: callee.clone(),
                args: args.clone(),
            })
            .collect(),
    };
    let attributes = &mut op.deref_mut(ctx).attributes;
    attributes.set(ATTR_KEY_MOJITO_BODY.clone(), body);
    if let Some(extra) = extra {
        attributes.set(ATTR_KEY_MOJITO_FN_DECL.clone(), extra);
    }
    Ok(op)
}

/// Refuse a body still holding what `lower-memory` and lowering remove,
/// or the splices `mem-2-reg` has yet to clean (`fresh_splices`), which
/// export would not give back.
fn refuse_unlowered(name: &str, function: &MirFunction) -> Result<()> {
    if function.n_vars != 0
        || !function.var_names.is_empty()
        || !function.var_tys.is_empty()
        || !function.ref_bindings.is_empty()
    {
        return input_err_noloc!("`{name}` keeps variable slots, `lower-memory`'s input");
    }
    if function.entry_regs.len() != function.n_params {
        return input_err_noloc!(
            "`{name}` binds {} parameters to {} entry registers",
            function.n_params,
            function.entry_regs.len()
        );
    }
    if !function.fresh_splices.is_empty() {
        return input_err_noloc!(
            "`{name}` keeps unbound calls or uncleaned splices, which a finished body has not"
        );
    }
    Ok(())
}

/// Whether `function` keeps its variable slots, which a `kgen.generator`
/// holds as `lit.var.decl`s and parameter slots ([`declare_slots`]): it
/// has slots and binds no entry register. A body keeping them must type
/// and name each slot, and name only its own slots as binding references.
fn keeps_slots(name: &str, function: &MirFunction) -> Result<bool> {
    if function.n_vars == 0 || !function.entry_regs.is_empty() {
        return Ok(false);
    }
    let count = function.n_vars;
    if function.n_params > count || function.var_names.len() != count {
        return input_err_noloc!(
            "`{name}` names {} of its {count} slots, {} of them parameters",
            function.var_names.len(),
            function.n_params
        );
    }
    if (0..count).any(|var| !function.var_tys.contains_key(&(var as u32)))
        || function.var_tys.len() != count
        || function
            .ref_bindings
            .iter()
            .any(|var| *var as usize >= count)
    {
        return input_err_noloc!("`{name}` types each of its {count} slots and no other");
    }
    if !function.fresh_splices.is_empty() {
        return input_err_noloc!(
            "`{name}` keeps unbound calls or uncleaned splices, which a finished body has not"
        );
    }
    Ok(true)
}

/// The slots of the body `body` imports, into its entry block `block`
/// ([`crate::mojito::slot::declare_slots`]), held by `body`.
fn declare_slots(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    block: Ptr<BasicBlock>,
) -> Result<SlotsAttr> {
    let function = body.function;
    let slots: Vec<(PayloadVar, &Ty)> = (0..function.n_vars)
        .map(|slot| {
            let var = PayloadVar {
                name: function.var_names[slot].clone(),
                ref_binding: function.ref_bindings.contains(&(slot as u32)),
            };
            (var, &function.var_tys[&(slot as u32)])
        })
        .collect();
    let (values, params) =
        crate::mojito::slot::declare_slots(ctx, block, &slots, function.n_params)?;
    body.slots.extend(values);
    Ok(params)
}

/// Refuse a body whose register count export, which counts the registers
/// its values name, would not give back.
fn refuse_miscounted_registers(name: &str, function: &MirFunction) -> Result<()> {
    let bound = mojito_mir::mir::register_bound(function);
    if function.n_regs != bound {
        return input_err_noloc!(
            "`{name}` counts {} registers where it names {bound}",
            function.n_regs
        );
    }
    Ok(())
}

/// Refuse a body whose parameter slots its generator's signature does not
/// type ([`mojito_mir::mir::signature_findings`]): a declared body binds
/// one slot per declared parameter, its receiver and collectors typed by
/// its entry registers, and an undeclared one, whose generator signs no
/// parameter, binds none.
fn refuse_unsigned_slots(
    name: &str,
    function: &MirFunction,
    signature: mojito_checked::declarations::Signature,
) -> Result<()> {
    match mojito_mir::mir::signature_findings(name, function, signature).first() {
        Some(finding) => input_err_noloc!("`{name}`: {finding}"),
        None => Ok(()),
    }
}

/// The signature of each callee a program's calls name, built once.
struct Callees<'a> {
    declarations: &'a Declarations,
    signatures: HashMap<String, TypeHandle>,
}

impl Callees<'_> {
    /// The `!kgen.generator` `symbol`'s declaration signs, the program's
    /// own or its package's; a callee nothing declares is refused by name.
    fn signature(&mut self, ctx: &Context, caller: &str, symbol: &str) -> Result<TypeHandle> {
        if let Some(signature) = self.signatures.get(symbol) {
            return Ok(*signature);
        }
        let Some(declaration) = self.declarations.function(symbol) else {
            return input_err_noloc!("`{caller}` calls `{symbol}`, which no declaration declares");
        };
        let signature = import_declaration(ctx, declaration)?.0.func_type_generator;
        self.signatures.insert(symbol.to_string(), signature);
        Ok(signature)
    }

    /// The `!kgen.generator` the requirement `witness` names signs, as its
    /// trait's `lit.fn` does; a requirement no trait declares is refused
    /// by name.
    fn witness_signature(
        &mut self,
        ctx: &Context,
        caller: &str,
        witness: &MirWitness,
    ) -> Result<TypeHandle> {
        let key = format!("{}::{}", witness.trait_name, witness.requirement);
        if let Some(signature) = self.signatures.get(&key) {
            return Ok(*signature);
        }
        let Some(signature) = witness_signature(ctx, self.declarations, witness)? else {
            return input_err_noloc!(
                "`{caller}` calls `{}` through `{}`, which declares no such requirement",
                witness.requirement,
                witness.trait_name
            );
        };
        self.signatures.insert(key, signature);
        Ok(signature)
    }
}

/// The registers a body's values define while it imports.
struct BodyImport<'a, 'c> {
    name: &'a str,
    function: &'a MirFunction,
    crossing: Crossing<'a>,
    callees: &'a mut Callees<'c>,
    values: HashMap<u32, Value>,
    /// Each slot's reference, by its `VarId`, in a body keeping its slots.
    slots: Vec<Value>,
    /// The steps of the place the instruction being imported accesses,
    /// which go before its op.
    steps: Vec<Ptr<Operation>>,
}

impl BodyImport<'_, '_> {
    /// Why `instruction` has no op in this body's shadow.
    fn refusal(&self, instruction: &MirInstr) -> String {
        shadow_refusal(instruction, self.crossing.shadow)
    }

    /// Record `value` as `reg`'s, which no other value defines, and name
    /// it after `reg`.
    fn define(&mut self, ctx: &Context, reg: Reg, value: Value) -> Result<()> {
        value.set_name(ctx, Some(register_name(reg.0)));
        if self.values.insert(reg.0, value).is_some() {
            return input_err_noloc!("`{}` defines %r{} twice", self.name, reg.0);
        }
        Ok(())
    }

    /// Name the error slot `reg` of a `try`'s handler after it, as
    /// `define` names the function's: the passes that keep an error slot
    /// in memory find it by its name.
    fn name_error_slot(&self, ctx: &Context, reg: u32) {
        if let Some(value) = self.values.get(&reg) {
            value.set_name(ctx, Some(register_name(reg)));
        }
    }

    /// The value register `reg` holds.
    fn operand(&self, reg: Reg) -> Result<Value> {
        self.values.get(&reg.0).copied().map_or_else(
            || {
                input_err_noloc!(
                    "`{}` reads %r{}, which no instruction defines (R3106)",
                    self.name,
                    reg.0
                )
            },
            Ok,
        )
    }

    fn operands(&self, regs: &[Reg]) -> Result<Vec<Value>> {
        regs.iter().map(|reg| self.operand(*reg)).collect()
    }

    /// The reference slot `var` is, in a body keeping its slots.
    fn slot(&self, var: u32) -> Result<Value> {
        self.slots.get(var as usize).copied().map_or_else(
            || input_err_noloc!("`{}` names slot ${var}, which it does not keep", self.name),
            Ok,
        )
    }

    /// The reference to `place`'s storage, its steps from its root slot
    /// pushed onto `steps`, and what the place keeps beyond them
    /// ([`place_reference`]).
    fn place(&mut self, ctx: &mut Context, place: &MirPlace) -> Result<(Value, PlaceAttr)> {
        let root = self.slot(place.root)?;
        let mut steps = std::mem::take(&mut self.steps);
        let reference = place_reference(
            ctx,
            self.name,
            (root, place),
            &|index| self.operand(index),
            &mut steps,
        );
        self.steps = steps;
        reference
    }

    /// The types registers `regs` hold, each of which must record one.
    fn types(&self, ctx: &Context, regs: &[Reg]) -> Result<Vec<TypeHandle>> {
        regs.iter()
            .map(|reg| register_type(ctx, self.name, self.function, *reg))
            .collect()
    }

    /// A call's operands, its result types, and the registers its results
    /// define: `leading` and `args`, the error slot when it raises, then
    /// `registers`; its raise flag, when it raises, then `dest`, if any.
    fn call_values(
        &self,
        ctx: &Context,
        leading: &[Reg],
        args: &[Reg],
        raises: Option<&Raises>,
        registers: &[Reg],
        dest: Option<Reg>,
    ) -> Result<(Vec<Value>, Vec<TypeHandle>, Vec<Reg>)> {
        let mut operands = self.operands(leading)?;
        operands.extend(self.operands(args)?);
        let mut results = Vec::new();
        if let Some(raises) = raises {
            operands.push(self.error_slot(ctx, raises)?);
            results.push(raises.flag);
        }
        operands.extend(self.operands(registers)?);
        results.extend(dest);
        let types = self.types(ctx, &results)?;
        Ok((operands, types, results))
    }

    /// The error slot a raise edge writes, as export reads it: the
    /// address in a register, whose `!kgen.pointer` holds the edge's error
    /// type, or, before `lower-memory`, the slot itself, a `!lit.ref` to
    /// it.
    fn error_slot(&self, ctx: &Context, raises: &Raises) -> Result<Value> {
        let (value, holds) = match raises.error {
            ErrorSlot::Address(slot) => {
                let value = self.operand(slot)?;
                let pointee =
                    read::<PointerType>(ctx, value.get_type(ctx)).map(|pointer| pointer.element);
                (value, pointee)
            }
            ErrorSlot::Var(var) => {
                let value = self.slot(var)?;
                (value, referent(ctx, value.get_type(ctx)))
            }
        };
        if holds != Some(import_type(ctx, &raises.ty)?) {
            let written = match raises.error {
                ErrorSlot::Address(reg) => format!("%r{}", reg.0),
                ErrorSlot::Var(var) => format!("slot ${var}"),
            };
            return input_err_noloc!(
                "`{}`'s raise edge of {} writes {written}, which holds no value of its error type",
                self.name,
                raises.ty
            );
        }
        Ok(value)
    }

    /// The root slots of a call's captured-owner `accesses` and the
    /// attribute recording them, when there are any.
    fn captures(
        &self,
        ctx: &Context,
        accesses: &[MirCaptureAccess],
    ) -> Result<(Vec<Value>, Option<CapturesAttr>)> {
        if accesses.is_empty() {
            return Ok((Vec::new(), None));
        }
        let roots = accesses
            .iter()
            .map(|access| self.slot(access.root))
            .collect::<Result<_>>()?;
        let accesses = accesses
            .iter()
            .map(|access| {
                Ok(PayloadCaptureAccess {
                    path: access
                        .path
                        .iter()
                        .map(|segment| PayloadSeg::import(ctx, segment))
                        .collect::<Result<_>>()?,
                    write: access.access == CaptureAccess::Write,
                })
            })
            .collect::<Result<_>>()?;
        Ok((roots, Some(CapturesAttr { accesses })))
    }

    /// The location of a block whose arguments define `regs`, or of an op
    /// defining them before its own location is ahead of their spans
    /// ([`locate_op`]).
    fn defining_location(&self, ctx: &Context, regs: &[Reg]) -> Location {
        self.fused_spans(ctx, regs)
    }

    /// The location fusing the spans of `regs`.
    fn fused_spans(&self, ctx: &Context, regs: &[Reg]) -> Location {
        let spans: Vec<_> = regs
            .iter()
            .map(|reg| self.function.spans.0.get(&reg.0))
            .collect();
        arguments_location(ctx, self.crossing.locate, &spans)
    }
}

/// The ops of the MIR block `block`, into `into`: each region instruction,
/// then the terminator.
fn import_block<'a>(
    ctx: &mut Context,
    body: &mut BodyImport<'a, '_>,
    block: &'a MirBlock,
    into: Ptr<BasicBlock>,
) -> Result<()> {
    for instruction in &block.instrs {
        let op = import_instruction(ctx, body, instruction)?;
        for step in std::mem::take(&mut body.steps) {
            locate_op(ctx, body.crossing.locate, step, instruction.loc.as_ref());
            step.insert_at_back(into, ctx);
        }
        locate_op(ctx, body.crossing.locate, op, instruction.loc.as_ref());
        op.insert_at_back(into, ctx);
    }
    let terminator = import_terminator(ctx, body, &block.term)?;
    terminator.insert_at_back(into, ctx);
    Ok(())
}

/// The op standing for `instruction`, a region instruction or a call, its
/// regions imported and its results defined after them. Any other
/// instruction is refused by name.
fn import_instruction<'a>(
    ctx: &mut Context,
    body: &mut BodyImport<'a, '_>,
    instruction: &'a MirInstr,
) -> Result<Ptr<Operation>> {
    let (op, results): (Ptr<Operation>, &[Reg]) = match instruction {
        MirInstr::If {
            results,
            cond,
            then,
            elifs,
            else_args,
            orelse,
        } => {
            let cond = body.operand(*cond)?;
            let types = body.types(ctx, results)?;
            let op = IfOp::new(ctx, cond, types, elifs.len()).get_operation();
            import_region(ctx, body, op, 0, &[], then)?;
            import_region(ctx, body, op, 1, else_args, orelse)?;
            for (index, elif) in elifs.iter().enumerate() {
                import_region(ctx, body, op, 2 + 2 * index, &elif.cond_args, &elif.cond)?;
                import_region(ctx, body, op, 3 + 2 * index, &elif.then_args, &elif.then)?;
            }
            (op, results)
        }
        MirInstr::Loop {
            label,
            operands,
            args,
            results,
            body: loop_body,
        } => {
            let operands = body.operands(operands)?;
            let types = body.types(ctx, results)?;
            let label = label.map(loop_label_name);
            let op = LoopOp::new(ctx, operands, types, label).get_operation();
            import_region(ctx, body, op, 0, args, loop_body)?;
            (op, results)
        }
        MirInstr::Match {
            results,
            cases,
            else_args,
            orelse,
        } => {
            let types = body.types(ctx, results)?;
            let op = MatchOp::new(ctx, types, cases.len()).get_operation();
            import_region(ctx, body, op, 0, else_args, orelse)?;
            for (index, case) in cases.iter().enumerate() {
                import_region(ctx, body, op, 1 + index, &case.args, &case.body)?;
            }
            (op, results)
        }
        MirInstr::ComptimeIf {
            results,
            values,
            arms,
            orelse,
        } => {
            if values.len() != arms.len() {
                return input_err_noloc!(
                    "`{}`'s comptime if has {} values for {} arms",
                    body.name,
                    values.len(),
                    arms.len()
                );
            }
            let conds = values
                .iter()
                .map(|value| import_const(ctx, value))
                .collect::<Result<_>>()?;
            let types = body.types(ctx, results)?;
            let op = ComptimeIfOp::new(ctx, types, conds).get_operation();
            for (index, arm) in arms.iter().enumerate() {
                import_region(ctx, body, op, index, &[], arm)?;
            }
            import_region(ctx, body, op, arms.len(), &[], orelse)?;
            (op, results)
        }
        MirInstr::ComptimeFor {
            binder,
            source,
            operands,
            args,
            results,
            body: loop_body,
            orelse,
        } => {
            let sequence = ComptimeForSequence {
                initial: import_param(ctx, &source.initial)?,
                has_next: import_param(ctx, &source.has_next)?,
                get_next_iter: import_param(ctx, &source.next_iter)?,
                param_decl: ParamDeclAttr::new(ctx, binder, &source.binder_meta())?,
                next_value: import_param(ctx, &source.next_value)?,
            };
            let operands = body.operands(operands)?;
            let types = body.types(ctx, results)?;
            let op = ComptimeForOp::new(ctx, operands, types, sequence).get_operation();
            import_region(ctx, body, op, 0, args, loop_body)?;
            import_region(ctx, body, op, 1, &[], orelse)?;
            (op, results)
        }
        MirInstr::Try {
            label,
            results,
            body: try_body,
            handlers,
            else_args,
            orelse,
            finally,
        } => {
            let slots: Vec<PayloadErrorSlot> = handlers
                .iter()
                .map(|handler| PayloadErrorSlot::import(handler.error))
                .collect();
            for slot in &slots {
                match slot {
                    PayloadErrorSlot::Some(reg) => body.name_error_slot(ctx, *reg),
                    PayloadErrorSlot::Var(var) => drop(body.slot(*var)?),
                    PayloadErrorSlot::Absent => {}
                }
            }
            let types = body.types(ctx, results)?;
            let op =
                TryOp::new(ctx, *label, types.clone(), TryErrorSlotsAttr(slots)).get_operation();
            import_region(ctx, body, op, TRY_REGION, &[], try_body)?;
            match orelse {
                Some(orelse) if is_pass_through(orelse, else_args) => {
                    return input_err_noloc!(
                        "`{}`'s try has an else that only passes its arguments on, which \
                         export would read as no else",
                        body.name
                    );
                }
                Some(orelse) => import_region(ctx, body, op, ELSE_REGION, else_args, orelse)?,
                None if !else_args.is_empty() => {
                    return input_err_noloc!(
                        "`{}`'s try has else arguments but no else",
                        body.name
                    );
                }
                None => {
                    let block = BasicBlock::new(ctx, None, types);
                    block.insert_at_back(op.deref(ctx).get_region(ELSE_REGION), ctx);
                    let arguments = block.deref(ctx).arguments().collect();
                    let pass_on = terminator_op::<TryYieldOp>(ctx, arguments);
                    pass_on.insert_at_back(block, ctx);
                }
            }
            if let Some(finally) = finally {
                import_region(ctx, body, op, FINALLY_REGION, &[], finally)?;
            } else {
                let block = BasicBlock::new(ctx, None, Vec::new());
                block.insert_at_back(op.deref(ctx).get_region(FINALLY_REGION), ctx);
                let unreachable = terminator_op::<UnreachableOp>(ctx, Vec::new());
                unreachable.insert_at_back(block, ctx);
            }
            for (index, handler) in handlers.iter().enumerate() {
                let region = FIRST_HANDLER_REGION + index;
                import_region(ctx, body, op, region, &handler.args, &handler.block)?;
            }
            (op, results)
        }
        MirInstr::Call { .. }
        | MirInstr::CallIndirect { .. }
        | MirInstr::MethodCall { .. }
        | MirInstr::CallParam { .. } => {
            return import_call(ctx, body, instruction);
        }
        MirInstr::Const { .. }
        | MirInstr::MaterializeLiteral { .. }
        | MirInstr::StoreToMem { .. }
        | MirInstr::IsRunInComptimeInterpreter { .. }
        | MirInstr::SourceLoc { .. } => return import_constant_instruction(ctx, body, instruction),
        MirInstr::StackAllocation { .. }
        | MirInstr::StackAllocLifetimeStart { .. }
        | MirInstr::StackAllocLifetimeEnd { .. }
        | MirInstr::PopLoad { .. }
        | MirInstr::PopStore { .. }
        | MirInstr::StructGep { .. }
        | MirInstr::ArrayGep { .. }
        | MirInstr::PointerBitcast { .. }
        | MirInstr::PointerConvert { .. }
        | MirInstr::GlobalConstant { .. } => {
            return import_memory_instruction(ctx, body, instruction);
        }
        MirInstr::VariantBitcast { .. }
        | MirInstr::VariantDiscrGep { .. }
        | MirInstr::VariantTag { .. }
        | MirInstr::MakeVariant { .. }
        | MirInstr::VariantIs { .. }
        | MirInstr::VariantGet { .. }
        | MirInstr::VariantTake { .. }
        | MirInstr::VariantCopy { .. } => {
            return import_variant_instruction(ctx, body, instruction);
        }
        MirInstr::MakeStruct { .. }
        | MirInstr::StructExtract { .. }
        | MirInstr::GetField { .. }
        | MirInstr::StructConcat { .. }
        | MirInstr::LoadIndirect { .. }
        | MirInstr::MakeClosure { .. }
        | MirInstr::MakeTuple { .. }
        | MirInstr::Index { .. } => {
            return import_aggregate_instruction(ctx, body, instruction);
        }
        MirInstr::MakeArray { .. }
        | MirInstr::ArrayRepeat { .. }
        | MirInstr::ArrayGet { .. }
        | MirInstr::ArrayReplace { .. } => {
            return import_array_instruction(ctx, body, instruction);
        }
        MirInstr::BinOp { .. }
        | MirInstr::UnOp { .. }
        | MirInstr::Pop { .. }
        | MirInstr::ScalarCast { .. }
        | MirInstr::BuiltinCast { .. }
        | MirInstr::Select { .. } => return import_scalar_instruction(ctx, body, instruction),
        MirInstr::CopyValue { .. } | MirInstr::MoveValue { .. } | MirInstr::Drop { .. } => {
            return import_lifecycle_instruction(ctx, body, instruction);
        }
        MirInstr::DropVar { .. }
        | MirInstr::DropPlace { .. }
        | MirInstr::ConsumeVar { .. }
        | MirInstr::MarkInitialized { .. }
        | MirInstr::MarkDestroyed { .. }
        | MirInstr::PointerStorageTake { .. }
        | MirInstr::PointerStorageDestroy { .. } => {
            return import_ownership_instruction(ctx, body, instruction);
        }
        MirInstr::Rebind { .. } | MirInstr::ComptimeAssert { .. } => {
            return import_comptime_instruction(ctx, body, instruction);
        }
        MirInstr::MakeSimd { .. }
        | MirInstr::SimdCast { .. }
        | MirInstr::SimdBitcast { .. }
        | MirInstr::SimdShuffle { .. }
        | MirInstr::SimdSelect { .. }
        | MirInstr::SimdExtract { .. }
        | MirInstr::SimdInsert { .. }
        | MirInstr::SimdReduce { .. } => return import_simd_instruction(ctx, body, instruction),
        MirInstr::DeclareVar { .. }
        | MirInstr::DefVar { .. }
        | MirInstr::UseVar { .. }
        | MirInstr::LoadPlace { .. }
        | MirInstr::MovePlace { .. }
        | MirInstr::Store { .. } => return import_slot_instruction(ctx, body, instruction),
        MirInstr::MakeRef { .. }
        | MirInstr::ReadRef { .. }
        | MirInstr::WriteRef { .. }
        | MirInstr::KeepAlive { .. }
        | MirInstr::MakeRefPack { .. }
        | MirInstr::ConcatRefPack { .. }
        | MirInstr::EstablishLoans { .. }
        | MirInstr::InvalidateInteriors { .. } => {
            return import_reference_instruction(ctx, body, instruction);
        }
        MirInstr::Atomic { .. } => return import_atomic(ctx, body, instruction),
        MirInstr::ExternalCall { .. } | MirInstr::CallLlvmIntrinsic { .. } => {
            return import_foreign_call(ctx, body, instruction);
        }
        other => return input_err_noloc!("{}", body.refusal(other)),
    };
    define_results(ctx, body, op, results)
}

/// The op standing for the `atomic` `instruction` ([`atomic_op`]).
fn import_atomic(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let MirInstr::Atomic {
        dest,
        op,
        reference,
        operands,
        ordering,
        failure_ordering,
        syncscope,
    } = instruction
    else {
        return input_err_noloc!("{}", body.refusal(instruction));
    };
    let address = reference
        .map(|reference| body.operand(reference))
        .transpose()?;
    let values = body.operands(operands)?;
    let result = dest
        .map(|dest| register_type(ctx, body.name, body.function, dest))
        .transpose()?;
    let attributes = AtomicAttributes {
        ordering,
        failure_ordering: failure_ordering.as_ref(),
        syncscope: syncscope.as_ref(),
    };
    let operation = atomic_op(
        ctx,
        (*op, body.name),
        (address, &values),
        attributes,
        result,
    )?;
    define_results(ctx, body, operation, dest.as_slice())
}

/// The op standing for the `external_call` or `llvm.intrinsic`
/// `instruction` ([`crate::pop::call`]), yielding its destination, and
/// nothing when it has none.
fn import_foreign_call(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let (dest, args) = match instruction {
        MirInstr::ExternalCall { dest, args, .. }
        | MirInstr::CallLlvmIntrinsic { dest, args, .. } => (*dest, body.operands(args)?),
        other => return input_err_noloc!("{}", body.refusal(other)),
    };
    let results = dest
        .map(|dest| register_type(ctx, body.name, body.function, dest))
        .into_iter()
        .collect::<Result<Vec<_>>>()?;
    let operation = match instruction {
        MirInstr::ExternalCall { symbol, .. } => {
            ExternalCallOp::new(ctx, symbol, args, results)?.get_operation()
        }
        MirInstr::CallLlvmIntrinsic {
            intrinsic,
            has_side_effect,
            spread,
            ..
        } => CallLlvmIntrinsicOp::new(ctx, (intrinsic, has_side_effect), args, results, *spread)?
            .get_operation(),
        other => return input_err_noloc!("{}", body.refusal(other)),
    };
    define_results(ctx, body, operation, dest.as_slice())
}

/// The op standing for the SIMD-family `instruction`, its `pop` vector op
/// ([`crate::pop::simd`]), its one result typed by its register. A
/// construction's, a cast's, or a bitcast's slots must be its result
/// type's; a `simd.make` of more than one element and a one-operand
/// `simd.shuffle`, which no lowering spells, are refused.
fn import_simd_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let name = body.name;
    let mnemonic = instruction_mnemonic(instruction);
    let typed = |ctx: &Context, dest: &Reg| register_type(ctx, name, body.function, *dest);
    let refuse = |what: &str| input_err_noloc!("`{name}`'s `{mnemonic}` {what}");
    let at_result_slots = |dest: &Reg, dtype: &SimdDtype, width: &SimdWidth| {
        body.function
            .reg_types
            .get(&dest.0)
            .and_then(|ty| kgen_simd_slots(ty.kind()))
            .is_some_and(|(found_dtype, found_width)| {
                found_dtype == *dtype && found_width == *width
            })
    };
    let (op, dest) = match instruction {
        MirInstr::MakeSimd {
            dest,
            dtype,
            width,
            elems,
        } => {
            if !at_result_slots(dest, dtype, width) {
                return refuse("names slots its result type does not hold");
            }
            let [element] = elems.as_slice() else {
                return refuse("builds its lanes one by one, which no lowering spells");
            };
            let ty = typed(ctx, dest)?;
            let element = body.operand(*element)?;
            (SplatOp::new(ctx, element, ty).get_operation(), dest)
        }
        MirInstr::SimdCast {
            dest,
            value,
            dtype,
            width,
            fastmath,
        } => {
            if !at_result_slots(dest, dtype, width) {
                return refuse("names slots its result type does not hold");
            }
            let ty = typed(ctx, dest)?;
            let value = body.operand(*value)?;
            let op = SimdCastOp::new(ctx, value, ty).get_operation();
            if let Some(flags) = fastmath {
                let flags = import_constant(ctx, flags, DeferredType::get(ctx).into())?;
                set_fastmath(ctx, op, flags);
            }
            (op, dest)
        }
        MirInstr::SimdBitcast {
            dest,
            value,
            dtype,
            width,
        } => {
            if !at_result_slots(dest, dtype, width) {
                return refuse("names slots its result type does not hold");
            }
            let ty = typed(ctx, dest)?;
            let value = body.operand(*value)?;
            (BitcastOp::new(ctx, value, ty).get_operation(), dest)
        }
        MirInstr::SimdShuffle {
            dest,
            value,
            other,
            mask,
        } => {
            let Some(other) = other else {
                return refuse("shuffles one operand, which no lowering spells");
            };
            let ty = typed(ctx, dest)?;
            let (lhs, rhs) = (body.operand(*value)?, body.operand(*other)?);
            let mask = import_mask(ctx, mask)?;
            (
                ShuffleOp::new(ctx, lhs, rhs, mask, ty).get_operation(),
                dest,
            )
        }
        MirInstr::SimdSelect {
            dest,
            mask,
            on_true,
            on_false,
        } => {
            let ty = typed(ctx, dest)?;
            let mask = body.operand(*mask)?;
            let (on_true, on_false) = (body.operand(*on_true)?, body.operand(*on_false)?);
            (
                SimdSelectOp::new(ctx, mask, on_true, on_false, ty).get_operation(),
                dest,
            )
        }
        MirInstr::SimdExtract { dest, value, index } => {
            let ty = typed(ctx, dest)?;
            let (vector, position) = (body.operand(*value)?, body.operand(*index)?);
            (
                ExtractElementOp::new(ctx, vector, position, ty).get_operation(),
                dest,
            )
        }
        MirInstr::SimdInsert {
            dest,
            value,
            element,
            index,
        } => {
            let ty = typed(ctx, dest)?;
            let vector = body.operand(*value)?;
            let (element, position) = (body.operand(*element)?, body.operand(*index)?);
            (
                InsertElementOp::new(ctx, vector, element, position, ty).get_operation(),
                dest,
            )
        }
        MirInstr::SimdReduce { dest, value, op } => {
            let ty = typed(ctx, dest)?;
            let vector = body.operand(*value)?;
            let op = match op {
                SimdReduction::And => ReduceAndOp::new(ctx, vector, ty).get_operation(),
                SimdReduction::Or => ReduceOrOp::new(ctx, vector, ty).get_operation(),
            };
            (op, dest)
        }
        other => return input_err_noloc!("{}", body.refusal(other)),
    };
    define_results(ctx, body, op, std::slice::from_ref(dest))
}

/// The op standing for the compile-time `instruction`: a rebind's
/// `kgen.rebind`, an assertion's `kgen.param_assert`, and a construction's
/// `mojito` gap, its keyword arguments and then a pack element's register
/// its operands.
fn import_comptime_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let typed = |ctx: &Context, dest: &Reg| register_type(ctx, body.name, body.function, *dest);
    let (op, dest) = match instruction {
        MirInstr::Rebind { dest, value } => {
            let ty = typed(ctx, dest)?;
            let value = body.operand(*value)?;
            (RebindOp::new(ctx, value, ty).get_operation(), Some(dest))
        }
        MirInstr::ComptimeAssert {
            value,
            message,
            spliced,
        } => {
            let (cond, message) = import_assertion(ctx, value, message.as_ref())?;
            (
                ParamAssertOp::new(ctx, cond, message, *spliced).get_operation(),
                None,
            )
        }
        other => return input_err_noloc!("{}", body.refusal(other)),
    };
    define_results(ctx, body, op, dest.map_or(&[], std::slice::from_ref))
}

/// The op standing for the lifecycle-family `instruction`: a copy's or a
/// move's one result typed by its register ([`crate::mojito::lifecycle`]),
/// each naming the member MIR's site names. A site naming its member in a
/// lowered body is refused, as MIR's verifier refuses it: drop
/// elaboration called it.
fn import_lifecycle_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let name = body.name;
    let (op, dest) = match instruction {
        MirInstr::CopyValue {
            constructor: Some(member),
            ..
        }
        | MirInstr::MoveValue {
            constructor: Some(member),
            ..
        }
        | MirInstr::Drop {
            destructor: Some(member),
            ..
        } if body.function.is_lowered_only() => {
            return input_err_noloc!(
                "a lifecycle site of `{name}` names `{member}`, which drop elaboration calls"
            );
        }
        MirInstr::CopyValue {
            dest,
            value,
            constructor,
        } => {
            let ty = register_type(ctx, name, body.function, *dest)?;
            let value = body.operand(*value)?;
            let member = member_symbol(ctx, body, constructor.as_ref())?;
            let op = ValueCopyOp::named(ctx, value, ty, member).get_operation();
            (op, std::slice::from_ref(dest))
        }
        MirInstr::MoveValue {
            dest,
            value,
            constructor,
        } => {
            let ty = register_type(ctx, name, body.function, *dest)?;
            let value = body.operand(*value)?;
            let member = member_symbol(ctx, body, constructor.as_ref())?;
            let op = ValueMoveOp::named(ctx, value, ty, member).get_operation();
            (op, std::slice::from_ref(dest))
        }
        MirInstr::Drop { reg, destructor } => {
            let value = body.operand(*reg)?;
            let member = member_symbol(ctx, body, destructor.as_ref())?;
            (
                DropRegOp::named(ctx, value, member).get_operation(),
                &[][..],
            )
        }
        other => return input_err_noloc!("{}", body.refusal(other)),
    };
    define_results(ctx, body, op, dest)
}

/// The op standing for the destruction or ownership-marker `instruction`
/// of a body keeping its slots: a `mojito.destroy` of a slot or a place,
/// naming the destructor MIR's names; a `lit.ownership.mark_initialized`
/// or `lit.ownership.mark_destroyed` of a place, after its steps, or the
/// latter of a slot for a `consume.var`; or a `mojito.pointer_take` or
/// `mojito.pointer_destroy`, its result typed by its register and its
/// element carried ([`crate::lit::ownership`], [`crate::mojito::lifecycle`]).
fn import_ownership_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let (op, dest) = match instruction {
        MirInstr::DropVar { var, destructor } => {
            let slot = body.slot(*var)?;
            let member = member_symbol(ctx, body, destructor.as_ref())?;
            return Ok(DestroyOp::new(ctx, slot, None, member).get_operation());
        }
        MirInstr::DropPlace { place, destructor } => {
            let member = member_symbol(ctx, body, destructor.as_ref())?;
            let (reference, place) = body.place(ctx, place)?;
            return Ok(DestroyOp::new(ctx, reference, Some(place), member).get_operation());
        }
        MirInstr::ConsumeVar { var } => {
            let slot = body.slot(*var)?;
            return Ok(MarkDestroyedOp::new(ctx, slot, None).get_operation());
        }
        MirInstr::MarkInitialized { place } => {
            let (reference, place) = body.place(ctx, place)?;
            return Ok(MarkInitializedOp::new(ctx, reference, place).get_operation());
        }
        MirInstr::MarkDestroyed { place } => {
            let (reference, place) = body.place(ctx, place)?;
            return Ok(MarkDestroyedOp::new(ctx, reference, Some(place)).get_operation());
        }
        MirInstr::PointerStorageTake {
            dest,
            pointer,
            index,
            element,
        } => {
            let ty = register_type(ctx, body.name, body.function, *dest)?;
            let (pointer, index) = (body.operand(*pointer)?, body.operand(*index)?);
            let element = import_type(ctx, element)?;
            let op = PointerTakeOp::new(ctx, pointer, index, element, ty);
            (op.get_operation(), dest)
        }
        MirInstr::PointerStorageDestroy {
            dest,
            pointer,
            index,
            element,
            destructor,
        } => {
            let ty = register_type(ctx, body.name, body.function, *dest)?;
            let (pointer, index) = (body.operand(*pointer)?, body.operand(*index)?);
            let element = import_type(ctx, element)?;
            let member = member_symbol(ctx, body, destructor.as_ref())?;
            let op = PointerDestroyOp::new(ctx, pointer, index, element, ty, member);
            (op.get_operation(), dest)
        }
        other => return input_err_noloc!("{}", body.refusal(other)),
    };
    define_results(ctx, body, op, std::slice::from_ref(dest))
}

/// The op standing for the aggregate-family `instruction`, its one result
/// typed by its register. A `field.get` is the `mojito.field_get` gap and
/// a `closure.make` the `mojito.closure_make` gap; a closure still holding
/// its captured places, `lower-memory`'s input, is refused.
fn import_aggregate_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let typed = |ctx: &Context, dest: &Reg| register_type(ctx, body.name, body.function, *dest);
    let (op, dest) = match instruction {
        MirInstr::MakeStruct { dest, fields } => {
            let ty = typed(ctx, dest)?;
            let fields = body.operands(fields)?;
            (StructCreateOp::new(ctx, fields, ty).get_operation(), dest)
        }
        MirInstr::StructExtract { dest, base, index } => {
            let ty = typed(ctx, dest)?;
            let base = body.operand(*base)?;
            let index = import_constant(ctx, index, IndexType::get(ctx).into())?;
            (
                StructExtractOp::new(ctx, base, index, ty).get_operation(),
                dest,
            )
        }
        MirInstr::GetField { dest, base, field } => {
            let ty = typed(ctx, dest)?;
            let base = body.operand(*base)?;
            (FieldGetOp::new(ctx, base, field, ty).get_operation(), dest)
        }
        MirInstr::StructConcat { dest, structs } => {
            let ty = typed(ctx, dest)?;
            let structs = body.operands(structs)?;
            (StructConcatOp::new(ctx, structs, ty).get_operation(), dest)
        }
        MirInstr::LoadIndirect { dest, pack } => {
            let ty = typed(ctx, dest)?;
            let pack = body.operand(*pack)?;
            (
                StructLoadIndirectOp::new(ctx, pack, ty).get_operation(),
                dest,
            )
        }
        MirInstr::MakeClosure {
            dest,
            function,
            captures,
            captured,
            arguments,
        } => {
            if !captures.is_empty() {
                return input_err_noloc!(
                    "`{}`'s closure of `{function}` captures places, `lower-memory`'s input",
                    body.name
                );
            }
            let ty = typed(ctx, dest)?;
            let callee = FuncSymbolAttr {
                symbol: function.as_str().to_string(),
                arguments: import_ty_args(ctx, arguments)?,
                signature: body.callees.signature(ctx, body.name, function.as_str())?,
            };
            let captured = body.operands(captured)?;
            (
                ClosureMakeOp::new(ctx, callee, captured, ty).get_operation(),
                dest,
            )
        }
        MirInstr::MakeTuple {
            dest,
            elems,
            element_types,
        } => {
            let ty = typed(ctx, dest)?;
            if let Some(types) = element_types
                && body.function.reg_types.get(&dest.0)
                    != Some(&TyKind::Tuple(types.clone()).into())
            {
                return input_err_noloc!(
                    "`{}`'s tuple %r{} is typed other than its elements",
                    body.name,
                    dest.0
                );
            }
            let elems = body.operands(elems)?;
            let op = StructCreateOp::new(ctx, elems, ty).get_operation();
            op.deref_mut(ctx).attributes.set(
                ATTR_KEY_MOJITO_TUPLE_MAKE.clone(),
                TupleMakeAttr {
                    typed: element_types.is_some(),
                },
            );
            (op, dest)
        }
        MirInstr::Index {
            dest,
            base,
            index,
            call: None,
            intrinsic: Some(intrinsic),
        } => {
            let ty = typed(ctx, dest)?;
            let (base, index) = (body.operand(*base)?, body.operand(*index)?);
            let intrinsic = PayloadIntrinsic::import(*intrinsic);
            (
                StorageGetOp::new(ctx, base, index, intrinsic, ty).get_operation(),
                dest,
            )
        }
        other => return input_err_noloc!("{}", body.refusal(other)),
    };
    define_results(ctx, body, op, std::slice::from_ref(dest))
}

/// The op standing for the slot or place `instruction`
/// ([`crate::lit::var`]): a `mojito.var_declare` of its slot, a
/// `lit.ref.store` defining it, or a `lit.ref.load` or `lit.load.consume`
/// using it, each carrying the form it is; or a `lit.ref.load`,
/// `lit.load.consume`, or `lit.ref.store` of a place, after its steps.
fn import_slot_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let typed = |ctx: &Context, dest: &Reg| register_type(ctx, body.name, body.function, *dest);
    let (op, dest) = match instruction {
        MirInstr::DeclareVar { var } => {
            let slot = body.slot(*var)?;
            return Ok(VarDeclareOp::new(ctx, slot).get_operation());
        }
        MirInstr::DefVar {
            var,
            src,
            binding_ty,
            in_place,
        } => {
            let (value, slot) = (body.operand(*src)?, body.slot(*var)?);
            let access = Access::Store(VarStoreAttr {
                binding_ty: optional_type(ctx, binding_ty.as_ref())?,
                in_place: *in_place,
            });
            return Ok(RefStoreOp::new(ctx, value, slot, Some(access)).get_operation());
        }
        MirInstr::Store { place, src } => {
            let value = body.operand(*src)?;
            let (reference, place) = body.place(ctx, place)?;
            let access = Access::Place(place);
            return Ok(RefStoreOp::new(ctx, value, reference, Some(access)).get_operation());
        }
        MirInstr::UseVar {
            dest,
            var,
            mode,
            constructor,
        } => {
            let (ty, slot) = (typed(ctx, dest)?, body.slot(*var)?);
            let access = Access::Use(VarUseAttr {
                mode: PayloadUseMode::import(*mode),
                constructor: optional_name(constructor.as_ref().map(SymbolRef::as_str)),
            });
            let op = if mode.moves() {
                LoadConsumeOp::new(ctx, slot, access, ty).get_operation()
            } else {
                RefLoadOp::new(ctx, slot, Some(access), ty).get_operation()
            };
            (op, dest)
        }
        MirInstr::LoadPlace { dest, place } | MirInstr::MovePlace { dest, place } => {
            let ty = typed(ctx, dest)?;
            let (reference, place) = body.place(ctx, place)?;
            let access = Access::Place(place);
            let op = if matches!(instruction, MirInstr::MovePlace { .. }) {
                LoadConsumeOp::new(ctx, reference, access, ty).get_operation()
            } else {
                RefLoadOp::new(ctx, reference, Some(access), ty).get_operation()
            };
            (op, dest)
        }
        other => return input_err_noloc!("{}", body.refusal(other)),
    };
    define_results(ctx, body, op, std::slice::from_ref(dest))
}

/// The op standing for the reference or loan `instruction`: a place's
/// reference after its steps, retyped by a `mojito.ref_make`; a
/// `lit.ref.load` or `lit.ref.store` through a reference register,
/// carrying no access; a `lit.ownership.use` of a slot kept live; a
/// `lit.ref.pack.create` or `lit.ref.pack.concat`; or a
/// `mojito.loans_establish` or `mojito.interiors_invalidate`
/// ([`crate::mojito::loan`]) after its loans' steps.
fn import_reference_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let typed = |ctx: &Context, dest: &Reg| register_type(ctx, body.name, body.function, *dest);
    let path = |ctx: &Context, path: &[mojito_types::origin::OriginSeg]| {
        path.iter()
            .map(|segment| PayloadSeg::import(ctx, segment))
            .collect::<Result<Vec<_>>>()
    };
    let (op, dest) = match instruction {
        MirInstr::MakeRef { dest, place } => {
            let ty = typed(ctx, dest)?;
            let (reference, place) = body.place(ctx, place)?;
            (
                RefMakeOp::new(ctx, reference, place, ty).get_operation(),
                dest,
            )
        }
        MirInstr::ReadRef { dest, reference } => {
            let (ty, reference) = (typed(ctx, dest)?, body.operand(*reference)?);
            (
                RefLoadOp::new(ctx, reference, None, ty).get_operation(),
                dest,
            )
        }
        MirInstr::WriteRef { reference, value } => {
            let (reference, value) = (body.operand(*reference)?, body.operand(*value)?);
            return Ok(RefStoreOp::new(ctx, value, reference, None).get_operation());
        }
        MirInstr::KeepAlive { var } => {
            let slot = body.slot(*var)?;
            return Ok(OwnershipUseOp::new(ctx, slot).get_operation());
        }
        MirInstr::MakeRefPack { dest, elems } => {
            let (ty, elems) = (typed(ctx, dest)?, body.operands(elems)?);
            (RefPackCreateOp::new(ctx, elems, ty).get_operation(), dest)
        }
        MirInstr::ConcatRefPack { dest, packs } => {
            let (ty, packs) = (typed(ctx, dest)?, body.operands(packs)?);
            (RefPackConcatOp::new(ctx, packs, ty).get_operation(), dest)
        }
        MirInstr::EstablishLoans {
            reference,
            loans,
            marker,
            dest_interior,
        } => {
            let (ty, reference) = (typed(ctx, marker)?, body.slot(*reference)?);
            let (mut places, mut roots, mut payloads) = (Vec::new(), Vec::new(), Vec::new());
            for loan in loans {
                let (place, kept) = body.place(ctx, &loan.place)?;
                places.push(place);
                let interior = match &loan.interior {
                    Some(interior) => {
                        roots.push(body.slot(interior.root)?);
                        OptionalPath::Some(path(ctx, &interior.path)?)
                    }
                    None => OptionalPath::Absent,
                };
                payloads.push(PayloadLoan {
                    mutable: loan.mutable,
                    shared: loan.shared,
                    setup: loan.setup,
                    root_ty: kept.root_ty,
                    ty: kept.ty,
                    through: kept.through,
                    interior,
                });
            }
            let dest_interior = match dest_interior {
                Some(interior) => {
                    roots.push(body.slot(interior.root)?);
                    OptionalPath::Some(path(ctx, &interior.path)?)
                }
                None => OptionalPath::Absent,
            };
            let loans = LoansAttr {
                loans: payloads,
                dest_interior,
            };
            let op = LoansEstablishOp::new(ctx, reference, places, roots, loans, ty);
            (op.get_operation(), marker)
        }
        MirInstr::InvalidateInteriors {
            base,
            except,
            include_base_generation,
            marker,
        } => {
            let (ty, root) = (typed(ctx, marker)?, body.slot(base.root)?);
            let except = except.map(|var| body.slot(var)).transpose()?;
            let invalidate = InvalidateAttr {
                path: path(ctx, &base.path)?,
                include_base_generation: *include_base_generation,
            };
            let op = InteriorsInvalidateOp::new(ctx, root, except, invalidate, ty);
            (op.get_operation(), marker)
        }
        other => return input_err_noloc!("{}", body.refusal(other)),
    };
    define_results(ctx, body, op, std::slice::from_ref(dest))
}

/// The op standing for the array-family `instruction`, its `pop` array op
/// ([`crate::pop::array`]), its one result typed by its register and a
/// read's or a replace's index a constant typed `index`.
fn import_array_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let typed = |ctx: &Context, dest: &Reg| register_type(ctx, body.name, body.function, *dest);
    let (op, dest) = match instruction {
        MirInstr::MakeArray { dest, elems } => {
            let ty = typed(ctx, dest)?;
            let elems = body.operands(elems)?;
            (ArrayCreateOp::new(ctx, elems, ty).get_operation(), dest)
        }
        MirInstr::ArrayRepeat { dest, value } => {
            let ty = typed(ctx, dest)?;
            let value = body.operand(*value)?;
            (
                ArrayRepeatOp::new(ctx, vec![value], ty).get_operation(),
                dest,
            )
        }
        MirInstr::ArrayGet { dest, array, index } => {
            let ty = typed(ctx, dest)?;
            let array = body.operand(*array)?;
            let index = import_constant(ctx, index, IndexType::get(ctx).into())?;
            (ArrayGetOp::new(ctx, array, index, ty).get_operation(), dest)
        }
        MirInstr::ArrayReplace {
            dest,
            array,
            value,
            index,
        } => {
            let ty = typed(ctx, dest)?;
            let value = body.operand(*value)?;
            let array = body.operand(*array)?;
            let index = import_constant(ctx, index, IndexType::get(ctx).into())?;
            (
                ArrayReplaceOp::new(ctx, value, array, index, ty).get_operation(),
                dest,
            )
        }
        other => return input_err_noloc!("{}", body.refusal(other)),
    };
    define_results(ctx, body, op, std::slice::from_ref(dest))
}

/// The op standing for the scalar-family `instruction`, its one result
/// typed by its register. An operator over `index` registers is MLIR's
/// `index` op, and over `!kgen.simd` lanes its `pop` op; a truth test is
/// the `mojito.scalar_truth` gap, and a `scalar.cast` to any other type
/// (which the emitter never emits) is refused; a raising
/// operator, an operator no op computes, and a `pop div` (MIR's
/// `binary /`, which no lowering spells as a `pop`) are refused.
fn import_scalar_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let name = body.name;
    let typed = |ctx: &Context, dest: &Reg| register_type(ctx, name, body.function, *dest);
    let over_index = |reg: &Reg| {
        body.function
            .reg_types
            .get(&reg.0)
            .is_some_and(|ty| matches!(ty.kind(), TyKind::Index))
    };
    let flags = |ctx: &Context, fastmath: Option<&Const>| {
        fastmath
            .map(|flags| import_constant(ctx, flags, DeferredType::get(ctx).into()))
            .transpose()
    };
    let refuse = |what: String| input_err_noloc!("`{name}`'s {what}");
    let (op, dest) = match instruction {
        MirInstr::BinOp {
            op,
            dest,
            a,
            b,
            resolved,
            raises,
            refined_bound,
            fastmath,
        } => {
            if raises.is_some() {
                return refuse(format!("`binary {}` raises", op.symbol()));
            }
            let ty = typed(ctx, dest)?;
            let operands = (body.operand(*a)?, body.operand(*b)?);
            let flags = flags(ctx, fastmath.as_ref())?;
            let op = binary_op(
                ctx,
                (*op, name),
                operands,
                ty,
                (resolved.as_ref(), refined_bound.as_deref()),
                (over_index(a), flags),
            )?;
            (op, dest)
        }
        MirInstr::UnOp {
            op,
            dest,
            a,
            raises,
        } => {
            if raises.is_some() {
                return refuse(format!("`unary {}` raises", op.symbol()));
            }
            let ty = typed(ctx, dest)?;
            let operand = body.operand(*a)?;
            (
                unary_op(ctx, (*op, name), operand, ty, over_index(a))?,
                dest,
            )
        }
        MirInstr::Pop {
            dest,
            op,
            operands,
            fastmath,
        } => {
            let ty = typed(ctx, dest)?;
            let values = body.operands(operands)?;
            let flags = flags(ctx, fastmath.as_ref())?;
            (pop_op(ctx, (*op, name), values, ty, flags)?, dest)
        }
        MirInstr::ScalarCast {
            dest,
            value,
            target,
        } => {
            if *target != ScalarConversion::Bool {
                return refuse(format!(
                    "`scalar.cast` converts to `{}`, where the emitter emits only the truth test",
                    target.name()
                ));
            }
            let ty = typed(ctx, dest)?;
            let value = body.operand(*value)?;
            (ScalarTruthOp::new(ctx, value, ty).get_operation(), dest)
        }
        MirInstr::BuiltinCast { dest, value } => {
            let ty = typed(ctx, dest)?;
            let to_builtin = body
                .function
                .reg_types
                .get(&value.0)
                .is_some_and(|ty| matches!(ty.kind(), TyKind::KgenSimd { .. }));
            let value = body.operand(*value)?;
            (builtin_cast(ctx, value, ty, to_builtin), dest)
        }
        MirInstr::Select {
            dest,
            condition,
            on_true,
            on_false,
        } => {
            let ty = typed(ctx, dest)?;
            let values = body.operands(&[*condition, *on_true, *on_false])?;
            (SelectOp::new(ctx, values, ty).get_operation(), dest)
        }
        other => return input_err_noloc!("{}", body.refusal(other)),
    };
    define_results(ctx, body, op, std::slice::from_ref(dest))
}

/// The `index` op computing `op` over `lhs` and `rhs`; `None` for an
/// operator MIR's admitted `index` ops do not lower to.
fn import_index_binary(
    ctx: &mut Context,
    op: InfixOp,
    lhs: Value,
    rhs: Value,
    result: TypeHandle,
) -> Option<Ptr<Operation>> {
    let compare = |predicate| PayloadIndexPred::import(predicate);
    Some(match op {
        InfixOp::Add => IndexAddOp::new(ctx, lhs, rhs, result).get_operation(),
        InfixOp::Sub => IndexSubOp::new(ctx, lhs, rhs, result).get_operation(),
        InfixOp::Mul => IndexMulOp::new(ctx, lhs, rhs, result).get_operation(),
        InfixOp::Div => IndexDivSOp::new(ctx, lhs, rhs, result).get_operation(),
        InfixOp::BitAnd => IndexAndOp::new(ctx, lhs, rhs, result).get_operation(),
        InfixOp::Shr => IndexShrSOp::new(ctx, lhs, rhs, result).get_operation(),
        other => {
            let predicate = compare(infix_predicate(other)?);
            IndexCmpOp::new(ctx, predicate, lhs, rhs, result).get_operation()
        }
    })
}

/// The `pop` op computing `op` over `lhs` and `rhs` under `flags`; `None`
/// for an operator no `pop` op computes, or flags on one that takes none.
pub(crate) fn import_pop_binary(
    ctx: &mut Context,
    op: InfixOp,
    lhs: Value,
    rhs: Value,
    result: TypeHandle,
    flags: Option<crate::kgen::constant::Constant>,
) -> Option<Ptr<Operation>> {
    let operands = vec![lhs, rhs];
    macro_rules! pop {
        ($op:ident) => {
            $op::new(ctx, operands, result).get_operation()
        };
    }
    let op = match op {
        InfixOp::Add => pop!(AddOp),
        InfixOp::Sub => pop!(SubOp),
        InfixOp::Mul => pop!(MulOp),
        _ if flags.is_some() => return None,
        InfixOp::Div => pop!(DivOp),
        InfixOp::FloorDiv => pop!(FloorDivOp),
        InfixOp::Shl => pop!(ShlOp),
        InfixOp::Shr => pop!(ShrOp),
        InfixOp::BitAnd => pop!(SimdAndOp),
        InfixOp::BitOr => pop!(SimdOrOp),
        InfixOp::BitXor => pop!(SimdXorOp),
        other => {
            let predicate = PayloadCmpPred::import(infix_predicate(other)?)?;
            CmpOp::compare(ctx, predicate, lhs, rhs, result).get_operation()
        }
    };
    if let Some(flags) = flags {
        set_fastmath(ctx, op, flags);
    }
    Some(op)
}

/// The compare predicate of the compare operator `op`.
const fn infix_predicate(op: InfixOp) -> Option<CmpPredicate> {
    Some(match op {
        InfixOp::Eq => CmpPredicate::Eq,
        InfixOp::Ne => CmpPredicate::Ne,
        InfixOp::Lt => CmpPredicate::Lt,
        InfixOp::Le => CmpPredicate::Le,
        InfixOp::Gt => CmpPredicate::Gt,
        InfixOp::Ge => CmpPredicate::Ge,
        _ => return None,
    })
}

/// The op standing for the memory-family `instruction`, its result typed
/// by its register. A `pointer.convert` from a reference to the
/// `!kgen.pointer` it is is `lit.ref_to_pointer`, and any other the
/// `mojito.pointer_convert` gap; a `pop.global_constant`'s value is typed
/// as its result's element.
fn import_memory_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let typed = |ctx: &Context, dest: &Reg| register_type(ctx, body.name, body.function, *dest);
    let (op, dest) = match instruction {
        // A named variable's allocation is located at a `NameLoc` of its
        // name around its span's location, which only export reads.
        MirInstr::StackAllocation { dest, name } => {
            let ty = typed(ctx, dest)?;
            let op = StackAllocationOp::new(ctx, ty).get_operation();
            let op = define_results(ctx, body, op, std::slice::from_ref(dest))?;
            if let Some(name) = name {
                let child_loc = Box::new(op.deref(ctx).loc().clone());
                op.deref_mut(ctx).set_loc(Location::Named {
                    name: name.clone(),
                    child_loc,
                });
            }
            return Ok(op);
        }
        MirInstr::StackAllocLifetimeStart { values }
        | MirInstr::StackAllocLifetimeEnd { values } => {
            let values = values
                .iter()
                .map(|value| body.operand(*value))
                .collect::<Result<Vec<_>>>()?;
            let op = match instruction {
                MirInstr::StackAllocLifetimeStart { .. } => {
                    StackAllocLifetimeStartOp::new(ctx, values).get_operation()
                }
                _ => StackAllocLifetimeEndOp::new(ctx, values).get_operation(),
            };
            return define_results(ctx, body, op, &[]);
        }
        MirInstr::PopLoad { dest, pointer } => {
            let ty = typed(ctx, dest)?;
            let address = body.operand(*pointer)?;
            (LoadOp::new(ctx, address, ty).get_operation(), dest)
        }
        MirInstr::GlobalConstant { dest, value } => {
            let ty = typed(ctx, dest)?;
            let constant = GlobalConstantOp::import_value(ctx, value, ty)?;
            (
                GlobalConstantOp::new(ctx, constant, ty).get_operation(),
                dest,
            )
        }
        MirInstr::PopStore { value, pointer } => {
            let value = body.operand(*value)?;
            let address = body.operand(*pointer)?;
            let op = StoreOp::new(ctx, value, address).get_operation();
            return define_results(ctx, body, op, &[]);
        }
        MirInstr::StructGep {
            dest,
            container,
            index,
        } => {
            let ty = typed(ctx, dest)?;
            let container = body.operand(*container)?;
            let index = GepIndex::import(ctx, index)?;
            (
                StructGepOp::new(ctx, container, index, ty).get_operation(),
                dest,
            )
        }
        MirInstr::ArrayGep { dest, array, index } => {
            let ty = typed(ctx, dest)?;
            let array = body.operand(*array)?;
            let index = body.operand(*index)?;
            (ArrayGepOp::new(ctx, array, index, ty).get_operation(), dest)
        }
        MirInstr::PointerBitcast { dest, value } => {
            let ty = typed(ctx, dest)?;
            let value = body.operand(*value)?;
            (PointerBitcastOp::new(ctx, value, ty).get_operation(), dest)
        }
        MirInstr::PointerConvert { dest, value } => {
            let ty = typed(ctx, dest)?;
            let value = body.operand(*value)?;
            (pointer_conversion(ctx, value, ty), dest)
        }
        other => return input_err_noloc!("{}", body.refusal(other)),
    };
    define_results(ctx, body, op, std::slice::from_ref(dest))
}

/// The op standing for the variant-family `instruction`, its one result
/// typed by its register: upstream's `pop.variant.bitcast`,
/// `pop.variant.discr_gep`, `kgen.variant.create`, `kgen.variant.is`, and
/// `kgen.variant.get`, and the `mojito.variant_tag`,
/// `mojito.variant_take`, and `mojito.variant_copy` gaps
/// ([`crate::mojito::variant`]). A `variant.make` whose register is not
/// the variant of its alternatives is refused, as its op's result type is
/// its alternatives.
fn import_variant_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let typed = |ctx: &Context, dest: &Reg| register_type(ctx, body.name, body.function, *dest);
    let (op, dest) = match instruction {
        MirInstr::VariantBitcast {
            dest,
            variant,
            index,
        } => {
            let ty = typed(ctx, dest)?;
            let variant = body.operand(*variant)?;
            let index = GepIndex::import(ctx, index)?;
            (
                VariantBitcastOp::new(ctx, variant, index, ty).get_operation(),
                dest,
            )
        }
        MirInstr::VariantDiscrGep { dest, variant } => {
            let ty = typed(ctx, dest)?;
            let variant = body.operand(*variant)?;
            (
                VariantDiscrGepOp::new(ctx, variant, ty).get_operation(),
                dest,
            )
        }
        MirInstr::VariantTag { dest, variant } => {
            let ty = typed(ctx, dest)?;
            let variant = body.operand(*variant)?;
            (VariantTagOp::new(ctx, variant, ty).get_operation(), dest)
        }
        MirInstr::MakeVariant {
            dest,
            alternatives,
            index,
            value,
            constructor,
        } => {
            let built: Ty = TyKind::Variant(alternatives.clone()).into();
            if body.function.reg_types.get(&dest.0) != Some(&built) {
                return input_err_noloc!(
                    "`{}`'s `variant.make` into %r{} is not typed {built}, the variant of its alternatives",
                    body.name,
                    dest.0
                );
            }
            let ty = typed(ctx, dest)?;
            let payload = body.operand(*value)?;
            let index = GepIndex::import(ctx, index)?;
            let moved_by = member_symbol(ctx, body, constructor.as_ref())?;
            (
                VariantCreateOp::new(ctx, payload, index, moved_by, ty).get_operation(),
                dest,
            )
        }
        MirInstr::VariantIs {
            dest,
            variant,
            index,
        } => {
            let ty = typed(ctx, dest)?;
            let variant = body.operand(*variant)?;
            let index = GepIndex::import(ctx, index)?;
            (
                VariantIsOp::new(ctx, variant, index, ty).get_operation(),
                dest,
            )
        }
        MirInstr::VariantGet {
            dest,
            variant,
            index,
        } => {
            let ty = typed(ctx, dest)?;
            let variant = body.operand(*variant)?;
            let index = GepIndex::import(ctx, index)?;
            (
                VariantGetOp::new(ctx, variant, index, ty).get_operation(),
                dest,
            )
        }
        MirInstr::VariantTake {
            dest,
            variant,
            index,
        } => {
            let ty = typed(ctx, dest)?;
            let variant = body.operand(*variant)?;
            let index = GepIndex::import(ctx, index)?;
            (
                VariantTakeOp::new(ctx, variant, index, ty).get_operation(),
                dest,
            )
        }
        MirInstr::VariantCopy {
            dest,
            variant,
            index,
            constructor,
        } => {
            let ty = typed(ctx, dest)?;
            let variant = body.operand(*variant)?;
            let index = GepIndex::import(ctx, index)?;
            let copied_by = member_symbol(ctx, body, constructor.as_ref())?;
            (
                VariantCopyOp::new(ctx, variant, index, copied_by, ty).get_operation(),
                dest,
            )
        }
        other => return input_err_noloc!("{}", body.refusal(other)),
    };
    define_results(ctx, body, op, std::slice::from_ref(dest))
}

/// The `mojito_constructor` or `mojito_destructor` standing for the
/// lifecycle `member` a variant or lifecycle op runs, typed by its
/// declaration as a call's callee is; `None` when the op names none.
fn member_symbol(
    ctx: &Context,
    body: &mut BodyImport<'_, '_>,
    member: Option<&SymbolRef>,
) -> Result<Option<FuncSymbolAttr>> {
    member
        .map(|member| {
            Ok(FuncSymbolAttr {
                symbol: member.as_str().to_string(),
                arguments: Vec::new(),
                signature: body.callees.signature(ctx, body.name, member.as_str())?,
            })
        })
        .transpose()
}

/// The op standing for the constant-family `instruction`, its one result
/// typed by its register.
fn import_constant_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let (op, dest) = match instruction {
        MirInstr::Const { dest, k } => {
            let ty = register_type(ctx, body.name, body.function, *dest)?;
            let constant = import_constant(ctx, k, ty)?;
            (
                ParamConstantOp::new(ctx, constant, ty).get_operation(),
                dest,
            )
        }
        MirInstr::MaterializeLiteral {
            dest,
            value,
            target,
        } => {
            let ty = register_type(ctx, body.name, body.function, *dest)?;
            if import_type(ctx, target)? != ty {
                return input_err_noloc!(
                    "`{}` materializes a literal at {target} into %r{}, typed otherwise (R1958)",
                    body.name,
                    dest.0
                );
            }
            let literal = body.operand(*value)?;
            (
                LiteralMaterializeOp::new(ctx, literal, ty).get_operation(),
                dest,
            )
        }
        MirInstr::StoreToMem { dest, src } => {
            let ty = register_type(ctx, body.name, body.function, *dest)?;
            let value = body.operand(*src)?;
            (StoreToMemOp::new(ctx, value, ty).get_operation(), dest)
        }
        MirInstr::IsRunInComptimeInterpreter { dest } => {
            let ty = register_type(ctx, body.name, body.function, *dest)?;
            (
                IsRunInComptimeInterpreterOp::new(ctx, ty).get_operation(),
                dest,
            )
        }
        MirInstr::SourceLoc {
            dest,
            inline_count,
            location,
        } => {
            let ty = register_type(ctx, body.name, body.function, *dest)?;
            let count = import_constant(ctx, inline_count, IndexType::get(ctx).into())?;
            // A site whose chain no inliner built is its register's span,
            // which the round trip leaves to the op's location. MIR counts no
            // frame inlining added: each beyond the first site is one, a
            // lower bound, since a `nodebug` splice put one site in place
            // of the chain, so the op folds no earlier than upstream's.
            let sites = SourceSitesAttr::import(location, body.crossing.locate);
            let frames = location.len().saturating_sub(1) as u64;
            (
                SourceLocOp::new(ctx, count, (sites, frames), ty).get_operation(),
                dest,
            )
        }
        other => return input_err_noloc!("{}", body.refusal(other)),
    };
    define_results(ctx, body, op, std::slice::from_ref(dest))
}

/// Locate `op` by `results` and define each register after its result.
fn define_results(
    ctx: &Context,
    body: &mut BodyImport<'_, '_>,
    op: Ptr<Operation>,
    results: &[Reg],
) -> Result<Ptr<Operation>> {
    let location = body.defining_location(ctx, results);
    op.deref_mut(ctx).set_loc(location);
    for (index, reg) in results.iter().enumerate() {
        let result = op.deref(ctx).get_result(index);
        body.define(ctx, *reg, result)?;
    }
    Ok(op)
}

/// The op standing for the call `instruction`.
fn import_call(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let (op, results, captures) = match instruction {
        MirInstr::Call {
            dest,
            func,
            raises,
            args,
            capture_accesses,
            param_arg_regs,
            receiver,
            instantiated_args,
            spread,
            result,
        } => {
            let (roots, captures) = body.captures(ctx, capture_accesses)?;
            let callee = FuncSymbolAttr {
                symbol: func.0.as_str().to_string(),
                arguments: import_ty_args(ctx, instantiated_args)?,
                signature: body.callees.signature(ctx, body.name, &func.0)?,
            };
            let (param_args, registers) = import_param_args(ctx, param_arg_regs)?;
            let gap = CallAttr {
                receiver: optional_type(ctx, receiver.as_ref())?,
                spread: import_spread(*spread)?,
                param_args,
            };
            let (mut operands, types, results) =
                body.call_values(ctx, &[], args, raises.as_ref(), &registers, Some(*dest))?;
            // The result slot follows the error slot, before the
            // compile-time registers, as upstream's `out` argument follows
            // `__error__`.
            if let Some(slot) = result {
                operands.insert(operands.len() - registers.len(), body.operand(*slot)?);
            }
            operands.extend(roots);
            let op = CallOp::new(ctx, callee, gap, operands, types).get_operation();
            (op, results, captures)
        }
        MirInstr::CallIndirect {
            dest,
            callee,
            resolved,
            raises,
            args,
            capture_accesses,
            param_arg_regs,
            param_decls,
            instantiated_contract,
            instantiated_args,
            spread,
        } => {
            let (roots, captures) = body.captures(ctx, capture_accesses)?;
            let (param_args, registers) = import_param_args(ctx, param_arg_regs)?;
            let gap = CallIndirectAttr {
                resolved: optional_name(resolved.as_deref()),
                param_decls: import_generator(ctx, param_decls, NoneType::get(ctx).into())?,
                instantiated_args: import_ty_args(ctx, instantiated_args)?,
                instantiated_contract: optional_type(ctx, instantiated_contract.as_ref())?,
                spread: import_spread(*spread)?,
                param_args,
            };
            let (mut operands, types, results) = body.call_values(
                ctx,
                &[*callee],
                args,
                raises.as_ref(),
                &registers,
                Some(*dest),
            )?;
            operands.extend(roots);
            let op = CallIndirectOp::new(ctx, gap, operands, types).get_operation();
            (op, results, captures)
        }
        MirInstr::CallParam {
            dest,
            callee,
            recv,
            raises,
            reference_result,
            result_adapter,
            args,
            recv_writes,
            receiver_convention,
            capture_accesses,
            param_arg_regs,
            param_decls,
            instantiated_args,
            spread,
        } => {
            let (roots, captures) = body.captures(ctx, capture_accesses)?;
            if let Some(reference) = reference_result {
                let expected = Ty::new(TyKind::Ref((**reference).clone()));
                if body.function.reg_types.get(&dest.0) != Some(&expected) {
                    return input_err_noloc!(
                        "`{}`'s witness call of `{}` returns a reference other than %r{}'s type",
                        body.name,
                        callee.requirement,
                        dest.0
                    );
                }
            }
            let witness = GetWitnessAttr {
                type_value: import_type(ctx, &callee.ty)?,
                trait_symbol: callee.trait_name.clone(),
                witness_name: callee.requirement.to_string(),
                signature: body.callees.witness_signature(ctx, body.name, callee)?,
            };
            let (param_args, registers) = import_param_args(ctx, param_arg_regs)?;
            let gap = CallParamAttr {
                receiver: recv.is_some(),
                refresult: reference_result.is_some(),
                result_adapter: PayloadResultAdapter::import(result_adapter.as_deref()),
                recv_writes: *recv_writes,
                receiver_convention: OptionalConvention::import(*receiver_convention),
                param_decls: import_generator(ctx, param_decls, NoneType::get(ctx).into())?,
                instantiated_args: import_ty_args(ctx, instantiated_args)?,
                spread: import_spread(*spread)?,
                param_args,
            };
            let (mut operands, types, results) = body.call_values(
                ctx,
                recv.as_slice(),
                args,
                raises.as_ref(),
                &registers,
                Some(*dest),
            )?;
            operands.extend(roots);
            let op = CallParamOp::new(ctx, witness, gap, operands, types).get_operation();
            (op, results, captures)
        }
        MirInstr::MethodCall {
            dest,
            recv,
            method,
            resolved,
            raises,
            reference_result,
            result_adapter,
            args,
            recv_writes,
            receiver_convention,
            capture_accesses,
            param_arg_regs,
            param_decls,
            instantiated_args,
            spread,
            refined_bound,
        } => {
            let (roots, captures) = body.captures(ctx, capture_accesses)?;
            if let Some(reference) = reference_result {
                let expected = Ty::new(TyKind::Ref((**reference).clone()));
                if body.function.reg_types.get(&dest.0) != Some(&expected) {
                    return input_err_noloc!(
                        "`{}`'s call of `{method}` returns a reference other than %r{}'s type",
                        body.name,
                        dest.0
                    );
                }
            }
            let (param_args, registers) = import_param_args(ctx, param_arg_regs)?;
            let gap = MethodCallAttr {
                method: method.clone(),
                resolved: optional_name(resolved.as_deref()),
                refresult: reference_result.is_some(),
                result_adapter: PayloadResultAdapter::import(result_adapter.as_deref()),
                recv_writes: *recv_writes,
                receiver_convention: OptionalConvention::import(*receiver_convention),
                param_decls: import_generator(ctx, param_decls, NoneType::get(ctx).into())?,
                instantiated_args: import_ty_args(ctx, instantiated_args)?,
                spread: import_spread(*spread)?,
                refined_bound: OptionalBound::import(refined_bound.as_deref()),
                param_args,
            };
            let (mut operands, types, results) = body.call_values(
                ctx,
                &[*recv],
                args,
                raises.as_ref(),
                &registers,
                Some(*dest),
            )?;
            operands.extend(roots);
            let op = CallMethodOp::new(ctx, gap, operands, types).get_operation();
            (op, results, captures)
        }
        other => return input_err_noloc!("{}", body.refusal(other)),
    };
    if let Some(captures) = captures {
        set_captures(ctx, op, captures);
    }
    define_results(ctx, body, op, &results)
}

/// Region `index` of `op`: one block taking `args`, holding `block`'s ops.
fn import_region<'a>(
    ctx: &mut Context,
    body: &mut BodyImport<'a, '_>,
    op: Ptr<Operation>,
    index: usize,
    args: &[Reg],
    block: &'a MirBlock,
) -> Result<()> {
    let types = body.types(ctx, args)?;
    let into = BasicBlock::new(ctx, None, types);
    let location = body.defining_location(ctx, args);
    into.deref_mut(ctx).set_loc(location);
    into.insert_at_back(op.deref(ctx).get_region(index), ctx);
    for (position, reg) in args.iter().enumerate() {
        let argument = into.deref(ctx).get_argument(position);
        body.define(ctx, *reg, argument)?;
    }
    import_block(ctx, body, block, into)
}

/// The op standing for `terminator`.
fn import_terminator(
    ctx: &mut Context,
    body: &BodyImport<'_, '_>,
    terminator: &MirTerm,
) -> Result<Ptr<Operation>> {
    let plain =
        |ctx: &mut Context, values: &[Reg], new: fn(&mut Context, Vec<Value>) -> Ptr<Operation>| {
            body.operands(values).map(|values| new(ctx, values))
        };
    Ok(match terminator {
        MirTerm::Return(value) => {
            let value = value.map(|reg| body.operand(reg)).transpose()?;
            ReturnOp::new(ctx, value).get_operation()
        }
        MirTerm::Yield(values) => plain(ctx, values, terminator_op::<YieldOp>)?,
        MirTerm::ElifCond { cond, values } => {
            let mut operands = vec![body.operand(*cond)?];
            operands.extend(body.operands(values)?);
            terminator_op::<IfElifCondYieldOp>(ctx, operands)
        }
        MirTerm::Break { label, values } | MirTerm::Continue { label, values } => {
            let op = if matches!(terminator, MirTerm::Break { .. }) {
                plain(ctx, values, terminator_op::<BreakOp>)?
            } else {
                plain(ctx, values, terminator_op::<ContinueOp>)?
            };
            set_label(ctx, op, label.map(loop_label_name));
            op
        }
        MirTerm::ComptimeYield(values) => plain(ctx, values, terminator_op::<ComptimeYieldOp>)?,
        MirTerm::ComptimeBreak(values) => plain(ctx, values, terminator_op::<ComptimeForBreakOp>)?,
        MirTerm::ComptimeContinue(values) => {
            plain(ctx, values, terminator_op::<ComptimeForContinueOp>)?
        }
        MirTerm::MatchNext(values) => plain(ctx, values, terminator_op::<MatchNextOp>)?,
        MirTerm::MatchComplete(values) => plain(ctx, values, terminator_op::<MatchCompleteOp>)?,
        MirTerm::TryYield(values) => plain(ctx, values, terminator_op::<TryYieldOp>)?,
        MirTerm::TryRaise {
            label,
            handler,
            values,
        } => {
            let values = body.operands(values)?;
            TryRaiseOp::new(ctx, *label, *handler, values).get_operation()
        }
        MirTerm::ErrorReturn => terminator_op::<ErrorReturnOp>(ctx, Vec::new()),
        MirTerm::Unreachable => terminator_op::<UnreachableOp>(ctx, Vec::new()),
    })
}

/// A terminator of `T` over `operands`.
fn terminator_op<T: Op>(ctx: &mut Context, operands: Vec<Value>) -> Ptr<Operation> {
    new_op::<T>(ctx, Vec::new(), operands, 0).get_operation()
}

/// Whether `block` only passes `args` on, as upstream's stub `else` does.
fn is_pass_through(block: &MirBlock, args: &[Reg]) -> bool {
    block.instrs.is_empty() && matches!(&block.term, MirTerm::TryYield(values) if values == args)
}

/// Refuse a type or a span `function` keeps for a register no imported
/// value defines, as an MLIR value alone carries its type and location.
fn refuse_unnamed_registers(
    name: &str,
    function: &MirFunction,
    values: &HashMap<u32, Value>,
) -> Result<()> {
    match function
        .reg_types
        .keys()
        .chain(function.spans.0.keys())
        .filter(|reg| !values.contains_key(reg))
        .min()
    {
        Some(reg) => {
            input_err_noloc!("`{name}` keeps the type or span of %r{reg}, which no value defines")
        }
        None => Ok(()),
    }
}

/// The type register `reg` of `function` holds, which an entry register
/// must record.
fn register_type(
    ctx: &Context,
    name: &str,
    function: &MirFunction,
    reg: Reg,
) -> Result<TypeHandle> {
    let Some(ty) = function.reg_types.get(&reg.0) else {
        return input_err_noloc!("`{name}`'s entry register %r{} has no type", reg.0);
    };
    import_type(ctx, ty)
}

fn optional_type(ctx: &Context, ty: Option<&Ty>) -> Result<OptionalType> {
    ty.map_or(Ok(OptionalType::Absent), |ty| {
        import_type(ctx, ty).map(OptionalType::Some)
    })
}
