//! A body's nested declarations, the closures it declares.
//!
//! Each `def` statement and lambda of a body, the captures the check
//! resolved for it, the storage struct the check declared for a capturing
//! one, and the registry a body resolves a nested binding through, as
//! upstream's `ClosureEmitter` reads a closure's declaration where its
//! body is emitted. Both MIR's lowering and the emitter read them.

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;

use mojito_ast::ast::{ArgConvention, CaptureKind};
use mojito_checked::checked::{
    CheckedClosureStorage, CheckedDef, CheckedFnParam, CheckedNodeId, CheckedProgram,
    CheckedStmtId, CheckedStmtOp,
};
use mojito_checked::closure_uses::{LoopIndex, NestedDefSite};
use mojito_checked::declaration::FunctionDeclaration;
use mojito_common::token::SourceSpan;
use mojito_hir::hir::VarId;
use mojito_types::origin::{Mutability, Origin, OriginParamId, OwnerId, RefTy};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{AddressSpaceSlot, ParamDecl, Ty, TyArg, TyKind};

use crate::declare::{FieldwiseParameter, SynthesizedMember};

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
    /// True when the declaration has no storage and a sibling captures
    /// it: its statement stores its closure in a slot of its own, which
    /// the sibling's capture names.
    pub slotted: bool,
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
    pub callable_ty: Option<Ty>,
    /// The closure's function type, whose signature a call binds: the
    /// closure trait its storage conforms to
    /// (`CheckedClosureStorage::contract`), else `callable_ty`.
    pub contract: Option<Ty>,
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
    pub ty: Ty,
    /// The closure's value at its declaration: `ty` with each origin
    /// parameter applied to the origin it captures
    /// (`CheckedClosureStorage::origin_arguments`), as upstream's
    /// `emitClosureInstance` applies the promoted origins.
    pub instance_ty: Ty,
    pub fields: Vec<(String, Ty)>,
    /// The struct's declared list, `ty`'s arguments: the enclosing binders
    /// the closure names, in its fields, its signature, or its body, as the
    /// check collected them (`CheckedClosureUses::binders`), which
    /// [`crate::storage_binders`] moves to its own once its members are
    /// lowered, then the origin parameter each reference field
    /// refers through, already its own.
    pub param_decls: Vec<ParamDecl>,
    /// `param_decls` declared as the struct's own
    /// (`CheckedClosureUses::parameters`).
    pub parameters: Vec<ParamDecl>,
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
        self.param_decls != self.parameters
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
                ty: ty.clone(),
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
            ForwardedArgument::Address(Mutability::Immutable)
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
            Some(ArgConvention::Mut) => ForwardedArgument::Address(Mutability::Mutable),
            _ => ForwardedArgument::Address(Mutability::Immutable),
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
    Address(Mutability),
    /// A register-passable `read` parameter's value, the forwarded
    /// collector's among them.
    Value,
}

#[derive(Clone, PartialEq, Eq)]
pub struct NestedCapture {
    pub name: String,
    pub binding: OwnerId,
    pub ty: Ty,
    pub kind: CaptureKind,
    /// The captured binding is a `ref` declaration
    /// ([`mojito_checked::checked::CheckedCapture::binds_reference`]).
    pub binds_reference: bool,
}

/// One declaration in the lexical closure tree. Checked capture facts already
/// include any ancestor forwarding required across intermediate functions.
pub struct NestedNode {
    pub node: CheckedStmtId,
    /// The indices of the `comptime for` loops of the parent's body that
    /// enclose the declaration, outermost first: the binders of the regions
    /// it is declared in.
    pub loop_indices: Vec<LoopIndex>,
    pub binding: OwnerId,
    pub source_name: String,
    /// The checked symbol.
    pub mangled: String,
    pub captures: Vec<NestedCapture>,
    pub callable_ty: Option<Ty>,
    /// The closure's function type ([`NestedInfo::contract`]).
    pub contract: Option<Ty>,
    /// The storage struct the check declared for its closure
    /// ([`CheckedDef::storage`]).
    ///
    /// [`CheckedDef::storage`]: CheckedDef::storage
    pub storage: Option<CheckedClosureStorage>,
    /// Each parameter's checked default node.
    pub defaults: Vec<Option<CheckedNodeId>>,
    pub children: Vec<Self>,
}

