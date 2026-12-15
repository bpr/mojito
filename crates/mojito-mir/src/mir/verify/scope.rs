//! The binder scope and kind of every parametric type a function names.
//!
//! Parametric MIR names a type parameter (`TyKind::Param`), a dependent type, a
//! symbolic vector slot, and a symbolic struct argument through the binders
//! of the declaration that owns the body. A binder is in scope when the
//! function's own declaration or, for a method, its struct declares it, when
//! a generic callable signature enclosing the occurrence declares it, or when
//! it is a contract binder: one spelled by the callable contract or witness
//! request that holds it (`$contract`, `$callable:…`, `$synthetic:…`). Each
//! expression is well-kinded for its slot: an `Int` lane count, a `DType`
//! lane, a `Type` dependent type, a declared value parameter's type in a
//! struct argument, and a declared binder's own kind at every reference. The
//! rule is the one `docs/notes/param-expr-attributes.md` §Register types
//! records; the concrete mode rejects every such type instead.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use crate::mir::Const;
use crate::mir::MirParamArg;
use crate::mir::visit::{
    ParamArgSite, ParamDeclSite, TySite, TypeVisitor, walk_blocks, walk_instruction,
};
use mojito_types::ct::CtValue;
use mojito_types::param_expr::ParamRef;
use mojito_types::param_expr::{MetaTy, ParamExpr, ParamId, ParamKind};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::TyKind;
use mojito_types::types::{DependentType, FuncTy, GenericFuncTy, SimdDtype, SimdWidth};

/// The scope and kind findings of one function body.
pub(super) fn verify_scope(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
    errors: &mut Vec<String>,
) {
    let head = format!("MIR function '{name}'");
    // A forward to a callee's removed argument is no use: upstream's
    // `RemoveUnusedParams` rewrote the call without it. The body reads as
    // that rewrite leaves it, for the callees its snapshot names.
    let arguments_view = (!function.callee_removed_args.is_empty())
        .then(|| {
            crate::mir::without_removed_argument_forwards(function, declarations, &|callee| {
                function
                    .callee_removed_args
                    .iter()
                    .find(|(name, _)| name == callee)
                    .map(|(_, slots)| slots.as_slice())
            })
        })
        .flatten();
    let function = arguments_view.as_ref().map_or(function, |(view, _)| view);
    // A removed argument no longer exists: the body reads as the generator
    // a direct call names, with the argument gone, and uses its slot only
    // to drop a value whose drop runs no code.
    let declaration = declarations.function(name);
    let reduced = match declaration {
        Some(declaration) if !function.removed_args.is_empty() => {
            let used = crate::mir::used_parameters(function, declarations);
            let reported = errors.len();
            for &slot in &function.removed_args {
                if slot as usize >= function.n_params {
                    errors.push(format!(
                        "{head} removes argument slot {slot}, which is no parameter"
                    ));
                } else if used.contains(&slot) {
                    errors.push(format!(
                        "{head} removes argument slot {slot}, which it uses"
                    ));
                }
            }
            if errors.len() > reported {
                return;
            }
            Some(crate::mir::without_removed_arguments(
                function,
                declaration,
                &function.removed_args,
            ))
        }
        _ => None,
    };
    let (function, declaration) = match &reduced {
        Some((view, declaration)) => (view, Some(declaration)),
        None => (function, declaration),
    };
    // A forward to a callee's removed parameter is no read: upstream's
    // `RemoveUnusedParams` rewrote the call without it. The body reads as
    // that rewrite leaves it, for the callees its snapshot names, and a
    // nested body it names reads what that body's snapshotted removals keep.
    let snapshot = |callee: &str| {
        function
            .callee_removed_params
            .iter()
            .find(|(name, _)| name == callee)
            .map(|(_, ids)| ids.as_slice())
    };
    let view = (!function.removed_params.is_empty())
        .then(|| crate::mir::without_removed_forwards(name, function, declarations, &snapshot))
        .flatten();
    let function = view.as_ref().map_or(function, |(view, _)| view);
    if let Some(declaration) = declaration {
        errors.extend(
            misnamed_raw_origins(&declaration.param_decls)
                .into_iter()
                .map(|finding| format!("{head}: {finding}")),
        );
    }
    let mut scope = Scope::of_function(name, declarations);
    scope.declare_loop_binders(&function.body);
    // A removed parameter no longer exists: a reference to it is out of
    // scope but inside a struct argument, which an instance erases
    // (`_REMOVED_ARG`) as upstream's generator spells it, and its slot is
    // read by nothing.
    if !function.removed_params.is_empty() {
        let unread = declaration.map_or_default(|declaration| {
            crate::mir::unread_parameters_of(
                name,
                function,
                declaration,
                declarations,
                &snapshot,
                &snapshot,
            )
            .params
        });
        for id in &function.removed_params {
            if let Some(kind) = scope.kinds.remove(id) {
                scope.erased.insert(id.clone(), kind);
            }
            if !unread.contains(id) {
                errors.push(format!(
                    "{head} removes parameter slot {} of `{}`, which it reads",
                    id.slot, id.owner
                ));
            }
        }
    }
    let mut cx = ScopeCx {
        scope: &scope,
        declarations,
        head: &head,
        errors,
        erasable: 0,
        callee_removed_params: &function.callee_removed_params,
        family: Family::Other,
        callee: None,
    };
    let signature = function
        .param_types
        .iter()
        .map(|ty| ("parameter type".to_string(), ty))
        .chain(
            function
                .ret_ty
                .iter()
                .map(|ty| ("return type".to_string(), ty)),
        )
        .chain(
            function
                .error_ty
                .iter()
                .map(|ty| ("error type".to_string(), ty)),
        );
    for (role, ty) in signature {
        cx.walk(&role, ty);
    }
    let mut slots: Vec<_> = function.var_tys.iter().collect();
    slots.sort_by_key(|(slot, _)| **slot);
    for (slot, ty) in slots {
        cx.walk(&format!("variable slot {slot}"), ty);
    }
    let mut registers: Vec<_> = function.reg_types.iter().collect();
    registers.sort_by_key(|(register, _)| **register);
    for (register, ty) in registers {
        cx.walk(&format!("register r{register}"), ty);
    }
    let Ok(()) = walk_blocks(&mut cx, &function.body);
}

/// Whether a binder is one a callable contract or witness request spells,
/// bound by the construct that holds it rather than by a declaration.
pub(super) fn is_contract_binder(id: &ParamId) -> bool {
    id.owner.starts_with('$')
}

/// The instruction a site sits in, as far as the role of its finding
/// depends on it, in either verifier mode.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Family {
    Call,
    Indirect,
    Method,
    Subscript,
    ComptimeIf,
    ComptimeFor,
    /// A `comptime assert` before its condition is visited.
    ComptimeAssert,
    /// A `comptime assert` after its condition, at its message.
    ComptimeAssertMessage,
    /// A `const` or a parameter list address.
    Constant,
    /// An array element read or replacement, or a literal struct's element
    /// read, at a constant index.
    ArrayIndex,
    SourceLoc,
    Other,
}

impl Family {
    pub(super) const fn of(instruction: &MirInstr) -> Self {
        match instruction {
            MirInstr::Call { .. } => Self::Call,
            MirInstr::CallIndirect { .. } => Self::Indirect,
            MirInstr::MethodCall { .. } | MirInstr::CallParam { .. } => Self::Method,
            MirInstr::Index { .. } | MirInstr::MultiIndex { .. } | MirInstr::MultiSet { .. } => {
                Self::Subscript
            }
            MirInstr::ComptimeIf { .. } => Self::ComptimeIf,
            MirInstr::ComptimeFor { .. } => Self::ComptimeFor,
            MirInstr::ComptimeAssert { .. } => Self::ComptimeAssert,
            MirInstr::Const { .. }
            | MirInstr::ParamListAddress { .. }
            | MirInstr::GlobalConstant { .. } => Self::Constant,
            MirInstr::ArrayGet { .. }
            | MirInstr::ArrayReplace { .. }
            | MirInstr::StructExtract { .. } => Self::ArrayIndex,
            MirInstr::SourceLoc { .. } => Self::SourceLoc,
            _ => Self::Other,
        }
    }

