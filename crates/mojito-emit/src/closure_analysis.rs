//! A body's nested declarations, the closures it declares.
//!
//! Each `def` statement and lambda of a body, the captures the check
//! resolved for it, the storage struct the check declared for a capturing
//! one, and the registry a body resolves a nested binding through, as
//! upstream's `ClosureEmitter` reads a closure's declaration where its
//! body is emitted. The declaration pass declares what it finds
//! ([`crate::declare::nested`]), and [`crate::closures`] emits it.

use mojito_checked::ast_type::{AstType, TableParams};
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::param_list::ParamList;
use mojito_dialect::kgen::pog::VariadicKind;
use mojito_dialect::kgen::types::{FuncType, GeneratorType, StructType as LiteralStructType};
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::origin::mut_cast;
use mojito_dialect::lit::types::{OriginMutSlot, RefType};
use mojito_dialect::mojito::RuntimePackType;
use mojito_dialect::types::{PayloadAddressSpace, PayloadTyArg, dyn_cast};
use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::context::Context;
use pliron::r#type::TypeHandle;
use std::collections::HashMap;
use std::hash::BuildHasher;

use mojito_ast::ast::{ArgConvention, CaptureKind};
use mojito_checked::checked::{
    CheckedClosureStorage, CheckedDef, CheckedNodeId, CheckedStmtId, CheckedStmtOp,
};
use mojito_checked::unit::CheckedBody;
use mojito_common::owner::OwnerId;
use mojito_common::slot::VarId;

use crate::declare::{FieldwiseParameter, SynthesizedMember};
use crate::storage_binders::provisional_origin;

/// A nested `def` lifted to a top-level function: the mangled name it
/// becomes and the enclosing locals it captures.
///
/// A statement-declared body takes its
/// closure's storage ([`Self::storage`]); a lambda's takes its captures as
/// leading reference parameters, its closure value's environment.
#[derive(Clone)]
pub struct NestedInfo {
    pub binding: OwnerId,
    pub source_name: String,
    /// The lifted body every call and closure names: its storage's method
    /// when it has storage ([`ClosureStorage::method`]), else the generator
    /// nested in its enclosing declaration.
    pub mangled: String,
    /// True when this declaration belongs to the function currently being
    /// lowered, so its statement builds the storage or slot later uses
    /// read. An inherited entry is reached through a capture of it, as its
    /// declaration's slot lives in an outer frame.
    pub materialized_here: bool,
    /// The storage struct a capture-list `def` declared by a statement
    /// builds in its slot, as upstream's `ClosureEmitter::emitClosure`
    /// builds `fn::__storage`: the lifted body is its method, taking it as
    /// its `read` `self`, as upstream's `liftClosureIntoMethod` makes it,
    /// and reads each capture through a reference to the field keeping
    /// it. A call by name, or through a sibling capturing it, calls the
    /// method on the storage, and a first-class use makes a closure
    /// capturing it by reference.
    pub storage: Option<ClosureStorage>,
    /// Captured enclosing-local names, in a deterministic (sorted) order shared by
    /// the lifted function's parameter list and every rewritten call site.
    pub captures: Vec<NestedCapture>,
    /// The checker's exact type for the nested `def`'s value, used to type
    /// its slot and closure-value registers: its storage struct when it
    /// has one. `None` only on unchecked paths.
    pub callable_ty: Option<AstType>,
    /// The closure's function type, whose signature a call binds: the
    /// closure trait its storage conforms to
    /// (`CheckedClosureStorage::contract`), else `callable_ty`.
    pub contract: Option<AstType>,
}