impl NestedNode {
    /// The binders of the regions the declaration is declared in.
    pub fn region_binders(&self) -> Vec<ParamDecl> {
        self.loop_indices
            .iter()
            .map(|index| index.declaration.clone())
            .collect()
    }

    /// The checked default node of the parameter at `index`.
    pub fn default(&self, index: usize) -> Option<CheckedNodeId> {
        self.defaults.get(index).copied().flatten()
    }
}

/// The frame slots a lifted nested body binds its captures to.
///
/// Each capture's checked binding and the slot spelling it: a leading
/// reference parameter of a body without storage, or a local of a body
/// taking its closure's storage ([`CaptureStorage`]).
#[derive(Default)]
pub struct CaptureSlots {
    pub owners: Vec<(OwnerId, VarId)>,
    pub storage: Option<CaptureStorage>,
}

impl CaptureSlots {
    /// The slots `captures` bind in a lifted body, from slot `first` on:
    /// each a local holding a reference to its field of `storage` when the
    /// body takes it, at `location`, else each a leading reference
    /// parameter.
    pub fn of(
        captures: &[NestedCapture],
        storage: Option<&ClosureStorage>,
        first: usize,
        location: SourceSpan,
    ) -> Self {
        let slot = |index: usize| (first + index) as VarId;
        Self {
            owners: captures
                .iter()
                .enumerate()
                .map(|(index, capture)| (capture.binding, slot(index)))
                .collect(),
            storage: storage.map(|storage| CaptureStorage {
                slot: 0,
                ty: storage.ty.clone(),
                fields: captures
                    .iter()
                    .zip(&storage.fields)
                    .zip(&storage.declared.fields)
                    .enumerate()
                    .map(|(index, ((capture, (field, ty)), declared))| CaptureField {
                        slot: slot(index),
                        field: field.clone(),
                        ty: ty.clone(),
                        mutable: capture.kind == CaptureKind::Move,
                        reference: declared.reference.is_some(),
                    })
                    .collect(),
                location,
            }),
        }
    }

    /// How many of the frame's slots hold a capture's reference to its
    /// field, which are no parameters.
    pub fn locals(&self) -> usize {
        self.storage
            .as_ref()
            .map_or(0, |storage| storage.fields.len())
    }
}

/// The storage parameter of a lifted body.
///
/// The frame's last slots, one per capture, each hold a reference to the
/// storage's field keeping it, made at the head of the body, as upstream's
/// `liftClosureIntoMethod` rewires a capture's uses to a `RefStructGEROp`
/// of `self` (and a `RefLoadOp` of a reference capture's stored reference).
pub struct CaptureStorage {
    /// The storage parameter's slot.
    pub slot: VarId,
    pub ty: Ty,
    pub fields: Vec<CaptureField>,
    pub location: SourceSpan,
}

/// The field of a [`CaptureStorage`] keeping one capture.
pub struct CaptureField {
    /// The capture's slot.
    pub slot: VarId,
    pub field: String,
    pub ty: Ty,
    /// Whether a write through the capture may reach an owned field.
    pub mutable: bool,
    /// Whether the field is declared a reference field
    /// ([`mojito_checked::checked::CheckedStorageField::reference`]), whose
    /// stored handle the capture's slot binds.
    pub reference: bool,
}

impl CaptureField {
    /// Whether the capture's slot binds the handle the field stores, else
    /// a reference to the field.
    pub fn stores_handle(&self) -> bool {
        self.reference && matches!(self.ty.kind(), TyKind::Ref(_))
    }