    /// The role a finding spells for a type at `site` of this instruction.
    pub(super) fn ty_role(self, site: TySite) -> String {
        match (site, self) {
            (TySite::Parameter, _) => "parameter type".into(),
            (TySite::Slot(slot), _) => format!("variable slot {slot}"),
            (TySite::Register(register), _) => format!("register r{register}"),
            (TySite::Return, _) => "return type".into(),
            (TySite::Error, _) => "error type".into(),
            (TySite::Place, _) => "place".into(),
            (TySite::TupleElement, _) => "tuple element".into(),
            (TySite::SubscriptParameter, _) => "subscript parameter".into(),
            (TySite::VectorSlots, _) => "vector slots".into(),
            (TySite::Witness, _) => "witness type".into(),
            (TySite::Contract, Self::Indirect) => "callable contract".into(),
            (TySite::Contract, Self::Method) => "error contract".into(),
            (TySite::Contract | TySite::Result, Self::Subscript) => "subscript contract".into(),
            (TySite::Result, _) => "reference result".into(),
            (TySite::Instruction | TySite::Receiver | TySite::Contract, _) => "instruction".into(),
        }
    }

    /// The role a finding spells for an instantiated argument of this
    /// instruction.
    pub(super) const fn argument_role(self) -> &'static str {
        match self {
            Self::Indirect => "callable argument",
            _ => "instantiated argument",
        }
    }
}

/// The binders a body may name, with the kind each declares.
struct Scope {
    kinds: HashMap<ParamId, MetaTy>,
    /// The binders the body's generator removed, which only a struct
    /// argument may still name.
    erased: HashMap<ParamId, MetaTy>,
}

impl Scope {
    /// The binders of the function `name`, of each declaration it is nested
    /// in, of the regions each is declared in, and of the struct whose
    /// method the outermost one is.
    fn of_function(name: &str, declarations: &MirDeclarations) -> Self {
        let mut scope = Self {
            kinds: HashMap::new(),
            erased: HashMap::new(),
        };
        let mut link = Some(name);
        while let Some(current) = link {
            let declaration = declarations.function(current);
            if let Some(declaration) = declaration {
                scope.declare(&declaration.param_decls);
                scope.declare(&declaration.region_binders);
            }
            link = declaration.and_then(|declaration| declaration.enclosing.as_deref());
        }
        scope.declare(crate::mir::method_owner_params(name, declarations));
        scope
    }

    /// Bring every `comptime for` binder of `blocks` into scope: a loop's
    /// own binder, of its sequence's element type, declared by no signature,
    /// that the body's types and conditions name.
    fn declare_loop_binders(&mut self, block: &MirBlock) {
        for instruction in &block.instrs {
            if let MirInstr::ComptimeFor { binder, source, .. } = &**instruction {
                self.kinds.insert(binder.id.clone(), source.binder_meta());
            }
            for region in crate::mir::instruction_regions(instruction) {
                self.declare_loop_binders(region);
            }
        }
    }

    fn declare<'d>(&mut self, decls: impl IntoIterator<Item = &'d ParamDecl>) {
        for decl in decls {
            self.kinds.insert(decl.id().clone(), decl.binder_meta());
        }
    }
}

struct ScopeCx<'a> {
    scope: &'a Scope,
    declarations: &'a MirDeclarations,
    head: &'a str,
    errors: &'a mut Vec<String>,
    /// How many places the walk is inside that may still spell a binder
    /// the body's generator removed: a struct argument, which an instance
    /// erases, or an application's argument for a binder the lifted body it
    /// applies removed, which upstream's `RemoveUnusedParams` rewrote the
    /// application without.
    erasable: usize,
    /// The body's snapshot of the removals of the callees it reads through.
    callee_removed_params: &'a [(String, Vec<ParamId>)],
    /// The instruction the walk is in, which names the role of its sites.
    family: Family,
    /// The callee the instruction names, whose scope its contract's
    /// declarations are spelled in.
    callee: Option<SymbolRef>,
}