/// The `__storage` struct of a capture-list closure.
///
/// It holds one field per capture, in capture order, an owned value for a `var` or moved capture
/// and a `ref` for a reference capture, whose referent a captured
/// sibling's storage is when it has one.
#[derive(Clone)]
pub struct ClosureStorage {
    /// The struct's own `Self` type, `Struct(<lifted>$__storage, binders ++
    /// origins)` with the name the check gave it
    /// (`CheckedClosureStorage::name`): each enclosing binder, then each
    /// origin parameter a reference field refers through, as itself. Its
    /// members take it.
    pub ty: AstType,
    /// The closure's value at its declaration: `ty` with each origin
    /// parameter applied to the origin it captures
    /// (`CheckedClosureStorage::origin_arguments`), as upstream's
    /// `emitClosureInstance` applies the promoted origins.
    pub instance_ty: AstType,
    pub fields: Vec<(String, AstType)>,
    /// The struct's declared list, `ty`'s arguments: the enclosing binders
    /// the closure names, in its fields, its signature, or its body, as the
    /// check collected them (`CheckedClosureUses::binders`), which
    /// [`crate::storage_binders`] moves to its own once its members are
    /// emitted, then the origin parameter each reference field
    /// refers through, already its own. It is a declaration's
    /// ([`mojito_dialect::declaration::StructTypes::param_list`]).
    pub param_list: TypeHandle,
    /// `param_list` declared as the struct's own
    /// (`CheckedClosureUses::parameters`).
    pub parameters: TypeHandle,
    /// The body as the struct's `read`-self method
    /// ([`mojito_symbol::symbol::closure_method_name`]), as upstream's
    /// `liftClosureIntoMethod` makes every closure body.
    pub method: String,
    /// The declaration the check made: whether a call writes it, its
    /// copyability, and its passability (a call passes a register-passable
    /// storage by value, else by address).
    pub declared: CheckedClosureStorage,
}

impl ClosureStorage {
    /// Whether the storage declares binders of its enclosing declarations
    /// as its own, so its members, its method, and every function lifted
    /// from it move their references to them once lowered.
    pub fn moves_binders(&self) -> bool {
        self.param_list != self.parameters
    }

    /// The parameters of its fieldwise `__init__`, which the closure's
    /// declaration calls over its `captures`: one per field, named after
    /// the capture it keeps, a `var` capture's read, a moved one's owned,
    /// and a reference one's a `ref` whose reference the field stores.
    pub fn initializer_parameters<'a>(
        &'a self,
        captures: &'a [NestedCapture],
    ) -> Vec<FieldwiseParameter<'a>> {
        self.fields
            .iter()
            .zip(captures)
            .map(|((field, ty), capture)| FieldwiseParameter {
                field,
                parameter: match capture.name.as_str() {
                    "self" => "__capture_self",
                    name => name,
                },
                ty: *ty,
                convention: match capture.kind {
                    CaptureKind::Copy => None,
                    CaptureKind::Move => Some(ArgConvention::Var),
                    CaptureKind::Imm | CaptureKind::Mut | CaptureKind::Ref => {
                        Some(ArgConvention::Ref)
                    }
                },
            })
            .collect()
    }

    /// The lifecycle members synthesized for it.
    ///
    /// Upstream's storage `__del__` is trivial exactly when the storage is
    /// trivially register-passable (`ClosureEmitter`'s
    /// `__unsafe_is_trivially_deinitable`), as are its copy and move, and
    /// its `liftClosure` synthesizes the fieldwise move and, for a
    /// copyable storage, copy; a trivially register-passable storage's are
    /// the value itself.
    pub fn lifecycle_members(&self) -> &'static [SynthesizedMember] {
        match (
            self.declared.trivially_register_passable(),
            self.declared.copyable,
        ) {
            (true, _) => &[],
            (false, false) => &[SynthesizedMember::Destroy, SynthesizedMember::Move],
            (false, true) => &[
                SynthesizedMember::Destroy,
                SynthesizedMember::Move,
                SynthesizedMember::Copy,
            ],
        }
    }

    /// How its `__call__` witness hands its own `self` to its method, which
    /// takes the storage `read self`: by address when it is memory-only, as
    /// upstream's lifted closure method binds it.
    pub fn forwarded_receiver(&self) -> ForwardedArgument {
        if self.declared.register_passable() {
            ForwardedArgument::Value
        } else {
            ForwardedArgument::Address(OriginMutSlot::Known(false))
        }
    }

    /// How its `__call__` witness hands its parameter `index`, its receiver
    /// aside, of `convention` to its method.
    pub fn forwarded_argument(
        &self,
        index: usize,
        convention: Option<ArgConvention>,
    ) -> ForwardedArgument {
        let by_address = self.declared.parameters_by_address.get(index) == Some(&true);
        match convention {
            Some(ArgConvention::Var) => ForwardedArgument::Owned,
            Some(ArgConvention::Ref) => ForwardedArgument::Value,
            _ if !by_address => ForwardedArgument::Value,
            Some(ArgConvention::Mut) => ForwardedArgument::Address(OriginMutSlot::Known(true)),
            _ => ForwardedArgument::Address(OriginMutSlot::Known(false)),
        }
    }
}