    /// The type of the reference the capture's slot holds: the field's own
    /// when it stores one, else one to the owned field.
    pub fn handle_ty(&self) -> Ty {
        if self.stores_handle() {
            return self.ty.clone();
        }
        TyKind::Ref(RefTy {
            referent: self.ty.clone(),
            origin: Origin::Untracked {
                mutable: self.mutable,
            },
            mutability: Mutability::of(self.mutable),
            address_space: AddressSpaceSlot::GENERIC,
        })
        .into()
    }
}

/// The declarations a function lowers whose body's statement nodes are
/// `ids`.
///
/// A function returning a checked expression, one the check lifted
/// or an evaluated default, declares the lambdas of that expression alone
/// ([`CheckedTables::lifted_lambda_defs`]): those of the owner's
/// evaluated bindings its prologue reads are the owner's.
///
/// [`CheckedTables::lifted_lambda_defs`]: mojito_checked::checked::CheckedTables::lifted_lambda_defs
pub fn analyze_root_children(
    checked: &CheckedProgram,
    ids: &[CheckedStmtId],
    returned: Option<CheckedNodeId>,
) -> Vec<NestedNode> {
    let direct = match returned {
        None => checked.tables().nested_defs(ids),
        Some(returned) => checked
            .tables()
            .lifted_lambda_defs(returned)
            .into_iter()
            .map(|node| NestedDefSite {
                node,
                loops: Vec::new(),
            })
            .collect(),
    };
    direct
        .into_iter()
        .map(|site| analyze_node(checked, site))
        .collect()
}

/// Build the callable registry visible in one lexical function, whose
/// direct nested declarations are `children`.
///
/// Direct declarations and inherited
/// callables are keyed by checked identity, so same-spelled bindings
/// coexist without shadow-removal heuristics. Every direct declaration
/// with a non-empty capture list, and every capturing lambda with or
/// without one, builds its storage struct ([`NestedInfo::storage`]), as
/// upstream's `constructClosure` and `resolveAnonymousClosure` emit a
/// closure instance for every one, and its body is the storage's method
/// ([`ClosureStorage::method`]); one without storage a sibling
/// captures keeps its closure in a slot ([`NestedInfo::slotted`]). A body
/// without storage takes its captures, if any, as leading reference
/// parameters (R1946). A declaration whose storage
/// the check recorded no uses for, one naming a binder no enclosing
/// declaration binds or one no lowering unit reaches, is an invariant
/// failure, recorded in `invariant_errors`.
pub fn scope_registry<S: BuildHasher + Clone>(
    children: &[NestedNode],
    inherited: &HashMap<OwnerId, NestedInfo, S>,
    invariant_errors: &mut Vec<String>,
) -> HashMap<OwnerId, NestedInfo, S> {
    let mut registry = inherited.clone();
    for info in registry.values_mut() {
        info.materialized_here = false;
    }
    // A sibling's storage is the referent of a field capturing it, and a
    // body captures only siblings declared before it.
    for child in children {
        let captured_by_sibling = children.iter().any(|sibling| {
            sibling.binding != child.binding
                && sibling
                    .captures
                    .iter()
                    .any(|capture| capture.binding == child.binding)
        });
        let storage = child
            .storage
            .as_ref()
            .and_then(|declared| closure_storage(child, declared, &registry));
        if child.storage.is_some() && storage.is_none() {
            invariant_errors.push(format!(
                "nested def `{}`: the check recorded no enclosing binders for its closure storage",
                child.source_name
            ));
        }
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
                slotted: captured_by_sibling && storage.is_none(),
                storage,
                captures: child.captures.clone(),
                callable_ty: child.callable_ty.clone(),
                contract: child.contract.clone(),
            },
        );
    }
    registry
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
pub fn nested_callable_ty(mut ty: Ty) -> Ty {
    if let Some(TyKind::RuntimePack(elements)) = ty
        .callable()
        .and_then(|func| func.variadic.as_ref())
        .map(Ty::kind)
    {
        let storage = Ty::new(TyKind::Tuple(elements.clone()));
        ty.update(|kind| {
            if let Some(func) = kind.callable_mut() {
                func.variadic = Some(storage);
            }
        });
    }
    ty
}