impl ScopeCx<'_> {
    /// Walk `ty` with the function's scope, entering each generic callable
    /// signature's own binders as it is passed.
    fn walk(&mut self, role: &str, ty: &Ty) {
        let mut nested = Vec::new();
        self.walk_in(role, ty, &mut nested);
    }

    fn walk_in(&mut self, role: &str, ty: &Ty, nested: &mut Vec<(ParamId, MetaTy)>) {
        match ty.kind() {
            TyKind::Param {
                binder,
                callable_bound,
                ..
            } => {
                self.reference(role, &binder.id, &binder.name, Some(&MetaTy::Type), nested);
                if let Some(callable) = callable_bound {
                    self.walk_in(role, callable, nested);
                }
            }
            TyKind::Assoc { base, name, args } => {
                self.walk_in(role, base, nested);
                self.arguments(role, (Some(name.as_str()), None), args, nested);
            }
            TyKind::Dependent(DependentType::Parameter(expr)) => {
                self.expr(role, "dependent type", expr, &MetaTy::Type, nested);
            }
            TyKind::Struct(..) if let Some((dtype, width)) = ty.kind().as_simd() => {
                self.simd_slots(role, &dtype, &width, nested);
            }
            TyKind::KgenSimd { dtype, width } => self.simd_slots(role, dtype, width, nested),
            TyKind::KgenAddressSimd {
                width: SimdWidth::Expr(expr),
            } => {
                let length = MetaTy::value(mojito_types::types::simd_length_ty());
                self.expr(role, "width", expr, &length, nested);
            }
            TyKind::KgenAddressSimd { .. } => {}
            TyKind::LitOrigin(mojito_types::types::LitOriginMut::Expr(expr)) => {
                self.expr(role, "mutability", expr, &MetaTy::value(Ty::bool()), nested);
            }
            TyKind::LitOrigin(_) | TyKind::LitOriginSet => {}
            TyKind::Struct(..) if let Some(reference) = ty.kind().pointer_lit_ref() => {
                self.address_in(role, &reference.referent, &reference.address_space, nested);
            }
            TyKind::Struct(name, args) => {
                let declared = self
                    .declarations
                    .structure(name)
                    .map(|declaration| declaration.param_decls.as_slice());
                if let Some(binders) = declared
                    && let Some(misplaced) = misplaced_instance_argument(binders, args)
                {
                    self.errors.push(format!(
                        "{} {role} type `{name}` holds {misplaced}",
                        self.head
                    ));
                }
                self.erasable += 1;
                self.arguments(role, (Some(name.as_str()), declared), args, nested);
                self.erasable -= 1;
            }
            TyKind::GenericFunc(generic) => {
                let GenericFuncTy {
                    decls,
                    func:
                        FuncTy {
                            params,
                            ret,
                            variadic,
                            kw_variadic,
                            error,
                            ..
                        },
                } = &**generic;

                let mark = self.param_decls(role, decls, nested);
                for ty in params
                    .iter()
                    .chain(std::iter::once(ret))
                    .chain(variadic.iter())
                    .chain(kw_variadic.iter())
                    .chain(error.iter())
                {
                    self.walk_in(role, ty, nested);
                }
                nested.truncate(mark);
            }
            TyKind::Generator(generator) => {
                let mark = nested.len();
                nested.extend(
                    generator
                        .params
                        .iter()
                        .map(|decl| (decl.id().clone(), decl.binder_meta())),
                );
                for decl in &generator.params {
                    if let ParamDecl::Value { ty, .. } = decl {
                        self.walk_in(role, ty, nested);
                    }
                }
                self.walk_in(role, &generator.result, nested);
                nested.truncate(mark);
            }
            TyKind::Func(func) => {
                let FuncTy {
                    params,
                    ret,
                    variadic,
                    kw_variadic,
                    error,
                    ..
                } = &**func;

                for ty in params
                    .iter()
                    .chain(std::iter::once(ret))
                    .chain(variadic.iter())
                    .chain(kw_variadic.iter())
                    .chain(error.iter())
                {
                    self.walk_in(role, ty, nested);
                }
            }
            // A literal struct of a list computed from packs still open
            // (`VariadicPack._kgen_pack_with_pointer_type`) spreads it, as
            // does the reference pack a call concatenates.
            TyKind::Tuple(types)
            | TyKind::LitRefPack {
                elements: types, ..
            } if let [spread] = types.as_slice()
                && let Some(list) = mojito_types::types::list_spread(spread) =>
            {
                self.expr(role, "spread list", list, &MetaTy::type_list(), nested);
            }
            TyKind::Overload(types)
            | TyKind::Tuple(types)
            | TyKind::RuntimePack(types)
            | TyKind::Variant(types) => {
                for ty in types {
                    self.walk_in(role, ty, nested);
                }
            }
            TyKind::ComptimeList(element)
            | TyKind::ParamList(element)
            | TyKind::VariadicPack(element) => {
                self.walk_in(role, element, nested);
            }
            TyKind::KgenPointer {
                element,
                address_space,
            } => self.address_in(role, element, address_space, nested),
            TyKind::Ref(reference) => {
                self.address_in(role, &reference.referent, &reference.address_space, nested);
            }
            TyKind::LitRefPack { elements, .. } => {
                for element in elements {
                    self.walk_in(role, element, nested);
                }
            }
            TyKind::PopArray { size, element } => {
                if let mojito_types::types::ArraySize::Expr(expr) = size {
                    self.expr(
                        role,
                        "array size",
                        expr,
                        &MetaTy::value(Ty::index()),
                        nested,
                    );
                }
                self.walk_in(role, element, nested);
            }
            TyKind::AnyStruct(ty) => self.walk_in(role, ty, nested),
            TyKind::None
            | TyKind::Never
            | TyKind::Infer
            | TyKind::AnyTrait(_)
            | TyKind::Trait(_)
            | TyKind::TypeType
            | TyKind::KgenString
            | TyKind::PopIntLiteral
            | TyKind::PopFloatLiteral
            | TyKind::KgenDeferred
            | TyKind::KgenTarget
            | TyKind::Index
            | TyKind::I1
            | TyKind::Ui8
            | TyKind::KgenDtype
            | TyKind::SelfType => {}
        }
    }

    /// A pointer's, `!kgen.pointer`'s, or reference's symbolic address
    /// space and pointee.
    fn address_in(
        &mut self,
        role: &str,
        element: &Ty,
        address_space: &mojito_types::types::AddressSpaceSlot,
        nested: &mut Vec<(ParamId, MetaTy)>,
    ) {
        if let Some(expr) = address_space.expr() {
            let space = MetaTy::value(mojito_types::types::address_space_ty());
            self.expr(role, "address space", expr, &space, nested);
        }
        self.walk_in(role, element, nested);
    }

    /// Bring a declaration list's binders into `nested` and walk each
    /// declaration's types under them; the caller truncates `nested` to the
    /// returned mark when the list's scope ends.
    fn param_decls(
        &mut self,
        role: &str,
        decls: &[ParamDecl],
        nested: &mut Vec<(ParamId, MetaTy)>,
    ) -> usize {
        let mark = nested.len();
        nested.extend(
            decls
                .iter()
                .map(|decl| (decl.id().clone(), decl.binder_meta())),
        );
        for decl in decls {
            match decl {
                ParamDecl::Type {
                    callable_bound,
                    default,
                    ..
                } => {
                    for ty in callable_bound.iter().chain(default.iter()) {
                        self.walk_in(role, ty, nested);
                    }
                }
                ParamDecl::Value { ty, .. } => self.walk_in(role, ty, nested),
                ParamDecl::Origin { .. } => {}
            }
        }
        for finding in misnamed_raw_origins(decls) {
            self.errors.push(format!("{} {role}: {finding}", self.head));
        }
        mark
    }

    /// The symbolic slots of a `SIMD` application or its `!kgen.simd`
    /// storage: a lane `DType` and a `SIMDLength` width.
    fn simd_slots(
        &mut self,
        role: &str,
        dtype: &SimdDtype,
        width: &SimdWidth,
        nested: &mut Vec<(ParamId, MetaTy)>,
    ) {
        if let SimdDtype::Expr(expr) = dtype {
            self.expr(role, "lane", expr, &MetaTy::value(Ty::dtype()), nested);
        }
        if let SimdWidth::Expr(expr) = width {
            let length = MetaTy::value(mojito_types::types::simd_length_ty());
            self.expr(role, "width", expr, &length, nested);
        }
    }

    /// A struct's or projection's arguments, of the declaration `owner`;
    /// a value argument at slot `i` has the kind the declared value
    /// parameter `i` gives it, a value pack's the list of its element.
    fn arguments(
        &mut self,
        role: &str,
        (owner, declared): (Option<&str>, Option<&[ParamDecl]>),
        args: &[TyArg],
        nested: &mut Vec<(ParamId, MetaTy)>,
    ) {
        // A spread of a list computed from packs still open is the whole
        // argument list, a `ParamList` rather than one type.
        // A type pack's list sits beside its visible binder's `TypeList`.
        if let Some(position) = args.iter().position(|argument| {
            matches!(argument, TyArg::Ty(ty) if mojito_types::types::list_spread(ty).is_some())
        }) {
            if let TyArg::Ty(ty) = &args[position]
                && let Some(list) = mojito_types::types::list_spread(ty)
            {
                self.expr(role, "spread list", list, &MetaTy::type_list(), nested);
            }
            let rest: Vec<TyArg> = args
                .iter()
                .enumerate()
                .filter(|(index, _)| *index != position)
                .map(|(_, argument)| argument.clone())
                .collect();
            if !rest.is_empty() {
                self.arguments(role, (owner, None), &rest, nested);
            }
            return;
        }
        // A value parameter typed by a sibling binder (`v: T`, `t:
        // Tag[n=n]`) has the kind that binder's argument gives it.
        let context = mojito_types::param_expr::ParamContext::detached();
        let values = declared
            .map(|decls| mojito_types::types::struct_argument_bindings(&context, decls, args));
        let names_value_binder = |ty: &Ty| {
            declared.into_iter().flatten().any(|decl| {
                matches!(decl, ParamDecl::Value { .. })
                    && mojito_types::types::names_binder(ty, &decl.binder())
            })
        };
        let types: mojito_types::types::TySubst = declared
            .into_iter()
            .flatten()
            .zip(args)
            .filter_map(|(decl, argument)| match (decl, argument) {
                (ParamDecl::Type { id, .. }, TyArg::Ty(ty)) => Some((id.clone(), ty.clone())),
                _ => None,
            })
            .collect();
        for (slot, argument) in args.iter().enumerate() {
            match argument {
                TyArg::Ty(ty) => self.walk_in(role, ty, nested),
                TyArg::Val(_) => {
                    let expected = declared
                        .and_then(|decls| decls.get(slot))
                        .and_then(|decl| match decl {
                            ParamDecl::Value { ty, .. } => Some(
                                values
                                    .as_ref()
                                    .filter(|_| names_value_binder(ty))
                                    .and_then(|values| {
                                        mojito_types::types::replace_parameters(
                                            &context, ty, values, 0,
                                        )
                                        .ok()
                                    })
                                    .map_or_else(
                                        || decl.binder_meta(),
                                        |ty| decl.with_value_type(ty).binder_meta(),
                                    ),
                            ),
                            ParamDecl::Type { .. } | ParamDecl::Origin { .. } => None,
                        })
                        .map(|expected| expected.substitute(&types));
                    self.argument(role, argument, expected.as_ref(), nested);
                }
                TyArg::Origin(..) => {}
            }
        }
    }

    /// A value argument: a residual checked at the `expected` kind its
    /// binder declares, a closed value or placeholder by its parts.
    fn argument(
        &mut self,
        role: &str,
        argument: &TyArg,
        expected: Option<&MetaTy>,
        nested: &mut Vec<(ParamId, MetaTy)>,
    ) {
        // A type node's type is walked as a type argument's is.
        if let Some(ty) = argument.as_type_value() {
            return self.walk_in(role, ty, nested);
        }
        match (argument.as_residual(), expected) {
            (Some(expr), Some(expected)) => {
                self.expr(role, "value argument", expr, expected, nested);
            }
            (Some(expr), None) => self.expr_nodes(role, "value argument", expr, nested),
            (None, _) => {
                if let Some(value) = argument.as_value() {
                    self.value(role, value, nested);
                }
            }
        }
    }

    /// A closed value's parts.
    fn value(&mut self, role: &str, value: &CtValue, nested: &mut Vec<(ParamId, MetaTy)>) {
        match value {
            CtValue::Type(ty) => self.walk_in(role, ty, nested),
            CtValue::Tuple(values)
            | CtValue::List(values)
            | CtValue::Set {
                elements: values, ..
            } => {
                for value in values {
                    self.value(role, value, nested);
                }
            }
            _ => {}
        }
    }

    /// An expression in a slot of kind `expected`: its own kind, then every
    /// reference below it.
    fn expr(
        &mut self,
        role: &str,
        slot: &str,
        expr: &ParamExpr,
        expected: &MetaTy,
        nested: &mut Vec<(ParamId, MetaTy)>,
    ) {
        if expr.meta().erased() != expected.erased()
            && !expr.meta().is_trait_metatype_of(expected)
            && !expr.meta().is_list_of(expected)
        {
            self.errors.push(format!(
                "{} {role} has {slot} `{expr}` of kind `{}`, not `{expected}`",
                self.head,
                expr.meta()
            ));
        }
        self.expr_nodes(role, slot, expr, nested);
    }

    fn expr_nodes(
        &mut self,
        role: &str,
        slot: &str,
        expr: &ParamExpr,
        nested: &mut Vec<(ParamId, MetaTy)>,
    ) {
        let mut embedded = Vec::new();
        let mut references = Vec::new();
        let mut findings = Vec::new();
        expr.visit(&mut |node| {
            embedded.extend(node.embedded_types().into_iter().cloned());
            match node.kind() {
                ParamKind::DeclRef(reference) => {
                    references.push((
                        reference.id.clone(),
                        reference.name.to_string(),
                        Some(node.meta().clone()),
                    ));
                }
                ParamKind::Hole { .. } => {
                    findings.push(format!("{slot} `{expr}` holds an unbound hole"));
                }
                ParamKind::Unsolved => {
                    findings.push(format!(
                        "{slot} `{expr}` holds an unsolved parameter, which cannot cross into MIR"
                    ));
                }
                // A list of values is the sequence of a local display
                // binding, which an element or a length query reads.
                ParamKind::Apply { .. }
                    if !matches!(node.meta(), MetaTy::Value(_))
                        && !matches!(node.meta(), MetaTy::ParamList(element)
                            if matches!(**element, MetaTy::Value(_))) =>
                {
                    findings.push(format!(
                        "{slot} `{expr}` applies to a `{}` result, not a value",
                        node.meta()
                    ));
                }
                _ => {}
            }
        });
        for finding in findings {
            self.errors.push(format!("{} {role} {finding}", self.head));
        }
        let mut removed = self.removed_application_references(expr);
        for (id, name, meta) in references {
            let erasable = removed
                .get_mut(&id)
                .filter(|count| **count > 0)
                .map(|count| *count -= 1)
                .is_some();
            self.erasable += usize::from(erasable);
            self.reference(role, &id, &name, meta.as_ref(), nested);
            self.erasable -= usize::from(erasable);
        }
        for ty in embedded {
            self.walk_in(role, &ty, nested);
        }
    }

    /// How many times `expr` spells each binder inside an application's
    /// argument for a binder the lifted body it applies removed, by the
    /// body's snapshot of that body's removals.
    fn removed_application_references(&self, expr: &ParamExpr) -> HashMap<ParamId, usize> {
        let mut counts = HashMap::new();
        expr.visit(&mut |node| {
            let ParamKind::Apply { function, args } = node.kind() else {
                return;
            };
            let Some((removed, declaration)) = self
                .callee_removed_params
                .iter()
                .find(|(callee, _)| callee == function)
                .filter(|_| mojito_symbol::symbol::lifted_owner(function).is_some())
                .zip(self.declarations.function(function))
            else {
                return;
            };
            for (arg, decl) in args.iter().zip(declaration.application_view().iter()) {
                if removed.1.contains(decl.id()) {
                    arg.visit(&mut |inner| {
                        if let ParamKind::DeclRef(reference) = inner.kind() {
                            *counts.entry(reference.id.clone()).or_default() += 1;
                        }
                    });
                }
            }
        });
        counts
    }

    /// One reference to the binder `id`, spelled `name`, of kind `meta` when
    /// the reference records one.
    fn reference(
        &mut self,
        role: &str,
        id: &ParamId,
        name: &str,
        meta: Option<&MetaTy>,
        nested: &[(ParamId, MetaTy)],
    ) {
        if is_contract_binder(id) {
            return;
        }
        let declared = nested
            .iter()
            .rev()
            .find(|(nested, _)| nested == id)
            .map(|(_, kind)| kind)
            .or_else(|| self.scope.kinds.get(id))
            .or_else(|| {
                (self.erasable > 0)
                    .then(|| self.scope.erased.get(id))
                    .flatten()
            });
        match declared {
            None => self.errors.push(format!(
                "{} {role} names parameter `{name}` of `{}` that no enclosing declaration binds",
                self.head, id.owner
            )),
            Some(declared) => {
                // A pack spread is the pack's own `TyKind::Param`
                // (`types::pack_spread`), so a type reference to a variadic
                // binder is well-kinded.
                if let Some(meta) = meta
                    && meta != declared
                    && !meta.is_unresolved_struct(declared)
                    && !(meta.is_type() && declared.is_type_list())
                {
                    self.errors.push(format!(
                        "{} {role} names parameter `{name}` as `{meta}`, declared `{declared}`",
                        self.head
                    ));
                }
            }
        }
    }
}