/// How a storage's `__call__` witness hands one of its slots to the
/// storage's method.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ForwardedArgument {
    /// The slot's storage handed on, running no move initializer, as the
    /// method's owned argument binds it.
    Owned,
    /// The slot's address, as mutable as this, as upstream's witness passes
    /// the `!lit.ref` it received.
    Address(OriginMutSlot),
    /// A register-passable `read` parameter's value, the forwarded
    /// collector's among them.
    Value,
}

#[derive(Clone)]
pub struct NestedCapture {
    pub name: String,
    pub binding: OwnerId,
    pub ty: AstType,
    pub kind: CaptureKind,
    /// The captured binding is a `ref` declaration
    /// ([`mojito_checked::checked::CheckedCapture::binds_reference`]).
    pub binds_reference: bool,
    /// Whether the capture list names it
    /// ([`mojito_checked::checked::CheckedCapture::listed`]).
    pub listed: bool,
}

impl NestedCapture {
    /// The mutability of the reference its field stores, `None` for an owned
    /// field: a captured sibling's is that of what a call of it writes,
    /// `registry` registering the siblings.
    fn mutability<S: BuildHasher>(
        &self,
        registry: &HashMap<OwnerId, NestedInfo, S>,
    ) -> Option<OriginMutSlot> {
        let writes = match self.kind {
            CaptureKind::Copy | CaptureKind::Move => return None,
            kind => captured_storage(registry, self)
                .map_or(kind != CaptureKind::Imm, |storage| storage.declared.writes),
        };
        Some(OriginMutSlot::Known(writes))
    }

    /// The type of the storage's field holding it, one storing a reference
    /// through `origin`, which an owned field has none of.
    fn field_ty<S: BuildHasher>(
        &self,
        ctx: &Context,
        registry: &HashMap<OwnerId, NestedInfo, S>,
        origin: Option<ParamKey>,
    ) -> AstType {
        let bound = (self.ty.dyn_cast::<RefType>(ctx)).filter(|_| self.binds_reference);
        let captured = bound.map_or(self.ty, |reference| AstType(reference.referent));
        let Some((origin, mutability)) = origin.zip(self.mutability(registry)) else {
            return nested_callable_ty(ctx, captured);
        };
        let sibling = captured_storage(registry, self);
        let referent = sibling.map_or(captured, |storage| storage.instance_ty);
        reference_to(ctx, referent, origin, &mutability)
    }

    /// The type of the reference a body's slot of it holds, `field` the type of
    /// the storage's field holding it: the field's own when it stores one,
    /// else one to the owned field.
    pub fn handle_ty(&self, ctx: &Context, field: AstType) -> AstType {
        if self.stores_handle(ctx, field) {
            return field;
        }
        untracked_reference(ctx, field, self.kind == CaptureKind::Move)
    }

    /// Whether the field of type `field` holding it stores the reference a
    /// body's slot of it holds.
    pub fn stores_handle(&self, ctx: &Context, field: AstType) -> bool {
        !matches!(self.kind, CaptureKind::Copy | CaptureKind::Move) && field.isa::<RefType>(ctx)
    }
}

/// One nested declaration, without what its own body declares. Checked capture
/// facts already include any ancestor forwarding required across intermediate
/// functions.
pub struct NestedNode {
    pub node: CheckedStmtId,
    pub binding: OwnerId,
    pub source_name: String,
    /// The checked symbol.
    pub mangled: String,
    pub captures: Vec<NestedCapture>,
    pub callable_ty: Option<AstType>,
    /// The closure's function type ([`NestedInfo::contract`]).
    pub contract: Option<AstType>,
    /// The storage struct the check declared for its closure
    /// ([`CheckedDef::storage`]).
    ///
    /// [`CheckedDef::storage`]: CheckedDef::storage
    pub storage: Option<CheckedClosureStorage>,
    /// Each parameter's checked default node.
    pub defaults: Vec<Option<CheckedNodeId>>,
}

impl NestedNode {
    /// The checked default node of the parameter at `index`.
    pub fn default(&self, index: usize) -> Option<CheckedNodeId> {
        self.defaults.get(index).copied().flatten()
    }
}

/// A capture of a closure's open body, as an entry of upstream's
/// `captureValues`: a local holding a reference to what is captured.
///
/// The storage whose field keeps it is declared once the body is emitted, so
/// the reference's origin is a provisional parameter until then
/// ([`provisional_origin`]).
pub struct BodyCapture {
    pub binding: OwnerId,
    pub name: String,
    /// The type of the reference.
    pub handle_ty: AstType,
    /// Its slot: one the capture list names has it from the body's start, any
    /// other from the first step naming it ([`Emitter::bind_named_captures`]).
    ///
    /// [`Emitter::bind_named_captures`]: crate::emitter::Emitter::bind_named_captures
    pub slot: Option<VarId>,
}