/// The `def` of the nested declaration at statement node `node`.
pub fn def_of(checked: &CheckedProgram, node: CheckedStmtId) -> &CheckedDef {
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
    captures: &[NestedCapture],
    registry: &HashMap<OwnerId, NestedInfo, S>,
) -> (Vec<Ty>, Vec<bool>) {
    captures
        .iter()
        .map(|capture| match captured_storage(registry, capture) {
            Some(storage) => (storage.instance_ty.clone(), storage.declared.writes),
            None => (
                match capture.kind {
                    CaptureKind::Imm | CaptureKind::Mut | CaptureKind::Ref => {
                        capture_referent(capture)
                    }
                    _ => nested_callable_ty(capture.ty.clone()),
                },
                capture.kind != CaptureKind::Imm,
            ),
        })
        .unzip()
}

/// The names of `captures` an assignment in the body shadows rather than
/// writes: the immutable ones no call of the body may write (`writes`,
/// [`capture_parameters`]).
pub fn shadowed_captures(captures: &[NestedCapture], writes: &[bool]) -> HashSet<String> {
    captures
        .iter()
        .zip(writes)
        .filter(|(capture, writes)| capture.kind == CaptureKind::Imm && !**writes)
        .map(|(capture, _)| capture.name.clone())
        .collect()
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
) -> (Vec<String>, Vec<Ty>, Vec<bool>) {
    let name = if captures.iter().any(|capture| capture.name == "self") {
        "__closure_self"
    } else {
        "self"
    };
    let writes = captures
        .iter()
        .any(|capture| capture.kind == CaptureKind::Move);
    (
        vec![name.to_string()],
        vec![storage.ty.clone()],
        vec![writes],
    )
}

/// The reference a storage's `__call__` witness returns of its `method`'s
/// reference result; `None` for a method returning a value.
pub fn forwarded_reference(method: &FunctionDeclaration) -> Option<RefTy> {
    method.returns_reference.then(|| RefTy {
        referent: method.ret_ty.clone(),
        origin: Origin::Untracked { mutable: false },
        mutability: Mutability::Immutable,
        address_space: AddressSpaceSlot::GENERIC,
    })
}

/// The mutability each slot's `ref` handle of a nested function has, its
/// `leading` captures or storage first: that of the `!lit.ref` type
/// `arguments`, aligned with `regular`, declares it at.
pub fn nested_handle_binders(
    leading: usize,
    caller_params: &[(usize, &CheckedFnParam)],
    regular: &[(usize, &CheckedFnParam)],
    arguments: &[Option<RefTy>],
) -> Vec<Option<Mutability>> {
    std::iter::repeat_n(None, leading)
        .chain(caller_params.iter().map(|(_, parameter)| {
            regular
                .iter()
                .position(|(_, candidate)| std::ptr::eq(*candidate, *parameter))
                .and_then(|position| arguments.get(position).cloned().flatten())
                .map(|reference| reference.mutability)
        }))
        .collect()
}