/// Every site of the body, each with the role its finding spells, held to
/// the function's scope.
impl TypeVisitor for ScopeCx<'_> {
    type Error = std::convert::Infallible;

    fn visit_instruction(&mut self, instruction: &MirInstr) -> Result<(), Self::Error> {
        self.family = Family::of(instruction);
        self.callee = match instruction {
            MirInstr::MethodCall { resolved, .. } => resolved.clone(),
            MirInstr::CallParam { callee, .. } => Some(callee.requirement.clone()),
            MirInstr::Index {
                call: Some(call), ..
            }
            | MirInstr::MultiIndex {
                call: Some(call), ..
            }
            | MirInstr::MultiSet { call, .. } => Some(call.target.clone()),
            _ => None,
        };
        walk_instruction(self, instruction)
    }

    fn visit_ty(&mut self, ty: &Ty, site: TySite) -> Result<(), Self::Error> {
        self.walk(&self.family.ty_role(site), ty);
        Ok(())
    }

    fn visit_ty_arg(&mut self, arg: &TyArg) -> Result<(), Self::Error> {
        let role = self.family.argument_role();
        match arg {
            // A pack bound to a list computed from packs still open (a
            // concatenation a call's collector takes) is that list.
            TyArg::Ty(ty) if let Some(list) = mojito_types::types::list_spread(ty) => {
                self.expr(
                    role,
                    "spread list",
                    list,
                    &MetaTy::type_list(),
                    &mut Vec::new(),
                );
            }
            TyArg::Ty(ty) => self.walk(role, ty),
            argument @ TyArg::Val(_) => self.argument(role, argument, None, &mut Vec::new()),
            TyArg::Origin(..) => {}
        }
        Ok(())
    }

    fn visit_variant_alternatives(&mut self, alternatives: &[Ty]) -> Result<(), Self::Error> {
        for ty in alternatives {
            self.walk("variant alternative", ty);
        }
        Ok(())
    }

    fn visit_variant_index(
        &mut self,
        index: &mojito_types::types::VariantIndex,
    ) -> Result<(), Self::Error> {
        if let mojito_types::types::VariantIndex::Expr(value) = index {
            let role = "variant alternative";
            self.expr_nodes(role, role, value, &mut Vec::new());
        }
        Ok(())
    }

    fn visit_field_index(
        &mut self,
        index: &mojito_types::types::FieldIndex,
    ) -> Result<(), Self::Error> {
        if let mojito_types::types::FieldIndex::Expr(value) = index {
            let role = "field index";
            self.expr_nodes(role, role, value, &mut Vec::new());
        }
        Ok(())
    }

    fn visit_field_step(&mut self, step: &Proj, _: Option<&Ty>) -> Result<(), Self::Error> {
        if let Proj::FieldAt(index) = step {
            let role = "field step";
            self.expr_nodes(role, role, index, &mut Vec::new());
        }
        Ok(())
    }

    fn visit_lane_mask(&mut self, mask: &mojito_types::types::LaneMask) -> Result<(), Self::Error> {
        let role = "lane mask";
        for value in mask.expressions() {
            self.expr_nodes(role, role, value, &mut Vec::new());
        }
        Ok(())
    }

    fn visit_param_arg(
        &mut self,
        arg: &MirParamArg,
        site: ParamArgSite,
    ) -> Result<(), Self::Error> {
        let role = match site {
            ParamArgSite::Call | ParamArgSite::Subscript => "parameter argument",
        };
        if let Some(expr) = &arg.expr {
            self.expr_nodes(role, role, expr, &mut Vec::new());
        }
        Ok(())
    }

    fn visit_param_decls(
        &mut self,
        decls: &[ParamDecl],
        site: ParamDeclSite,
    ) -> Result<(), Self::Error> {
        let role = match site {
            ParamDeclSite::CallableContract => "callable contract",
            ParamDeclSite::MethodContract => "method contract",
            ParamDeclSite::SubscriptContract => "subscript contract",
        };
        // A contract restates its callee's declarations as the callee
        // declares them: their types name the callee's binders and its
        // struct's, which the call's instantiated arguments bind.
        let mut nested: Vec<(ParamId, MetaTy)> = self
            .callee
            .as_deref()
            .map_or_default(|callee| Scope::of_function(callee, self.declarations).kinds)
            .into_iter()
            .collect();
        self.param_decls(role, decls, &mut nested);
        Ok(())
    }

    fn visit_constant(&mut self, constant: &Const) -> Result<(), Self::Error> {
        let (role, slot) = match self.family {
            Family::ComptimeIf => ("compile-time if", "condition value"),
            Family::ComptimeAssert => ("compile-time assertion", "condition value"),
            Family::ComptimeAssertMessage => {
                ("compile-time assertion message", "assertion message")
            }
            _ => ("parameter constant", "parameter constant"),
        };
        if self.family == Family::ComptimeAssert {
            self.family = Family::ComptimeAssertMessage;
        }
        if let Const::Param(value) = constant {
            self.expr_nodes(role, slot, value, &mut Vec::new());
        }
        Ok(())
    }

    fn visit_param_ref(&mut self, param: &ParamRef) -> Result<(), Self::Error> {
        let role = match self.family {
            Family::ComptimeFor => "compile-time loop",
            _ => "constructed type parameter",
        };
        self.reference(role, &param.id, &param.name, None, &[]);
        Ok(())
    }

    /// Every expression of a compile-time loop's sequence is well-kinded.
    fn visit_sequence(
        &mut self,
        source: &mojito_checked::checked::ComptimeSequence,
    ) -> Result<(), Self::Error> {
        let role = "compile-time loop";
        for expression in source.expressions() {
            // A sequence the elaborator evaluates is the application of its
            // thunk, a list of values; its arguments are held to every
            // expression's rules.
            let operands: Vec<&ParamExpr> = match expression.kind() {
                ParamKind::Apply { args, .. }
                    if matches!(expression.meta(), MetaTy::ParamList(element)
                        if matches!(**element, MetaTy::Value(_))) =>
                {
                    args.iter().collect()
                }
                _ => vec![expression],
            };
            for operand in operands {
                self.expr_nodes(role, "compile-time loop sequence", operand, &mut Vec::new());
            }
        }
        Ok(())
    }
}