impl BodyCapture {
    /// Those of a body whose closure's storage is to be named `storage`, its
    /// `captures` in capture order, over the closures `registry` registers.
    pub fn list<S: BuildHasher>(
        ctx: &Context,
        captures: &[NestedCapture],
        storage: &str,
        registry: &HashMap<OwnerId, NestedInfo, S>,
    ) -> Vec<Self> {
        (captures.iter().enumerate())
            .map(|(position, capture)| {
                let origin = (capture.mutability(registry))
                    .map(|mutability| provisional_origin(ctx, storage, position, mutability));
                let field = capture.field_ty(ctx, registry, origin);
                Self {
                    binding: capture.binding,
                    name: capture.name.clone(),
                    handle_ty: capture.handle_ty(ctx, field),
                    slot: None,
                }
            })
            .collect()
    }
}

/// The closures `enclosing` registers, as a body nested there sees them.
pub fn inherited_registry<S: BuildHasher + Clone>(
    enclosing: &HashMap<OwnerId, NestedInfo, S>,
) -> HashMap<OwnerId, NestedInfo, S> {
    let mut registry = enclosing.clone();
    for info in registry.values_mut() {
        info.materialized_here = false;
    }
    registry
}

/// Register the declaration `child` in `registry`, the callables visible where
/// it stands, which holds the siblings it captures.
///
/// Declarations and inherited callables are keyed by checked identity, so
/// same-spelled bindings coexist without shadow-removal heuristics. One with a
/// non-empty capture list or a default convention, and every capturing lambda
/// with or without a list, builds its storage struct
/// ([`NestedInfo::storage`]), as upstream's `constructClosure` and
/// `resolveAnonymousClosure` emit a closure instance for every one, and its
/// body is the storage's method ([`ClosureStorage::method`]). Any other is a
/// function, which nothing captures. A body without storage takes its
/// captures, if any, as leading reference parameters (R1946).
///
/// # Errors
///
/// A declaration whose storage the check recorded no uses for, one naming a
/// binder no enclosing declaration binds or one no lowering unit reaches. It is
/// registered without storage.
pub fn register<S: BuildHasher>(
    ctx: &Context,
    registry: &mut HashMap<OwnerId, NestedInfo, S>,
    child: &NestedNode,
) -> Result<(), String> {
    let storage = (child.storage.as_ref())
        .and_then(|declared| closure_storage(ctx, child, declared, registry));
    let unrecorded = child.storage.is_some() && storage.is_none();
    let mangled = storage
        .as_ref()
        .map_or_else(|| child.mangled.clone(), |storage| storage.method.clone());
    registry.insert(
        child.binding,
        NestedInfo {
            binding: child.binding,
            source_name: child.source_name.clone(),
            mangled,
            materialized_here: true,
            storage,
            captures: child.captures.clone(),
            callable_ty: child.callable_ty,
            contract: child.contract,
        },
    );
    if unrecorded {
        return Err(format!(
            "nested def `{}`: the check recorded no enclosing binders for its closure storage",
            child.source_name
        ));
    }
    Ok(())
}

/// The closures of `registry` a function lifted for an expression may call.
///
/// Those are the `def`s with neither storage nor captures, which it calls
/// directly. A capturing one has no compile-time value, which the check
/// rejects.
pub fn thunk_callables<S: BuildHasher + Default>(
    registry: &HashMap<OwnerId, NestedInfo, S>,
) -> HashMap<OwnerId, NestedInfo, S> {
    registry
        .iter()
        .filter(|(_, info)| info.storage.is_none() && info.captures.is_empty())
        .map(|(binding, info)| (*binding, info.clone()))
        .collect()
}