/// The declared list of the generic callable `callable`, or of the one a
/// reference to it (a captured callable) refers to.
pub fn generic_callable_param_decls(callable: &Ty) -> Vec<ParamDecl> {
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

/// The declaration at `site`, named as the check named it.
fn analyze_node(checked: &CheckedProgram, site: NestedDefSite) -> NestedNode {
    let NestedDefSite { node, loops } = site;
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
    let children = analyze_root_children(checked, &def.body, None);
    let callable_ty = checked
        .function_type(statement)
        .cloned()
        .map(nested_callable_ty);

    NestedNode {
        node,
        loop_indices: loops
            .iter()
            .filter_map(|id| checked.tables().comptime_loop_index(*id))
            .collect(),
        binding,
        source_name: name.clone(),
        mangled: def.symbol.clone(),
        captures,
        contract: def
            .storage
            .as_ref()
            .map(|storage| nested_callable_ty(storage.contract.clone()))
            .or_else(|| callable_ty.clone()),
        callable_ty,
        storage: def.storage.clone(),
        defaults: def.params.iter().map(|param| param.default).collect(),
        children,
    }
}

/// Copy the checker-resolved capture environment. This includes unused explicit
/// entries and any ancestor forwarding selected by enclosing capture policies.
fn analyze_captures(def: &CheckedDef) -> Vec<NestedCapture> {
    def.captures
        .iter()
        .map(|capture| NestedCapture {
            name: capture.name.clone(),
            binding: capture.binding,
            ty: capture.ty.clone(),
            kind: capture.kind,
            binds_reference: capture.binds_reference,
        })
        .collect()
}

/// The storage struct of the capture-list `def` or capturing lambda
/// `child`, lowered from the declaration the check made (`declared`),
/// whose captured siblings `registry` registers: a reference field to a
/// captured sibling refers to its storage struct, and the struct is applied
/// to the enclosing binders the check collected
/// ([`CheckedClosureStorage::uses`]), as upstream's `emitClosureInstance`
/// applies it; [`crate::storage_binders`] moves them to the storage's own
/// once its members are lowered. `None` for one the check recorded no uses
/// for.
///
/// [`CheckedClosureStorage::uses`]: CheckedClosureStorage::uses
fn closure_storage<S: BuildHasher>(
    child: &NestedNode,
    declared: &CheckedClosureStorage,
    registry: &HashMap<OwnerId, NestedInfo, S>,
) -> Option<ClosureStorage> {
    let uses = declared.uses.as_ref()?;
    // The origin parameters follow the binders among the struct's
    // parameters, which number them.
    let origin_param = |origin: OriginParamId| OriginParamId(uses.binders.len() as u32 + origin.0);
    let fields: Vec<(String, Ty)> = declared
        .fields
        .iter()
        .zip(&child.captures)
        .map(|(field, capture)| {
            let ty = match field.reference.clone() {
                None => nested_callable_ty(field.ty.clone()),
                Some(reference) => {
                    let referent = captured_storage(registry, capture)
                        .map_or_else(|| field.ty.clone(), |storage| storage.instance_ty.clone());
                    TyKind::Ref(RefTy {
                        referent,
                        origin: Origin::Param(origin_param(reference.origin)),
                        mutability: reference.mutability,
                        address_space: AddressSpaceSlot::GENERIC,
                    })
                    .into()
                }
            };
            (field.name.clone(), ty)
        })
        .collect();
    let param_decls: Vec<ParamDecl> = uses
        .binders
        .iter()
        .chain(&uses.parameters[uses.binders.len()..])
        .cloned()
        .collect();
    let binders = || uses.binders.iter().map(ParamDecl::own_argument);
    Some(ClosureStorage {
        ty: TyKind::Struct(
            SymbolRef::new(declared.name.clone()),
            param_decls.iter().map(ParamDecl::own_argument).collect(),
        )
        .into(),
        instance_ty: TyKind::Struct(
            SymbolRef::new(declared.name.clone()),
            binders()
                .chain(declared.origin_arguments.iter().cloned().map(TyArg::origin))
                .collect(),
        )
        .into(),
        fields,
        param_decls,
        parameters: uses.parameters.clone(),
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
fn capture_referent(capture: &NestedCapture) -> Ty {
    match capture.ty.kind() {
        TyKind::Ref(reference) if capture.binds_reference => reference.referent.clone(),
        _ => nested_callable_ty(capture.ty.clone()),
    }
}