/// The origin binders of `decls` whose `_mlir_origin=` names a raw origin
/// the list does not declare raw ([`ParamDecl::Origin::mlir_origin`]), as
/// upstream's `Origin[_mlir_origin=r]` requires `r` to be a
/// `_LitOriginTypeOfMut` binder.
fn misnamed_raw_origins(decls: &[ParamDecl]) -> Vec<String> {
    decls
        .iter()
        .filter_map(|decl| match decl {
            ParamDecl::Origin {
                name,
                mlir_origin: Some(raw),
                ..
            } if !decls.iter().any(|sibling| {
                matches!(sibling, ParamDecl::Origin { origin, lit: true, .. } if origin == raw)
            }) =>
            {
                Some(format!(
                    "origin binder '{name}' names raw origin #{}, which its list does not declare raw",
                    raw.0
                ))
            }
            _ => None,
        })
        .collect()
}

/// Why `args`, the arguments of an instance of a struct declaring
/// `binders`, are not one per declared parameter with each origin at its
/// binder's position, each origin's `mut=` value at its own: `None` when
/// they are, or when the struct declares no origin binder (an elaborated
/// instance's declaration keeps none). An application to no argument of a
/// struct declaring parameters names no instance, as upstream's `Self`
/// spells every parameter, unless the struct is keyed on one type pack
/// (`Tuple()`, the empty application).
fn misplaced_instance_argument(binders: &[ParamDecl], args: &[TyArg]) -> Option<String> {
    if args.is_empty() {
        return (!binders.is_empty() && ParamDecl::sole_type_pack(binders).is_none()).then(|| {
            format!(
                "no arguments where its struct declares {} parameters",
                binders.len()
            )
        });
    }
    if !binders.iter().any(ParamDecl::is_origin) {
        return None;
    }
    if args.len() != binders.len() {
        return Some(format!(
            "{} arguments where its struct declares {} parameters",
            args.len(),
            binders.len()
        ));
    }
    binders
        .iter()
        .zip(args)
        .position(|(decl, argument)| decl.is_origin() != matches!(argument, TyArg::Origin(..)))
        .map(|position| {
            format!(
                "an argument out of place at position {position}, its binder `{}`",
                binders[position].name()
            )
        })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::mir::MirStructDeclaration;
    use mojito_types::param_expr::{ParamContext, ParamRef};
    use mojito_types::symbol_ref::SymbolRef;

    fn binder(owner: &str, slot: usize, name: &str) -> ParamRef {
        ParamRef {
            id: ParamId::new(owner, slot),
            name: name.into(),
        }
    }

    /// `SIMDLength(lanes)`, the length a vector of `lanes` lanes holds.
    fn length_of(lanes: &ParamExpr) -> ParamExpr {
        mojito_types::types::simd_length_converted(
            &ParamContext::detached(),
            "SIMDLength.__init__$ov$Int",
            lanes,
        )
        .expect("an Int converts")
    }

    fn function_with(reg_types: Vec<Ty>) -> MirFunction {
        MirFunction {
            body: MirBlock {
                instrs: Vec::new(),
                term: MirTerm::TryYield(Vec::new()),
            },
            n_regs: reg_types.len() as u32,
            n_vars: 0,
            var_names: Vec::new(),
            n_params: 0,
            param_types: Vec::new(),
            owned_params: Vec::new(),
            deinit_params: Vec::new(),
            ref_params: Vec::new(),
            returns_reference: false,
            ref_bindings: std::collections::BTreeSet::new(),
            var_tys: HashMap::new(),
            ret_ty: Some(Ty::none()),
            raises: false,
            error_ty: None,
            error_slot: None,
            entry_regs: Vec::new(),
            spans: crate::mir::SpanTable(HashMap::new()),
            reg_types: reg_types
                .into_iter()
                .enumerate()
                .map(|(index, ty)| (index as u32, ty))
                .collect(),
            removed_params: Vec::new(),
            callee_removed_params: Vec::new(),
            callee_removed_args: Vec::new(),
            removed_args: Vec::new(),
            lowered_calls: Vec::new(),
            fresh_splices: Vec::new(),
        }
    }

    fn declarations(name: &str, decls: Vec<ParamDecl>) -> MirDeclarations {
        MirDeclarations {
            structs: Vec::new(),
            functions: vec![MirFunctionDeclaration {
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
                kw_variadic_index: None,
                positional_only: None,
                keyword_only: None,
                param_decls: decls,
                has_receiver: false,
                receiver_convention: None,
                param_conventions: Vec::new(),
                ret_ty: Ty::none(),
                returns_reference: false,
                raises: false,
                error_ty: None,
                ref_params: Vec::new(),
                param_writes: Vec::new(),
                reference_binders: Vec::new(),
                availability: Vec::new(),
                enclosing: None,
                region_binders: Vec::new(),
                inline: mojito_checked::declaration::InlineLevel::default(),
                provenance: mojito_checked::declaration::FunctionProvenance::default(),
            }],
            traits: Vec::new(),
            imported: None,
            collectors: crate::mir::variadics::CollectorParams::default(),
        }
    }

    /// `B[o: ImmOrigin, n: Int]`'s declared list.
    fn origin_first() -> Vec<ParamDecl> {
        vec![
            ParamDecl::Origin {
                id: ParamId::new("B", 0),
                name: "o".into(),
                origin: mojito_types::origin::OriginParamId(0),
                mutability: mojito_types::types::OriginMutability::Fixed(false),
                infer_only: false,
                keyword_only: false,
                lit: false,
                mlir_origin: None,
            },
            value_decl("B", 1, "n", Ty::int()),
        ]
    }

    #[test]
    fn an_instance_holds_its_origin_at_its_binders_position() {
        let origin = TyArg::origin(mojito_types::origin::Origin::Static);
        let n = TyArg::value(mojito_types::ct::CtValue::Int(1));
        assert_eq!(
            misplaced_instance_argument(&origin_first(), &[origin.clone(), n.clone()]),
            None
        );
        assert!(misplaced_instance_argument(&origin_first(), &[]).is_some());
        assert!(misplaced_instance_argument(&origin_first(), &[n.clone(), origin]).is_some());
        assert!(misplaced_instance_argument(&origin_first(), &[n]).is_some());
    }

    /// `f[m: Bool, r: _LitOriginTypeOfMut[m], //, o: Origin[mut=m,
    /// _mlir_origin=r]]`'s declared list, `o` naming the binder at
    /// `mlir_origin`, which is raw when `raw` holds.
    fn linked_origin(mlir_origin: u32, raw: bool) -> Vec<ParamDecl> {
        let m = binder("f", 0, "m");
        let origin = |slot: u32, name: &str, lit: bool, link| ParamDecl::Origin {
            id: ParamId::new("f", slot as usize),
            name: name.into(),
            origin: mojito_types::origin::OriginParamId(slot),
            mutability: mojito_types::types::OriginMutability::Binder(m.clone()),
            infer_only: lit,
            keyword_only: false,
            lit,
            mlir_origin: link,
        };
        vec![
            value_decl("f", 0, "m", Ty::bool()),
            origin(1, "r", raw, None),
            origin(
                2,
                "o",
                false,
                Some(mojito_types::origin::OriginParamId(mlir_origin)),
            ),
        ]
    }

    #[test]
    fn scope_accepts_an_origin_binder_naming_its_raw_sibling() {
        let declarations = declarations("f", linked_origin(1, true));
        assert_eq!(
            findings(&function_with(Vec::new()), &declarations),
            Vec::<String>::new()
        );
    }

    #[test]
    fn scope_rejects_an_origin_binder_naming_no_raw_sibling() {
        for (link, raw) in [(1, false), (3, true)] {
            let declarations = declarations("f", linked_origin(link, raw));
            let found = findings(&function_with(Vec::new()), &declarations);
            assert!(
                found.iter().any(|finding| finding.contains(&format!(
                    "origin binder 'o' names raw origin #{link}, which its list does not declare raw"
                ))),
                "{found:?}"
            );
        }
    }

    fn value_decl(owner: &str, slot: usize, name: &str, ty: Ty) -> ParamDecl {
        ParamDecl::Value {
            id: ParamId::new(owner, slot),
            name: name.to_string(),
            ty,
            default: None,
            callable_default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        }
    }

    fn findings(function: &MirFunction, declarations: &MirDeclarations) -> Vec<String> {
        let mut errors = Vec::new();
        verify_scope("f", function, declarations, &mut errors);
        errors
    }

    /// A vector over the body's own value binders is well-scoped and
    /// well-kinded in parametric MIR, and still rejected concrete.
    #[test]
    fn scope_accepts_a_symbolic_vector_over_declared_binders() {
        let context = ParamContext::detached();
        let dt = context.decl_ref(ParamId::new("f", 0), "dt", MetaTy::value(Ty::dtype()));
        let width = context.decl_ref(ParamId::new("f", 1), "width", MetaTy::int());
        let symbolic = Ty::simd(SimdDtype::Expr(dt), SimdWidth::Expr(length_of(&width)));
        let function = function_with(vec![symbolic]);
        let declarations = declarations(
            "f",
            vec![
                value_decl("f", 0, "dt", Ty::dtype()),
                value_decl("f", 1, "width", Ty::int()),
            ],
        );
        assert_eq!(findings(&function, &declarations), Vec::<String>::new());
        let concrete = super::super::concrete_function_findings("f", &function, None);
        assert!(
            concrete
                .iter()
                .any(|finding| finding.contains("keeps symbolic type")),
            "{concrete:?}"
        );
    }

    /// A struct's own `mut=` binder at its slot beside an unbound origin
    /// names a binder outside the body's scope: every type the check
    /// emits decides its parameters, as upstream's does.
    #[test]
    fn scope_rejects_a_struct_s_own_mut_binder_outside_its_declaration() {
        let context = ParamContext::detached();
        let own = context.decl_ref(ParamId::new("S", 0), "m", MetaTy::bool());
        let undecided: Ty = TyKind::Struct(
            SymbolRef::new("S"),
            vec![
                TyArg::expr(own),
                TyArg::origin(mojito_types::origin::Origin::Unbound),
            ],
        )
        .into();
        let found = findings(
            &function_with(vec![undecided]),
            &declarations("f", Vec::new()),
        );
        assert!(
            found
                .iter()
                .any(|finding| finding.contains("names parameter `m` of `S`")),
            "{found:?}"
        );
    }

    /// A struct type's unsolved `mut=` slot beside an unbound origin is the
    /// check's inference state, which no emitted type holds.
    #[test]
    fn scope_rejects_a_struct_s_unsolved_mut_slot() {
        let unsolved = ParamContext::detached().unsolved(MetaTy::bool());
        let undecided: Ty = TyKind::Struct(
            SymbolRef::new("S"),
            vec![
                TyArg::expr(unsolved),
                TyArg::origin(mojito_types::origin::Origin::Unbound),
            ],
        )
        .into();
        let found = findings(
            &function_with(vec![undecided]),
            &declarations("f", Vec::new()),
        );
        assert!(
            found
                .iter()
                .any(|finding| finding.contains("holds an unsolved parameter")),
            "{found:?}"
        );
    }

    /// A binder of another declaration, a width of the wrong kind, and a
    /// reference whose kind is not the declared one are each a finding.
    #[test]
    fn scope_rejects_unbound_and_mistyped_binders() {
        let context = ParamContext::detached();
        let foreign = context.decl_ref(ParamId::new("g", 0), "n", MetaTy::int());
        let flag = context.decl_ref(ParamId::new("f", 0), "flag", MetaTy::bool());
        let declarations = declarations("f", vec![value_decl("f", 0, "flag", Ty::bool())]);
        let unbound = function_with(vec![Ty::simd(
            SimdDtype::Known(mojito_ast::ast::Dtype::Int32),
            SimdWidth::Expr(length_of(&foreign)),
        )]);
        assert!(
            findings(&unbound, &declarations)
                .iter()
                .any(|finding| finding.contains("no enclosing declaration binds")),
        );
        let mistyped = function_with(vec![Ty::simd(
            SimdDtype::Known(mojito_ast::ast::Dtype::Int32),
            SimdWidth::Expr(flag),
        )]);
        assert!(
            findings(&mistyped, &declarations)
                .iter()
                .any(|finding| finding.contains("of kind `Bool`, not `SIMDLength`")),
        );
        let misdeclared = function_with(vec![
            TyKind::Param {
                binder: binder("f", 0, "flag"),
                bounds: Vec::new(),
                callable_bound: None,
                trait_param: None,
            }
            .into(),
        ]);
        assert!(
            findings(&misdeclared, &declarations)
                .iter()
                .any(|finding| finding.contains("no enclosing declaration binds")
                    || finding.contains("declared `Bool`")),
        );
    }

    /// A method call's solved argument is scope-checked like any type the
    /// body spells: one naming a binder no enclosing declaration declares is
    /// a finding.
    #[test]
    fn scope_rejects_a_method_argument_over_an_unbound_binder() {
        let declarations = declarations("f", Vec::new());
        let mut function = function_with(vec![Ty::none(), Ty::none()]);
        function.body.instrs.push(
            MirInstr::MethodCall {
                dest: Reg(1),
                recv: Reg(0),
                method: "show".into(),
                resolved: Some(SymbolRef::new("S.show")),
                raises: None,
                reference_result: None,
                result_adapter: None,
                args: Vec::new(),
                recv_writes: false,
                receiver_convention: None,
                capture_accesses: Vec::new(),
                param_arg_regs: Vec::new(),
                param_decls: Vec::new(),
                instantiated_args: vec![TyArg::Ty(
                    TyKind::Param {
                        binder: binder("g", 0, "T"),
                        bounds: Vec::new(),
                        callable_bound: None,
                        trait_param: None,
                    }
                    .into(),
                )],
                spread: None,
                refined_bound: None,
            }
            .into(),
        );
        assert!(
            findings(&function, &declarations)
                .iter()
                .any(|finding| finding.contains("instantiated argument")
                    && finding.contains("no enclosing declaration binds")),
            "{:?}",
            findings(&function, &declarations)
        );
    }

    /// A parameter the generator removed stays in scope inside a struct
    /// argument whose layout does not read it, which an instance erases
    /// (`_REMOVED_ARG`), and nowhere else.
    #[test]
    fn scope_keeps_a_removed_parameter_in_struct_arguments_only() {
        let context = ParamContext::detached();
        let n = context.decl_ref(ParamId::new("f", 0), "n", MetaTy::int());
        let mut declarations = declarations("f", vec![value_decl("f", 0, "n", Ty::int())]);
        declarations.structs.push(MirStructDeclaration {
            name: "Box".into(),
            module: String::new(),
            fields: vec![("v".into(), Ty::int())],
            param_decls: vec![value_decl("Box", 0, "n", Ty::int())],
            explicit_destructors: HashMap::new(),
            provided_defaults: Vec::new(),
            explicit_destroy: None,
            conformances: Vec::new(),
            declared: Vec::new(),
            register_passable: false,
            transparent_wrapper: false,
            associated_types: Vec::new(),
            parameterized_associated_types: Vec::new(),
            associated_values: Vec::new(),
            parameterized_associated_values: Vec::new(),
            witness_tables: Vec::new(),
            members: Vec::new(),
        });
        let boxed = TyKind::Struct(SymbolRef::new("Box"), vec![TyArg::expr(n.clone())]);
        let mut erased = function_with(vec![boxed.into()]);
        erased.removed_params = vec![ParamId::new("f", 0)];
        assert_eq!(findings(&erased, &declarations), Vec::<String>::new());
        let mut read = function_with(vec![Ty::simd(
            SimdDtype::Known(mojito_ast::ast::Dtype::Int32),
            SimdWidth::Expr(length_of(&n)),
        )]);
        read.removed_params = vec![ParamId::new("f", 0)];
        let found = findings(&read, &declarations);
        assert!(
            found
                .iter()
                .any(|finding| finding.contains("no enclosing declaration binds")),
            "{found:?}"
        );
    }

    /// A parameter the generator removed stays in scope as an application's
    /// argument for a binder the lifted body it applies removed too, by the
    /// body's snapshot of that body's removals, and nowhere else.
    #[test]
    fn scope_keeps_a_removed_parameter_in_a_removed_application_argument() {
        let context = ParamContext::detached();
        let n = context.decl_ref(ParamId::new("f", 0), "n", MetaTy::int());
        let lifted = "$comptime$f$0";
        let mut declarations = declarations("f", vec![value_decl("f", 0, "n", Ty::int())]);
        let mut thunk = declarations.functions[0].clone();
        thunk.lowered_name = lifted.into();
        declarations.functions.push(thunk);
        let width = |argument: &ParamExpr| {
            Ty::simd(
                SimdDtype::Known(mojito_ast::ast::Dtype::Int32),
                SimdWidth::Expr(length_of(&context.apply(
                    lifted,
                    std::slice::from_ref(argument),
                    MetaTy::int(),
                ))),
            )
        };
        let mut erased = function_with(vec![width(&n)]);
        erased.removed_params = vec![ParamId::new("f", 0)];
        erased.callee_removed_params = vec![(lifted.into(), vec![ParamId::new("f", 0)])];
        assert_eq!(findings(&erased, &declarations), Vec::<String>::new());
        let mut kept = erased;
        kept.callee_removed_params = vec![(lifted.into(), Vec::new())];
        let found = findings(&kept, &declarations);
        assert!(
            found
                .iter()
                .any(|finding| finding.contains("no enclosing declaration binds")),
            "{found:?}"
        );
    }

    /// A removed argument is used by nothing but a drop that runs no code:
    /// its drop is no use, and any other instruction naming it is.
    #[test]
    fn scope_rejects_a_removed_argument_the_body_uses() {
        let mut declarations = declarations("f", Vec::new());
        let declaration = &mut declarations.functions[0];
        declaration.param_names = vec!["a".to_string()];
        declaration.param_types = vec![Ty::int()];
        declaration.defaults = vec![None];
        declaration.required = vec![true];
        declaration.param_conventions = vec![None];
        declaration.ref_params = vec![false];
        declaration.param_writes = vec![false];
        let with = |instrs: Vec<MirInstr>| MirFunction {
            body: MirBlock {
                instrs: crate::mir::unlocated(instrs),
                term: MirTerm::Return(None),
            },
            n_regs: 1,
            n_vars: 1,
            var_names: vec!["a".to_string()],
            n_params: 1,
            param_types: vec![Ty::int()],
            owned_params: vec![true],
            deinit_params: vec![false],
            ref_params: vec![false],
            var_tys: HashMap::from([(0, Ty::int())]),
            removed_args: vec![0],
            lowered_calls: Vec::new(),
            fresh_splices: Vec::new(),
            ..function_with(vec![Ty::int()])
        };
        let dropped = with(vec![MirInstr::DropVar {
            var: 0,
            destructor: None,
        }]);
        assert_eq!(findings(&dropped, &declarations), Vec::<String>::new());
        let read = with(vec![MirInstr::UseVar {
            dest: Reg(0),
            var: 0,
            mode: crate::mir::UseMode::Copy,
            constructor: None,
        }]);
        assert_eq!(
            findings(&read, &declarations),
            vec!["MIR function 'f' removes argument slot 0, which it uses".to_string()]
        );
    }

    /// A removed argument the body only forwards to a callee's removed
    /// argument is unused, but only for a callee its snapshot names.
    #[test]
    fn scope_reads_a_forward_to_a_removed_argument_through_the_snapshot() {
        let mut declarations = declarations("f", Vec::new());
        let declaration = &mut declarations.functions[0];
        declaration.param_names = vec!["a".to_string()];
        declaration.param_types = vec![Ty::int()];
        declaration.defaults = vec![None];
        declaration.required = vec![true];
        declaration.param_conventions = vec![None];
        declaration.ref_params = vec![false];
        declaration.param_writes = vec![false];
        let mut callee = declarations.functions[0].clone();
        callee.lowered_name = "g".to_string();
        declarations.functions.push(callee);
        let forward = |snapshot: Vec<(String, Vec<mojito_hir::hir::VarId>)>| MirFunction {
            body: MirBlock {
                instrs: vec![
                    MirInstr::UseVar {
                        dest: Reg(0),
                        var: 0,
                        mode: crate::mir::UseMode::Copy,
                        constructor: None,
                    }
                    .into(),
                    MirInstr::Call {
                        dest: Reg(1),
                        func: crate::mir::FuncRef::named("g"),
                        raises: None,
                        args: vec![Reg(0)],
                        capture_accesses: Vec::new(),
                        param_arg_regs: Vec::new(),
                        receiver: None,
                        instantiated_args: Vec::new(),
                        spread: None,
                    }
                    .into(),
                ],
                term: MirTerm::Return(None),
            },
            n_regs: 2,
            n_vars: 1,
            var_names: vec!["a".to_string()],
            n_params: 1,
            param_types: vec![Ty::int()],
            owned_params: vec![false],
            deinit_params: vec![false],
            ref_params: vec![false],
            var_tys: HashMap::from([(0, Ty::int())]),
            removed_args: vec![0],
            lowered_calls: Vec::new(),
            fresh_splices: Vec::new(),
            callee_removed_args: snapshot,
            ..function_with(vec![Ty::int(), Ty::int()])
        };
        assert_eq!(
            findings(&forward(vec![("g".to_string(), vec![0])]), &declarations),
            Vec::<String>::new()
        );
        assert_eq!(
            findings(&forward(Vec::new()), &declarations),
            vec!["MIR function 'f' removes argument slot 0, which it uses".to_string()]
        );
    }

    /// A pack element over a declared variadic binder and its loop index is
    /// in scope, and a contract binder is bound by its contract.
    #[test]
    fn scope_accepts_pack_elements_and_contract_binders() {
        let context = ParamContext::detached();
        let pack = context.decl_ref(
            ParamId::new("Bag", 0),
            "Ts",
            MetaTy::type_pack_of(&[], None),
        );
        let index = context.decl_ref(ParamId::new("Bag.first", 0), "i", MetaTy::int());
        let element = context.list_get(&pack, &index).expect("element builds");
        let callable = context.decl_ref(ParamId::new("$callable", 0), "index", MetaTy::int());
        let function = function_with(vec![
            TyKind::Dependent(DependentType::Parameter(element)).into(),
            Ty::simd(
                SimdDtype::Known(mojito_ast::ast::Dtype::Int32),
                SimdWidth::Expr(length_of(&callable)),
            ),
        ]);
        let mut declarations = declarations(
            "Bag.first",
            vec![value_decl("Bag.first", 0, "i", Ty::int())],
        );
        declarations.structs.push(MirStructDeclaration {
            name: "Bag".into(),
            module: String::new(),
            fields: Vec::new(),
            param_decls: vec![ParamDecl::Type {
                id: ParamId::new("Bag", 0),
                name: "Ts".into(),
                bounds: Vec::new(),
                trait_param: None,
                callable_bound: None,
                default: None,
                infer_only: false,
                keyword_only: false,
                variadic: true,
                constraints: Vec::new(),
            }],
            explicit_destructors: HashMap::new(),
            provided_defaults: Vec::new(),
            explicit_destroy: None,
            conformances: Vec::new(),
            declared: Vec::new(),
            register_passable: false,
            transparent_wrapper: false,
            associated_types: Vec::new(),
            parameterized_associated_types: Vec::new(),
            associated_values: Vec::new(),
            parameterized_associated_values: Vec::new(),
            witness_tables: Vec::new(),
            members: Vec::new(),
        });
        let mut errors = Vec::new();
        verify_scope("Bag.first", &function, &declarations, &mut errors);
        assert_eq!(errors, Vec::<String>::new());
    }

    /// A type naming the binder `T` of `g`, which no declaration of `f`
    /// encloses.
    pub(in crate::mir::verify) fn foreign_param() -> Ty {
        TyKind::Param {
            binder: binder("g", 0, "T"),
            bounds: Vec::new(),
            callable_bound: None,
            trait_param: None,
        }
        .into()
    }

    pub(in crate::mir::verify) fn reference_to(referent: Ty) -> mojito_types::origin::RefTy {
        mojito_types::origin::RefTy {
            referent,
            origin: mojito_types::origin::Origin::Untracked { mutable: false },
            mutability: mojito_types::origin::Mutability::Immutable,
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        }
    }

    /// A method call returning a reference to `referent`, with `slots` for
    /// its bracket arguments and `decls` for its contract.
    pub(in crate::mir::verify) fn method_call(
        referent: Ty,
        slots: Vec<MirParamArg>,
        decls: Vec<ParamDecl>,
    ) -> MirInstr {
        MirInstr::MethodCall {
            dest: Reg(1),
            recv: Reg(0),
            method: "get".into(),
            resolved: Some(SymbolRef::new("S.get")),
            raises: None,
            reference_result: Some(Box::new(reference_to(referent))),
            result_adapter: None,
            args: Vec::new(),
            recv_writes: false,
            receiver_convention: None,
            capture_accesses: Vec::new(),
            param_arg_regs: slots,
            param_decls: decls,
            instantiated_args: Vec::new(),
            spread: None,
            refined_bound: None,
        }
    }

    /// A subscript read whose one parameter is `parameter` and whose
    /// reference result is to `referent`.
    pub(in crate::mir::verify) fn subscript(parameter: Ty, referent: Ty) -> MirInstr {
        MirInstr::Index {
            dest: Reg(1),
            base: Reg(0),
            index: Reg(0),
            call: Some(Box::new(crate::mir::MirSubscriptCall {
                target: SymbolRef::new("S.__getitem__"),
                raises: None,
                result_ty: Ty::int(),
                receiver_requires_place: false,
                receiver_convention: None,
                arguments: vec![mojito_checked::checked::CheckedCallArgument {
                    source: mojito_checked::checked::CheckedCallArgumentSource::Positional(0),
                    parameter_ty: parameter,
                    requires_place: false,
                    convention: None,
                    by_address: false,
                }],
                capture_accesses: Vec::new(),
                reference_result: Some(reference_to(referent)),
                param_arg_regs: Vec::new(),
                param_decls: Vec::new(),
                instantiated_args: Vec::new(),
                refined_bound: None,
            })),
            intrinsic: None,
        }
    }

    fn findings_of(instruction: MirInstr) -> Vec<String> {
        let mut function = function_with(vec![Ty::none(), Ty::none()]);
        function.body.instrs.push(instruction.into());
        findings(&function, &declarations("f", Vec::new()))
    }

    fn unbound_in(found: &[String], role: &str) -> bool {
        found.iter().any(|finding| {
            finding.contains(&format!("{role} names parameter `T` of `g`"))
                && finding.contains("no enclosing declaration binds")
        })
    }

    /// A method call's and a subscript's reference result, and a
    /// subscript's parameter type, are held to the function's scope.
    #[test]
    fn scope_rejects_unbound_binders_in_call_results_and_parameters() {
        let found = findings_of(method_call(foreign_param(), Vec::new(), Vec::new()));
        assert!(unbound_in(&found, "reference result"), "{found:?}");
        let found = findings_of(subscript(foreign_param(), Ty::int()));
        assert!(unbound_in(&found, "subscript parameter"), "{found:?}");
        let found = findings_of(subscript(Ty::int(), foreign_param()));
        assert!(unbound_in(&found, "subscript contract"), "{found:?}");
    }

    /// A bracket argument's expression is held to the function's scope.
    #[test]
    fn scope_rejects_an_unbound_binder_in_a_bracket_argument() {
        let foreign = ParamContext::detached().decl_ref(ParamId::new("g", 0), "n", MetaTy::int());
        let slot = MirParamArg {
            name: None,
            value: None,
            expr: Some(foreign),
        };
        let found = findings_of(method_call(Ty::int(), vec![slot], Vec::new()));
        assert!(
            found
                .iter()
                .any(|finding| finding.contains("parameter argument")
                    && finding.contains("names parameter `n` of `g`")),
            "{found:?}"
        );
    }

    /// A contract's declarations may name its own binders, and no other.
    #[test]
    fn scope_brings_a_contract_s_own_binders_into_scope() {
        let own = |slot| TyKind::Param {
            binder: binder("S.get", slot, "T"),
            bounds: Vec::new(),
            callable_bound: None,
            trait_param: None,
        };
        let decls = |ty: Ty| {
            vec![
                ParamDecl::Type {
                    id: ParamId::new("S.get", 0),
                    name: "T".into(),
                    bounds: Vec::new(),
                    trait_param: None,
                    callable_bound: None,
                    default: None,
                    infer_only: false,
                    keyword_only: false,
                    variadic: false,
                    constraints: Vec::new(),
                },
                value_decl("S.get", 1, "v", ty),
            ]
        };
        let found = findings_of(method_call(Ty::int(), Vec::new(), decls(own(0).into())));
        assert_eq!(found, Vec::<String>::new());
        let found = findings_of(method_call(Ty::int(), Vec::new(), decls(foreign_param())));
        assert!(unbound_in(&found, "method contract"), "{found:?}");
    }
}