/// `RuntimePack` distinguishes per-position variadic checking but is not a
/// runtime value type.
///
/// A nested direct call is lowered through a closure-value
/// register, so erase that declaration-only discriminator to the Tuple storage
/// actually carried by the lifted function's single collector slot.
pub fn nested_callable_ty(ctx: &Context, ty: AstType) -> AstType {
    let stored = |func: &FuncType| {
        let collector = func
            .args
            .pogs
            .iter()
            .position(|pog| pog.variadic == VariadicKind::PosVararg)?;
        let values = dyn_cast::<FunctionType>(ctx, func.values)?;
        let mut inputs = values.arg_types();
        let elements = dyn_cast::<RuntimePackType>(ctx, inputs[collector])?
            .0
            .clone();
        inputs[collector] = LiteralStructType::get(ctx, elements).into();
        let values = FunctionType::get(ctx, inputs, values.res_types()).into();
        Some(FuncType::get(ctx, values, func.metadata.clone(), func.args.clone()).into())
    };
    if let Some(generic) = ty.generic_func(ctx) {
        let body = dyn_cast::<FuncType>(ctx, generic.body).and_then(|func| stored(&func));
        return body.map_or(ty, |body| {
            let generic = GeneratorType::clone(&generic);
            let generic =
                GeneratorType::get(ctx, generic.inputs, body, generic.params, generic.decls);
            AstType(generic.into())
        });
    }
    ty.dyn_cast::<FuncType>(ctx)
        .and_then(|func| stored(&func))
        .map_or(ty, AstType)
}

/// The untracked `!lit.ref` to `referent`, as mutable as `mutable`.
pub fn untracked_reference(ctx: &Context, referent: AstType, mutable: bool) -> AstType {
    let mutability = OriginMutSlot::Known(mutable);
    AstType(RefType::untracked(ctx, referent.0, mutability))
}

/// The `def` of the nested declaration at statement node `node`.
pub fn def_of(checked: CheckedBody<'_>, node: CheckedStmtId) -> &CheckedDef {
    match checked.tables().statement(node).map(|node| &node.op) {
        Some(CheckedStmtOp::Def(def)) => def,
        _ => unreachable!("nested tree contains only def statements"),
    }
}

/// The type each of `captures` takes as a leading parameter of a body
/// without storage (R1946), whose captured siblings `registry`
/// registers, and whether a call of the body may write it.
///
/// A reference capture of a
/// reference binding (a loop's reference target) is a reference
/// parameter, typed by its referent as any is, and a capture of a sibling
/// closure with storage names that storage. An `imm` capture is an
/// immutable borrow at the call; a `mut` or `ref` one may write its place,
/// and so may a call of a captured sibling through storage it writes.
pub fn capture_parameters<S: BuildHasher>(
    ctx: &Context,
    captures: &[NestedCapture],
    registry: &HashMap<OwnerId, NestedInfo, S>,
) -> (Vec<AstType>, Vec<bool>) {
    captures
        .iter()
        .map(|capture| match captured_storage(registry, capture) {
            Some(storage) => (storage.instance_ty, storage.declared.writes),
            None => (
                match capture.kind {
                    CaptureKind::Imm | CaptureKind::Mut | CaptureKind::Ref => {
                        capture_referent(ctx, capture)
                    }
                    _ => nested_callable_ty(ctx, capture.ty),
                },
                capture.kind != CaptureKind::Imm,
            ),
        })
        .unzip()
}

/// The leading parameter of a body taking its closure's `storage`, whose
/// `captures` its fields hold.
///
/// It is its name, `self` as upstream's lifted method spells it unless a
/// capture is, its type, and whether a call writes it, which only a body
/// owning a moved capture can.
pub fn storage_parameter(
    storage: &ClosureStorage,
    captures: &[NestedCapture],
) -> (Vec<String>, Vec<AstType>, Vec<bool>) {
    let name = if captures.iter().any(|capture| capture.name == "self") {
        "__closure_self"
    } else {
        "self"
    };
    let writes = captures
        .iter()
        .any(|capture| capture.kind == CaptureKind::Move);
    (vec![name.to_string()], vec![storage.ty], vec![writes])
}

/// The declaration at statement node `node`, named as the check named it.
pub fn analyze_node(ctx: &Context, checked: CheckedBody<'_>, node: CheckedStmtId) -> NestedNode {
    let statement = checked
        .tables()
        .statement(node)
        .expect("a nested def names a node of its tables");
    let def = def_of(checked, node);
    let name = &def.name;
    let binding = statement
        .binding
        .expect("checked nested function has no value binding");

    let captures = analyze_captures(def);
    let callable_ty = checked
        .function_type(statement)
        .map(|ty| nested_callable_ty(ctx, ty));

    NestedNode {
        node,
        binding,
        source_name: name.clone(),
        mangled: def.symbol.clone(),
        captures,
        contract: def
            .storage
            .as_ref()
            .map(|storage| nested_callable_ty(ctx, storage.contract))
            .or(callable_ty),
        callable_ty,
        storage: def.storage.clone(),
        defaults: def.params.iter().map(|param| param.default).collect(),
    }
}

/// Copy the checker-resolved capture environment. This includes unused explicit
/// entries and any ancestor forwarding selected by enclosing capture policies.
pub fn analyze_captures(def: &CheckedDef) -> Vec<NestedCapture> {
    def.captures
        .iter()
        .map(|capture| NestedCapture {
            name: capture.name.clone(),
            binding: capture.binding,
            ty: capture.ty,
            kind: capture.kind,
            binds_reference: capture.binds_reference,
            listed: capture.listed,
        })
        .collect()
}

/// The storage struct of the capture-list `def` or capturing lambda
/// `child`, made from the declaration the check made (`declared`),
/// whose captured siblings `registry` registers: a reference field to a
/// captured sibling refers to its storage struct, and the struct is applied
/// to the enclosing binders the check collected
/// ([`CheckedClosureStorage::uses`]), as upstream's `emitClosureInstance`
/// applies it; [`crate::storage_binders`] moves them to the storage's own
/// once its members are emitted. `None` for one the check recorded no uses
/// for.
///
/// [`CheckedClosureStorage::uses`]: CheckedClosureStorage::uses
fn closure_storage<S: BuildHasher>(
    ctx: &Context,
    child: &NestedNode,
    declared: &CheckedClosureStorage,
    registry: &HashMap<OwnerId, NestedInfo, S>,
) -> Option<ClosureStorage> {
    let uses = declared.uses.as_ref()?;
    let mut declared_list = TableParams::of_recorded(ctx, uses.binders).list(ctx);
    let parameters = TableParams::of_recorded(ctx, uses.parameters);
    let count = declared_list.len();
    // The origin parameters its reference fields refer through follow the
    // binders among the struct's parameters.
    let mut position = 0..;
    let own_origins =
        (parameters.list(ctx)).filtered(ctx, |_| position.next().is_some_and(|at| at >= count));
    let origins: Vec<ParamKey> = (own_origins.params(ctx).params().iter())
        .filter_map(|param| param.own_origin(ctx))
        .collect();
    let fields: Vec<(String, AstType)> = declared
        .fields
        .iter()
        .zip(&child.captures)
        .map(|(field, capture)| {
            let origin = match &field.reference {
                Some(reference) => Some(*origins.get(reference.position)?),
                None => None,
            };
            Some((field.name.clone(), capture.field_ty(ctx, registry, origin)))
        })
        .collect::<Option<_>>()?;
    let own = |list: &ParamList| list.params(ctx).own_arguments(ctx);
    let applied = |arguments| AstType(application(ctx, &declared.name, arguments));
    let mut arguments = own(&declared_list);
    arguments
        .extend((declared.origin_arguments.iter()).map(|origin| PayloadTyArg::Origin(*origin)));
    declared_list.extend(own_origins.generator());
    (declared_list.params(ctx)).convert_origins(ctx, &mut arguments);
    let ty = applied(own(&declared_list));
    Some(ClosureStorage {
        ty,
        instance_ty: applied(arguments),
        fields,
        param_list: declared_list.finish(ctx),
        parameters: parameters.handle().0,
        method: mojito_symbol::symbol::closure_method_name(&child.mangled, &child.source_name),
        declared: declared.clone(),
    })
}

/// The storage of the sibling closure `capture` captures, if it has one.
fn captured_storage<'r, S: BuildHasher>(
    registry: &'r HashMap<OwnerId, NestedInfo, S>,
    capture: &NestedCapture,
) -> Option<&'r ClosureStorage> {
    registry.get(&capture.binding)?.storage.as_ref()
}

/// The type a reference capture names: the referent of a captured `ref`
/// binding (a loop's reference target), else the capture's own.
fn capture_referent(ctx: &Context, capture: &NestedCapture) -> AstType {
    capture
        .ty
        .dyn_cast::<RefType>(ctx)
        .filter(|_| capture.binds_reference)
        .map_or_else(
            || nested_callable_ty(ctx, capture.ty),
            |reference| AstType(reference.referent),
        )
}

/// The `!lit.ref` to `referent` at `origin`, as mutable as `mutability`.
fn reference_to(
    ctx: &Context,
    referent: AstType,
    origin: ParamKey,
    mutability: &OriginMutSlot,
) -> AstType {
    let origin = mut_cast(ctx, origin, mutability.clone());
    let space = PayloadAddressSpace::Known(0);
    AstType(RefType::get(ctx, referent.0, origin, space).into())
}
