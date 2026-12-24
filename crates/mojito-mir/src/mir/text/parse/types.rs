//! Type decoding: `Ty`, callable types, parameter declarations,
//! constraints, and comptime expressions/values.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangMethod;
use mojito_types::ct::FuncSymbolRef;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{FuncTy, GenericFuncTy, OriginMutability};
use mojito_types::types::{ScalarKind, TyKind};

impl Decoder {
    pub(super) fn ty(&mut self, value: &Value) -> Option<Ty> {
        match &value.kind {
            ValueKind::Atom(tag) if let Some(scalar) = ScalarKind::named(tag) => {
                self.scalar_atom(scalar, value)
            }
            ValueKind::Atom(tag) => Some(match tag.as_str() {
                "None" => Ty::none(),
                "Never" => Ty::never(),
                "Infer" => Ty::infer(),
                "TypeType" => TyKind::TypeType.into(),
                "KgenString" => TyKind::KgenString.into(),
                "PopIntLiteral" => TyKind::PopIntLiteral.into(),
                "PopFloatLiteral" => TyKind::PopFloatLiteral.into(),
                "KgenDeferred" => TyKind::KgenDeferred.into(),
                "lit_origin_set" => TyKind::LitOriginSet.into(),
                "KgenTarget" => TyKind::KgenTarget.into(),
                "index" => Ty::index(),
                "i1" => Ty::i1(),
                "ui8" => Ty::ui8(),
                "kgen_dtype" => Ty::kgen_dtype(),
                "Self" => Ty::self_type(),
                other => {
                    self.error(value.span, format!("unknown type `{other}`"));
                    return None;
                }
            }),
            ValueKind::Positional(tag, inner) => Some(match tag.as_str() {
                "overload" => TyKind::Overload(self.types(inner)).into(),
                "comptime_list" => TyKind::ComptimeList(self.ty(inner)?).into(),
                "param_list" => TyKind::ParamList(self.ty(inner)?).into(),
                "any_struct" => TyKind::AnyStruct(self.ty(inner)?).into(),
                "any_trait" => TyKind::AnyTrait(self.strings(inner)).into(),
                "trait_type" => TyKind::Trait(self.strings(inner)).into(),
                "tuple" => TyKind::Tuple(self.types(inner)).into(),
                "runtime_pack" => TyKind::RuntimePack(self.types(inner)).into(),
                "variadic_pack" => TyKind::VariadicPack(self.ty(inner)?).into(),
                "variant" => TyKind::Variant(self.types(inner)).into(),
                // A type-valued parameter expression; it folds back to the
                // type it denotes when the text spelled a closed one. A list
                // of types computed from packs is the spread a struct type's
                // one argument holds.
                "dependent_parameter" => {
                    let expr = self.param_expr(inner)?;
                    // A trait-valued parameter types the elements of the
                    // raw list it bounds (`KGENParamList[Trait]`).
                    if expr.meta().is_type_list()
                        || expr
                            .meta()
                            .as_value()
                            .is_some_and(|ty| matches!(ty.kind(), TyKind::AnyTrait(_)))
                    {
                        return Some(TyKind::Dependent(DependentType::Parameter(expr)).into());
                    }
                    if !expr.meta().is_type() {
                        self.error(
                            value.span,
                            format!(
                                "a dependent type needs a Type expression, not `{}`",
                                expr.meta()
                            ),
                        );
                        return None;
                    }
                    DependentType::resolve(expr)
                }
                other => {
                    self.error(value.span, format!("unknown type `{other}`"));
                    return None;
                }
            }),
            ValueKind::Record(tag, fields) => Some(match tag.as_str() {
                "func" => self.callable_ty(value, fields, false)?,
                "generic_func" => self.callable_ty(value, fields, true)?,
                "param" => {
                    let name = self.req(value, fields, "name", Self::symbol)?;
                    let id = self.binder_id(value, fields, &name)?;
                    let bounds = self.req(value, fields, "bounds", |d, v| Some(d.strings(v)))?;
                    let callable_bound = self.req(value, fields, "callable_bound", |d, v| {
                        Some(d.option_ty(Some(v)))
                    })?;
                    // Schema 1.231; written only for an existential bounded
                    // by a trait-valued binder.
                    let trait_param = self
                        .field(fields, "trait_param")
                        .ok()
                        .and_then(|v| self.binder_ref(v))
                        .map(Box::new);
                    self.unknown(
                        fields,
                        &[
                            "owner",
                            "slot",
                            "name",
                            "bounds",
                            "callable_bound",
                            "trait_param",
                        ],
                    );
                    TyKind::Param {
                        binder: mojito_types::param_expr::ParamRef {
                            id,
                            name: name.into(),
                        },
                        bounds,
                        callable_bound,
                        trait_param,
                    }
                    .into()
                }
                "generator" => {
                    let params =
                        self.req(value, fields, "params", |d, v| Some(d.param_decls(v)))?;
                    let result = self.req(value, fields, "result", Self::ty)?;
                    self.unknown(fields, &["params", "result"]);
                    Ty::generator(params, result)
                }
                "assoc" => {
                    let base = self.req(value, fields, "base", Self::ty)?;
                    let name = self.req(value, fields, "member", Self::symbol)?;
                    let args = self.req(value, fields, "arguments", |d, v| Some(d.ty_args(v)))?;
                    self.unknown(fields, &["base", "member", "arguments"]);
                    TyKind::Assoc { base, name, args }.into()
                }
                // Schema 1.0's finite selection; 1.1 spells it as the
                // `dependent_parameter` of a `param_select`.
                "dependent_index" => {
                    self.require_legacy(value, tag)?;
                    let elements = self.req(value, fields, "elements", |d, v| Some(d.types(v)))?;
                    let index = self.req(value, fields, "index", Self::param_expr)?;
                    self.unknown(fields, &["elements", "index"]);
                    let selected = self.context.select(elements, &index);
                    DependentType::resolve(self.built(value, selected)?)
                }
                "struct_type" => {
                    let name = self.req(value, fields, "name", Self::symbol)?;
                    let args = self.req(value, fields, "arguments", |d, v| Some(d.ty_args(v)))?;
                    self.unknown(fields, &["name", "arguments"]);
                    let args = self.upgraded_named_arguments(&name, args);
                    TyKind::Struct(SymbolRef::new(name), args).into()
                }
                // Either slot may be a `ct_expr(...)` while symbolic; the
                // rebuild folds a closed one back to its constant.
                "simd" => {
                    let dtype = self.req(value, fields, "dtype", Self::simd_dtype_slot)?;
                    let width = self.req(value, fields, "width", Self::simd_width_slot)?;
                    self.unknown(fields, &["dtype", "width"]);
                    mojito_types::types::simd_ty_from_slots(dtype, width)
                        .map_err(|error| self.error(value.span, error.to_string()))
                        .ok()?
                }
                "kgen_simd" => {
                    let dtype = self.req(value, fields, "dtype", Self::simd_dtype_slot)?;
                    let width = self.req(value, fields, "width", Self::simd_width_slot)?;
                    self.unknown(fields, &["dtype", "width"]);
                    mojito_types::types::simd_ty_from_slots(dtype, width)
                        .map_err(|error| self.error(value.span, error.to_string()))
                        .ok()
                        .and_then(|vector| mojito_types::types::simd_storage(&vector))?
                }
                "kgen_address_simd" => {
                    let width = self.req(value, fields, "width", Self::simd_width_slot)?;
                    self.unknown(fields, &["width"]);
                    TyKind::KgenAddressSimd { width }.into()
                }
                // Before 1.234 a pointer spelled its `origin` and `mut`
                // arguments as one `pointer_*` provenance record.
                "pointer" if self.minor < 234 => {
                    let element = self.req(value, fields, "element", Self::ty)?;
                    let (origin, mutability) =
                        self.req(value, fields, "origin", Self::pointer_origin)?;
                    let address_space = self.address_space_slot(fields)?;
                    self.unknown(fields, &["element", "origin", "address_space"]);
                    Ty::pointer(element, origin, &mutability, address_space)
                }
                "pointer" => {
                    let element = self.req(value, fields, "element", Self::ty)?;
                    let origin = self.req(value, fields, "origin", Self::origin)?;
                    let mutability = self.req(value, fields, "mutability", Self::mutability)?;
                    let address_space = self.address_space_slot(fields)?;
                    self.unknown(
                        fields,
                        &["element", "origin", "mutability", "address_space"],
                    );
                    if !origin.holdable_by_pointer(&mutability) {
                        self.error(
                            value.span,
                            format!("no `Pointer` holds origin `{origin}` at {mutability:?}"),
                        );
                        return None;
                    }
                    Ty::pointer(element, origin, &mutability, address_space)
                }
                "kgen_pointer" => {
                    let element = self.req(value, fields, "element", Self::ty)?;
                    let address_space = self.address_space_slot(fields)?;
                    self.unknown(fields, &["element", "address_space"]);
                    Ty::kgen_pointer(element, address_space)
                }
                // Before 1.222 a `!lit.ref` named its referent `element` and
                // spelled its origin and mutability as one pointer provenance.
                "lit_ref" if self.field(fields, "element").is_ok() => {
                    let element = self.req(value, fields, "element", Self::ty)?;
                    let (origin, mutability) =
                        self.req(value, fields, "origin", Self::pointer_origin)?;
                    let address_space = self.address_space_slot(fields)?;
                    self.unknown(fields, &["element", "origin", "address_space"]);
                    Ty::lit_ref(RefTy {
                        referent: element,
                        origin,
                        mutability,
                        address_space,
                    })
                }
                "lit_ref" => {
                    let referent = self.req(value, fields, "referent", Self::ty)?;
                    let origin = self.req(value, fields, "origin", Self::origin)?;
                    let mutability = self.req(value, fields, "mutability", Self::mutability)?;
                    let address_space = self.address_space_slot(fields)?;
                    self.unknown(
                        fields,
                        &["referent", "origin", "mutability", "address_space"],
                    );
                    Ty::lit_ref(RefTy {
                        referent,
                        origin,
                        mutability,
                        address_space,
                    })
                }
                "lit_ref_pack" => {
                    let elements =
                        self.req(value, fields, "elements", |reader, v| Some(reader.types(v)))?;
                    let (origin, mutability) = if self.field(fields, "mutability").is_ok() {
                        let origin = self.req(value, fields, "origin", Self::origin)?;
                        let mutability = self.req(value, fields, "mutability", Self::mutability)?;
                        (origin, mutability)
                    } else {
                        self.req(value, fields, "origin", Self::pointer_origin)?
                    };
                    self.unknown(fields, &["elements", "origin", "mutability"]);
                    TyKind::LitRefPack {
                        elements,
                        origin,
                        mutability,
                    }
                    .into()
                }
                "pop_array" => {
                    let size = self.req(value, fields, "size", Self::array_size_slot)?;
                    let element = self.req(value, fields, "element", Self::ty)?;
                    self.unknown(fields, &["size", "element"]);
                    TyKind::PopArray { size, element }.into()
                }
                "lit_origin" => {
                    let mutability =
                        self.req(value, fields, "mutable", Self::lit_origin_mut_slot)?;
                    self.unknown(fields, &["mutable"]);
                    TyKind::LitOrigin(mutability).into()
                }
                "ref" => TyKind::Ref(self.ref_ty(value)?).into(),
                other => {
                    self.error(value.span, format!("unknown type `{other}`"));
                    return None;
                }
            }),
            _ => {
                self.error(value.span, "expected type");
                None
            }
        }
    }

    /// The type a scalar kind's bare atom spells. A register row older than
    /// MIR 1.172 may spell a literal register's type bare (1.174 for a
    /// string literal); the `const` defining the register gives it its value
    /// once the body is read.
    fn scalar_atom(&mut self, scalar: ScalarKind, value: &Value) -> Option<Ty> {
        if let Some(ty) = scalar.ty() {
            return Some(ty);
        }
        if self.bare_literal_rows {
            return Some(match scalar {
                ScalarKind::FloatLiteral => {
                    Ty::float_literal_of(&mojito_common::literal::FloatLiteral::from_int(&0.into()))
                }
                ScalarKind::StringLiteral => Ty::string_literal_of(""),
                _ => Ty::int_literal_of(&0.into()),
            });
        }
        let (carries, since) = match scalar {
            ScalarKind::StringLiteral => ("text", "1.174"),
            _ => ("value", "1.172"),
        };
        self.error(
            value.span,
            format!(
                "a literal type `{}` carries its {carries} since MIR {since}",
                scalar.name()
            ),
        );
        None
    }

    pub(super) fn callable_ty(
        &mut self,
        value: &Value,
        fields: &[Field],
        generic: bool,
    ) -> Option<Ty> {
        let environment = self.req(value, fields, "environment", Self::environment)?;
        let decls = self.req(value, fields, "param_decls", |d, v| Some(d.param_decls(v)))?;
        let params = self.req(value, fields, "params", |d, v| Some(d.types(v)))?;
        let names = self.req(value, fields, "names", |d, v| Some(d.strings(v)))?;
        let ret = self.req(value, fields, "return_type", Self::ty)?;
        let required = self.req(value, fields, "required", |d, v| Some(d.bools(v)))?;
        let variadic = self.req(value, fields, "variadic", |d, v| Some(d.option_ty(Some(v))))?;
        let kw_variadic = self.req(value, fields, "kw_variadic", |d, v| {
            Some(d.option_ty(Some(v)))
        })?;
        let positional_only = self.req(value, fields, "positional_only", |d, v| {
            Some(d.option_uint(v))
        })?;
        let keyword_only =
            self.req(value, fields, "keyword_only", |d, v| Some(d.option_uint(v)))?;
        let raises = self.req(value, fields, "raises", Self::boolean)?;
        let error = self.req(value, fields, "error_type", |d, v| {
            Some(d.option_ty(Some(v)))
        })?;
        let conventions = self.req(value, fields, "conventions", |d, v| Some(d.conventions(v)))?;
        let ref_params = self.req(value, fields, "ref_params", |d, v| Some(d.ref_sigs(v)))?;
        let ref_return = {
            let field = self.required(value, fields, "ref_return")?;
            self.option_value(Some(field))
                .and_then(|v| self.ref_sig(v))
                .map(Box::new)
        };
        let transfers = self.req(value, fields, "transfers", |d, v| Some(d.transfer_set(v)))?;
        self.unknown(
            fields,
            &[
                "environment",
                "param_decls",
                "params",
                "names",
                "return_type",
                "required",
                "variadic",
                "kw_variadic",
                "positional_only",
                "keyword_only",
                "raises",
                "error_type",
                "conventions",
                "ref_params",
                "ref_return",
                "transfers",
            ],
        );
        if generic {
            return Some(
                TyKind::GenericFunc(Box::new(GenericFuncTy {
                    decls,
                    func: FuncTy {
                        environment,
                        params,
                        names,
                        ret,
                        required,
                        variadic,
                        variadic_convention: None,
                        kw_variadic,
                        positional_only,
                        keyword_only,
                        raises,
                        error,
                        conventions,
                        ref_params,
                        ref_return,
                        transfers,
                        defaults: None,
                    },
                }))
                .into(),
            );
        }
        if !decls.is_empty() {
            self.error(value.span, "`func` types take no param_decls");
            return None;
        }
        Some(
            TyKind::Func(Box::new(FuncTy {
                environment,
                params,
                names,
                ret,
                required,
                variadic,
                variadic_convention: None,
                kw_variadic,
                positional_only,
                keyword_only,
                raises,
                error,
                conventions,
                ref_params,
                ref_return,
                transfers,
                defaults: None,
            }))
            .into(),
        )
    }

    pub(super) fn transfer_set(&mut self, value: &Value) -> TransferSet {
        TransferSet(
            self.list(value)
                .map_or_default(|values| values.iter().filter_map(|v| self.transfer(v)).collect()),
        )
    }

    pub(super) fn transfer(&mut self, value: &Value) -> Option<TransferEffect> {
        let fields = self.record(value, "transfer").ok()?;
        let dest = self.req(value, fields, "dest", Self::sig_origin)?;
        let src = self.req(value, fields, "src", Self::sig_origin)?;
        let src_is_place = self.req(value, fields, "src_is_place", Self::boolean)?;
        let mutable = self.req(value, fields, "mutable", Self::boolean)?;
        self.unknown(fields, &["dest", "src", "src_is_place", "mutable"]);
        Some(TransferEffect {
            dest,
            src,
            src_is_place,
            mutable,
        })
    }

    pub(super) fn ty_args(&mut self, value: &Value) -> Vec<TyArg> {
        self.list(value)
            .map_or_default(|values| values.iter().filter_map(|v| self.ty_arg(v)).collect())
    }

    pub(super) fn ty_arg(&mut self, value: &Value) -> Option<TyArg> {
        let (tag, inner) = self.positional_value(value)?;
        match tag {
            "type_arg" => self.ty(inner).map(TyArg::Ty),
            "value_arg" => self.value_argument(inner),
            "origin_arg" => self.origin(inner).map(TyArg::origin),
            // Schema 1.258: an `OriginSet` parameter's argument.
            "origin_set_arg" => self.origin(inner).map(TyArg::origin_set),
            other => {
                self.error(value.span, format!("unknown type argument `{other}`"));
                None
            }
        }
    }

    /// A value argument: a residual written as its expression (`ct_expr`,
    /// or schema 1.0's typed `ct_param`), and any other value as its
    /// constant. A tuple is a list of its elements' arguments, so an
    /// artifact older than schema 1.245, which wrote an open list of types
    /// as a tuple, reads as the tabulation, and one older than 1.246, which
    /// wrote a list holding a residual as a tuple, as the list's node. One
    /// older than 1.247, which wrote a binder no argument decides as
    /// `ct_deferred`, reads as that binder's declaration reference.
    fn value_argument(&mut self, value: &Value) -> Option<TyArg> {
        let ValueKind::Positional(tag, inner) = &value.kind else {
            return self.ct_value(value).map(TyArg::value);
        };
        match tag.as_str() {
            "ct_expr" => self.param_expr(inner).map(TyArg::expr),
            "ct_param" => {
                self.require_legacy(value, tag)?;
                let name = self.symbol(inner)?;
                self.legacy_reference(value, &name)
                    .map(|binder| match binder {
                        LegacyBinder::Typed(reference) => TyArg::expr(reference),
                        LegacyBinder::Undeclared => {
                            TyArg::expr(undecided_reference(&ParamRef::unbound(&name)))
                        }
                    })
            }
            "ct_deferred" => self
                .deferred_slot(inner)
                .map(|binder| TyArg::expr(undecided_reference(&binder))),
            "ct_tuple" => {
                let elements = self.list(inner).map_or_default(|values| {
                    values
                        .iter()
                        .filter_map(|element| self.value_argument(element))
                        .collect::<Vec<_>>()
                });
                TyArg::value_list(elements).or_else(|| {
                    self.error(value.span, "a value list holds an unlisted element");
                    None
                })
            }
            _ => self.ct_value(value).map(TyArg::value),
        }
    }

    /// A parameter list. A `where` operand or a callable default older than
    /// schema 1.4 names its binder by spelling, which is the binder of that
    /// spelling in this list.
    pub(super) fn param_decls(&mut self, value: &Value) -> Vec<ParamDecl> {
        let mut decls: Vec<ParamDecl> = self
            .list(value)
            .map_or_default(|values| values.iter().flat_map(|v| self.param_decl(v)).collect());
        self.order_upgraded(&mut decls);
        decls
            .iter()
            .map(|decl| decl.bind_references(&[&decls]))
            .collect()
    }

    /// A parameter declaration: an older artifact's one pack binder reads
    /// as its two ([`Self::split_legacy_pack`]).
    pub(super) fn param_decl(&mut self, value: &Value) -> Vec<ParamDecl> {
        self.param_binder(value).unwrap_or_default()
    }

    fn param_binder(&mut self, value: &Value) -> Option<Vec<ParamDecl>> {
        let (tag, fields) = self.any_record(value)?;
        match tag {
            "type_param" => {
                let name = self.req(value, fields, "name", Self::symbol)?;
                let bounds = self.req(value, fields, "bounds", |d, v| Some(d.strings(v)))?;
                // Schema 1.78; an older record has no trait-parameter bound.
                let trait_param = self
                    .field(fields, "trait_param")
                    .ok()
                    .and_then(|v| self.option_value(Some(v)))
                    .and_then(|v| self.binder_ref(v));
                let callable_bound = self.req(value, fields, "callable_bound", |d, v| {
                    Some(d.option_ty(Some(v)))
                })?;
                let default =
                    self.req(value, fields, "default", |d, v| Some(d.option_ty(Some(v))))?;
                let infer_only = self.req(value, fields, "infer_only", Self::boolean)?;
                let keyword_only = self.keyword_only(fields)?;
                let variadic = self.req(value, fields, "variadic", Self::boolean)?;
                let constraints =
                    self.req(value, fields, "constraints", |d, v| Some(d.constraints(v)))?;
                self.unknown(
                    fields,
                    &[
                        "owner",
                        "slot",
                        "name",
                        "bounds",
                        "trait_param",
                        "callable_bound",
                        "default",
                        "infer_only",
                        "keyword_only",
                        "variadic",
                        "constraints",
                    ],
                );
                let decl = ParamDecl::Type {
                    id: self.binder_id(value, fields, &name)?,
                    name,
                    bounds,
                    trait_param,
                    callable_bound,
                    default,
                    infer_only,
                    keyword_only,
                    variadic,
                    constraints,
                };
                if self.is_legacy_pack(tag, variadic) {
                    return Some(self.split_legacy_pack(value, decl));
                }
                Some(vec![self.declared(decl)])
            }
            "value_param" => {
                let name = self.req(value, fields, "name", Self::symbol)?;
                let ty = self.req(value, fields, "type", Self::ty)?;
                let default = {
                    let field = self.required(value, fields, "default")?;
                    self.option_value(Some(field))
                        .and_then(|v| self.param_expr(v))
                };
                let callable_default = {
                    let field = self.required(value, fields, "callable_default")?;
                    self.option_value(Some(field))
                        .and_then(|v| self.callable_default(v))
                };
                let infer_only = self.req(value, fields, "infer_only", Self::boolean)?;
                let keyword_only = self.keyword_only(fields)?;
                let variadic = self.req(value, fields, "variadic", Self::boolean)?;
                let constraints =
                    self.req(value, fields, "constraints", |d, v| Some(d.constraints(v)))?;
                self.unknown(
                    fields,
                    &[
                        "owner",
                        "slot",
                        "name",
                        "type",
                        "default",
                        "callable_default",
                        "infer_only",
                        "keyword_only",
                        "variadic",
                        "constraints",
                    ],
                );
                let decl = ParamDecl::Value {
                    id: self.binder_id(value, fields, &name)?,
                    name,
                    ty,
                    default,
                    callable_default,
                    infer_only,
                    keyword_only,
                    variadic,
                    constraints,
                };
                if self.is_legacy_pack(tag, variadic) {
                    return Some(self.split_legacy_pack(value, decl));
                }
                Some(vec![self.declared(decl)])
            }
            // Schema 1.186: an origin binder, declared in place.
            "origin_binder" => {
                let name = self.req(value, fields, "name", Self::symbol)?;
                let origin = self.req(value, fields, "origin", Self::uint32)?;
                let mutability = self.req(value, fields, "mutability", Self::origin_mutability)?;
                let infer_only = self.req(value, fields, "infer_only", Self::boolean)?;
                let keyword_only = self.keyword_only(fields)?;
                let lit = match self.field(fields, "lit") {
                    Ok(lit) => self.boolean(lit)?,
                    Err(()) => false,
                };
                // Schema 1.239: the raw binder its `_mlir_origin=` names.
                let mlir_origin = match self.field(fields, "mlir_origin") {
                    Ok(raw) => Some(OriginParamId(self.uint32(raw)?)),
                    Err(()) => None,
                };
                self.unknown(
                    fields,
                    &[
                        "owner",
                        "slot",
                        "name",
                        "origin",
                        "mutability",
                        "infer_only",
                        "keyword_only",
                        "lit",
                        "mlir_origin",
                    ],
                );
                let id = self.binder_id(value, fields, &name)?;
                Some(vec![self.declared(ParamDecl::Origin {
                    id,
                    name,
                    origin: OriginParamId(origin),
                    mutability,
                    infer_only,
                    keyword_only,
                    lit,
                    mlir_origin,
                })])
            }
            other => {
                self.error(
                    value.span,
                    format!("unknown parameter declaration `{other}`"),
                );
                None
            }
        }
    }

    /// A binder record's optional `keyword_only` (schema 1.260), `false`
    /// when absent.
    fn keyword_only(&mut self, fields: &[Field]) -> Option<bool> {
        match self.field(fields, "keyword_only") {
            Ok(keyword_only) => self.boolean(keyword_only),
            Err(()) => Some(false),
        }
    }

    fn origin_mutability(&mut self, value: &Value) -> Option<OriginMutability> {
        match &value.kind {
            ValueKind::Atom(tag) if tag == "origin_set" => Some(OriginMutability::Set),
            ValueKind::Positional(tag, inner) if tag == "mut_fixed" => {
                self.boolean(inner).map(OriginMutability::Fixed)
            }
            ValueKind::Positional(tag, inner) if tag == "mut_binder" => {
                self.binder_ref(inner).map(OriginMutability::Binder)
            }
            _ => {
                self.error(value.span, "expected an origin mutability");
                None
            }
        }
    }

    /// Record a decoded binder's meta for the legacy pack queries that name
    /// it ([`Self::pack_query_operand`]).
    pub(super) fn declared(&mut self, decl: ParamDecl) -> ParamDecl {
        self.binder_metas
            .insert(decl.id().clone(), decl.binder_meta());
        decl
    }

    pub(super) fn constraints(&mut self, value: &Value) -> Vec<GenericConstraint> {
        self.list(value)
            .map_or_default(|values| values.iter().filter_map(|v| self.constraint(v)).collect())
    }

    pub(super) fn constraint(&mut self, value: &Value) -> Option<GenericConstraint> {
        match &value.kind {
            ValueKind::Positional(tag, inner) => match tag.as_str() {
                "not" => Some(GenericConstraint::Not(Box::new(self.constraint(inner)?))),
                "constraint_bool" => self.boolean(inner).map(GenericConstraint::Bool),
                other => {
                    self.error(value.span, format!("unknown constraint `{other}`"));
                    None
                }
            },
            ValueKind::Record(tag, fields) => match tag.as_str() {
                "with_message" => {
                    let condition =
                        Box::new(self.req(value, fields, "condition", Self::constraint)?);
                    let message = self.req(value, fields, "message", Self::string)?;
                    self.unknown(fields, &["condition", "message"]);
                    Some(GenericConstraint::WithMessage(condition, message))
                }
                // Schema 1.270 spells a pack's test as `conforms` over an
                // `operand_values` list; an older `conforms_pack` reads as
                // that list's test.
                "conforms" | "conforms_pack" => {
                    let pack = tag == "conforms_pack";
                    if pack && self.minor >= 270 {
                        self.error(
                            value.span,
                            "`conforms_pack` is `conforms` over an `operand_values` list",
                        );
                    }
                    let operand = self.pack_operand(value, fields)?;
                    let trait_name = self.req(value, fields, "trait", Self::symbol)?;
                    self.unknown(fields, &["operand", "param", "trait"]);
                    let operand = if pack {
                        ConstraintOperand::Values(Box::new(operand))
                    } else {
                        operand
                    };
                    Some(GenericConstraint::conforms(operand, &trait_name))
                }
                "pack_predicate" => {
                    let operand = self.pack_operand(value, fields)?;
                    let predicate = self.req(value, fields, "predicate", Self::pack_predicate)?;
                    let all = self.req(value, fields, "all", Self::boolean)?;
                    self.unknown(fields, &["operand", "param", "predicate", "all"]);
                    Some(GenericConstraint::PackPredicate {
                        operand,
                        predicate,
                        all,
                    })
                }
                "pack_contains" => {
                    let operand = self.pack_operand(value, fields)?;
                    let element = self.req(value, fields, "element", Self::constraint_operand)?;
                    self.unknown(fields, &["operand", "param", "element"]);
                    Some(GenericConstraint::PackContains { operand, element })
                }
                "trivial" => {
                    let kind = self.req(value, fields, "lifecycle", Self::lifecycle)?;
                    let operand = self.req(value, fields, "operand", Self::constraint_operand)?;
                    self.unknown(fields, &["lifecycle", "operand"]);
                    Some(GenericConstraint::Trivial(kind, operand))
                }
                "eq" | "ne" | "lt" | "le" | "gt" | "ge" => {
                    let left = self.req(value, fields, "left", Self::constraint_operand)?;
                    let right = self.req(value, fields, "right", Self::constraint_operand)?;
                    self.unknown(fields, &["left", "right"]);
                    Some(match tag.as_str() {
                        "eq" => GenericConstraint::Eq(left, right),
                        "ne" => GenericConstraint::Ne(left, right),
                        "lt" => GenericConstraint::Lt(left, right),
                        "le" => GenericConstraint::Le(left, right),
                        "gt" => GenericConstraint::Gt(left, right),
                        _ => GenericConstraint::Ge(left, right),
                    })
                }
                "and" | "or" => {
                    let left = Box::new(self.req(value, fields, "left", Self::constraint)?);
                    let right = Box::new(self.req(value, fields, "right", Self::constraint)?);
                    self.unknown(fields, &["left", "right"]);
                    Some(if tag == "and" {
                        GenericConstraint::And(left, right)
                    } else {
                        GenericConstraint::Or(left, right)
                    })
                }
                other => {
                    self.error(value.span, format!("unknown constraint `{other}`"));
                    None
                }
            },
            _ => {
                self.error(value.span, "expected constraint");
                None
            }
        }
    }

    /// The operand a conformance test or a pack query asks of. Schema 1.102
    /// (a conformance test) and 1.111 (a pack query) record it; an older
    /// artifact records the binder it asks of.
    fn pack_operand(&mut self, value: &Value, fields: &[Field]) -> Option<ConstraintOperand> {
        match self.field(fields, "operand") {
            Ok(found) => self.constraint_operand(found),
            Err(()) => self
                .req(value, fields, "param", Self::constraint_binder)
                .map(ConstraintOperand::Param),
        }
    }

    /// An `operand_value` operand: a closed value or placeholder, or the
    /// residual an older artifact spelled `ct_expr(...)` there, which is
    /// the `Expr` operand the writer now spells `operand_expr`.
    fn value_operand(&mut self, value: &Value) -> Option<ConstraintOperand> {
        match &value.kind {
            ValueKind::Positional(tag, inner) if tag == "ct_expr" => {
                self.param_expr(inner).map(|expr| match expr.as_constant() {
                    Some(constant) => ConstraintOperand::Value(constant.clone()),
                    None => ConstraintOperand::Expr(expr),
                })
            }
            _ => self.ct_value(value).map(ConstraintOperand::Value),
        }
    }

    /// The binder a `where` operand or a callable default names: a `binder`
    /// record, or the bare spelling of an artifact older than schema 1.4.
    fn constraint_binder(&mut self, value: &Value) -> Option<ParamRef> {
        if matches!(&value.kind, ValueKind::Record(tag, _) if tag == "binder") {
            return self.binder_ref(value);
        }
        self.symbol(value).map(|name| ParamRef::unbound(&name))
    }

    pub(super) fn constraint_operand(&mut self, value: &Value) -> Option<ConstraintOperand> {
        let (tag, inner) = self.positional_value(value)?;
        match tag {
            "operand_param" => self.constraint_binder(inner).map(ConstraintOperand::Param),
            "operand_value" => self.value_operand(inner),
            "operand_type" => self.ty(inner).map(ConstraintOperand::Type),
            // Schema 1.111 records the list a length measures; an older
            // artifact records the pack binder.
            "operand_pack_length" if matches!(inner.kind, ValueKind::Positional(..)) => self
                .constraint_operand(inner)
                .map(|list| ConstraintOperand::PackLength(Box::new(list))),
            "operand_pack_length" => self.constraint_binder(inner).map(|pack| {
                ConstraintOperand::PackLength(Box::new(ConstraintOperand::Param(pack)))
            }),
            "operand_values" if self.minor >= 270 => self
                .constraint_operand(inner)
                .map(|list| ConstraintOperand::Values(Box::new(list))),
            "operand_expr" => self.param_expr(inner).map(ConstraintOperand::Expr),
            other => {
                self.error(value.span, format!("unknown constraint operand `{other}`"));
                None
            }
        }
    }

    pub(super) fn pack_predicate(&mut self, value: &Value) -> Option<PackPredicateRef> {
        let (tag, inner) = self.positional_value(value)?;
        match tag {
            "predicate_trivial" => self.lifecycle(inner).map(PackPredicateRef::Trivial),
            "predicate_alias" => self.symbol(inner).map(PackPredicateRef::Alias),
            other => {
                self.error(value.span, format!("unknown pack predicate `{other}`"));
                None
            }
        }
    }

    pub(super) fn lifecycle(&mut self, value: &Value) -> Option<TrivialLifecycle> {
        match self.atom(value)? {
            "movable" => Some(TrivialLifecycle::Movable),
            "copyable" => Some(TrivialLifecycle::Copyable),
            "deinitable" => Some(TrivialLifecycle::Deinitable),
            other => {
                self.error(value.span, format!("unknown lifecycle `{other}`"));
                None
            }
        }
    }

    pub(super) fn callable_default(&mut self, value: &Value) -> Option<CallableDefault> {
        match &value.kind {
            ValueKind::Positional(tag, inner) => match tag.as_str() {
                "default_symbol" => self
                    .symbol(inner)
                    .map(|symbol| CallableDefault::Symbol(FuncSymbolRef::bare(symbol))),
                "default_parameter" => self
                    .constraint_binder(inner)
                    .map(CallableDefault::Parameter),
                other => {
                    self.error(value.span, format!("unknown callable default `{other}`"));
                    None
                }
            },
            ValueKind::Record(tag, fields) if tag == "default_symbol" => {
                let function = self.req(value, fields, "function", Self::symbol);
                let arguments = self.req(value, fields, "arguments", |d, v| Some(d.ty_args(v)));
                self.unknown(fields, &["function", "arguments"]);
                Some(CallableDefault::Symbol(FuncSymbolRef {
                    symbol: SymbolRef::new(function?),
                    arguments: arguments?,
                }))
            }
            ValueKind::Record(tag, fields) if tag == "default_if" => {
                let condition = self.req(value, fields, "condition", Self::param_expr)?;
                let then_value =
                    Box::new(self.req(value, fields, "then_value", Self::callable_default)?);
                let else_value =
                    Box::new(self.req(value, fields, "else_value", Self::callable_default)?);
                self.unknown(fields, &["condition", "then_value", "else_value"]);
                Some(CallableDefault::If {
                    condition,
                    then_value,
                    else_value,
                })
            }
            _ => {
                self.error(value.span, "expected callable default");
                None
            }
        }
    }

    /// A parameter expression. Every form re-enters the canonicalizing
    /// constructors, so a parsed expression is canonical whatever order the
    /// text spelled it in; an operator re-enters through `rebuild`, which
    /// keeps an opaque atom over constants (`4 // 2` in an instance's type)
    /// unfolded, as replacement left it. Schema 1.0's name-only tree is accepted in a 1.0
    /// artifact and translated through the artifact's declared binders.
    /// A vector's lane dtype slot: a dtype name, or `ct_expr(...)` while it
    /// is a parameter expression.
    pub(super) fn simd_dtype_slot(
        &mut self,
        value: &Value,
    ) -> Option<mojito_types::types::SimdDtype> {
        match &value.kind {
            ValueKind::Positional(tag, inner) if tag == "ct_expr" => self
                .param_expr(inner)
                .map(mojito_types::types::SimdDtype::Expr),
            _ => self.dtype(value).map(mojito_types::types::SimdDtype::Known),
        }
    }

    /// A vector's width slot: a lane count, or `ct_expr(...)` of the
    /// `SIMDLength` it holds while symbolic.
    /// A `!pop.array` size: a count, or a template's `ct_expr(...)`.
    pub(super) fn array_size_slot(
        &mut self,
        value: &Value,
    ) -> Option<mojito_types::types::ArraySize> {
        use mojito_types::types::ArraySize;
        match &value.kind {
            ValueKind::Positional(tag, inner) if tag == "ct_expr" => {
                let size = self.param_expr(inner)?;
                match ArraySize::of(size) {
                    Ok(size) => Some(size),
                    Err(error) => {
                        self.error(value.span, format!("array size: {error}"));
                        None
                    }
                }
            }
            _ => self.uint64(value).map(ArraySize::Known),
        }
    }

    /// A pointer type's, a `ref`'s, or a `ref_sig`'s optional
    /// `address_space` (schemas 1.216 and 1.217): a known space's number or
    /// a template's `ct_expr(...)`, generic when absent.
    pub(super) fn address_space_slot(
        &mut self,
        fields: &[Field],
    ) -> Option<mojito_types::types::AddressSpaceSlot> {
        use mojito_types::types::AddressSpaceSlot;
        let Ok(value) = self.field(fields, "address_space") else {
            return Some(AddressSpaceSlot::GENERIC);
        };
        match &value.kind {
            ValueKind::Positional(tag, inner) if tag == "ct_expr" => {
                let space = self.param_expr(inner)?;
                AddressSpaceSlot::of(space)
                    .map_err(|error| self.error(value.span, format!("address space: {error}")))
                    .ok()
            }
            _ => self
                .uint64(value)
                .and_then(|space| u32::try_from(space).ok())
                .map(AddressSpaceSlot::Known),
        }
    }

    pub(super) fn lit_origin_mut_slot(
        &mut self,
        value: &Value,
    ) -> Option<mojito_types::types::LitOriginMut> {
        use mojito_types::types::LitOriginMut;
        match &value.kind {
            ValueKind::Positional(tag, inner) if tag == "ct_expr" => {
                let mutability = self.param_expr(inner)?;
                LitOriginMut::of(mutability)
                    .map_err(|error| self.error(value.span, format!("origin mutability: {error}")))
                    .ok()
            }
            _ => self.boolean(value).map(LitOriginMut::Known),
        }
    }

    pub(super) fn simd_width_slot(
        &mut self,
        value: &Value,
    ) -> Option<mojito_types::types::SimdWidth> {
        use mojito_types::types::{SimdWidth, is_simd_length};
        let ValueKind::Positional(tag, inner) = &value.kind else {
            return self.int64(value).map(SimdWidth::Known);
        };
        if tag != "ct_expr" {
            return self.int64(value).map(SimdWidth::Known);
        }
        let length = self.param_expr(inner)?;
        // Schema 1.125 and older held the lane count, an `Int`: the
        // `SIMDLength` the slot holds is upstream's `__init__(Int)` of it.
        let length = if self.minor <= 125 && !length.meta().as_value().is_some_and(is_simd_length) {
            legacy_lane_count_length(&self.context, &length)
        } else {
            Ok(length)
        };
        match length.and_then(|length| SimdWidth::of_length(&self.context, length)) {
            Ok(width) => Some(width),
            Err(error) => {
                self.error(value.span, format!("SIMD width: {error}"));
                None
            }
        }
    }

    /// An index attribute: its position, or a template's `ct_expr`.
    pub(super) fn index_attr(&mut self, value: &Value) -> Option<mojito_types::types::IndexAttr> {
        match &value.kind {
            ValueKind::Positional(tag, inner) if tag == "ct_expr" => self
                .param_expr(inner)
                .map(mojito_types::types::IndexAttr::Expr),
            _ => self.uint(value).map(mojito_types::types::IndexAttr::Known),
        }
    }

    /// A lane gather's mask: a known index list, or a template's
    /// `pop.simd.shuffle` op's `lane_attribute`.
    pub(super) fn lane_mask(&mut self, value: &Value) -> Option<mojito_types::types::LaneMask> {
        use mojito_types::types::LaneMask;
        match &value.kind {
            ValueKind::Record(tag, fields) => match tag.as_str() {
                "lane_attribute" => self
                    .req(value, fields, "value", Self::param_expr)
                    .map(LaneMask::Attribute),
                other => {
                    self.error(value.span, format!("unknown lane mask `{other}`"));
                    None
                }
            },
            _ => self
                .list(value)
                .ok()?
                .iter()
                .map(|lane| self.uint(lane))
                .collect::<Option<Vec<_>>>()
                .map(LaneMask::Known),
        }
    }

    /// A list of parameter expressions.
    pub(super) fn param_exprs(&mut self, value: &Value) -> Option<Vec<ParamExpr>> {
        self.list(value)
            .ok()?
            .iter()
            .map(|element| self.param_expr(element))
            .collect()
    }

    pub(super) fn param_expr(&mut self, value: &Value) -> Option<ParamExpr> {
        match &value.kind {
            ValueKind::Positional(tag, inner) => match tag.as_str() {
                "param_constant" => {
                    let constant = self.ct_value(inner)?;
                    let built = self.context.constant(constant);
                    self.built(value, built)
                }
                "param_type_shape" => self.ty(inner).map(|ty| self.context.type_shape(ty)),
                "ct_value" => {
                    self.require_legacy(value, tag)?;
                    let constant = self.ct_value(inner)?;
                    let built = self.context.constant(constant);
                    self.built(value, built)
                }
                "ct_param" => {
                    self.require_legacy(value, tag)?;
                    let name = self.symbol(inner)?;
                    match self.legacy_reference(value, &name)? {
                        LegacyBinder::Typed(reference) => Some(reference),
                        LegacyBinder::Undeclared => {
                            self.error(
                                value.span,
                                format!("compile-time parameter `{name}` has no declaration"),
                            );
                            None
                        }
                    }
                }
                "ct_neg" => {
                    self.require_legacy(value, tag)?;
                    let operand = self.param_expr(inner)?;
                    let built = self.context.neg(&operand);
                    self.built(value, built)
                }
                other => {
                    self.error(
                        value.span,
                        format!("unknown compile-time expression `{other}`"),
                    );
                    None
                }
            },
            ValueKind::Record(tag, fields) => match tag.as_str() {
                "param_type_shape" => {
                    let shape = self.req(value, fields, "shape", Self::ty)?;
                    let meta = self.req(value, fields, "type", Self::meta_ty)?;
                    self.unknown(fields, &["shape", "type"]);
                    Some(self.context.type_shape_as(shape, &meta))
                }
                "param_constant" => {
                    let constant = self.req(value, fields, "value", Self::ct_value)?;
                    let meta = self.req(value, fields, "type", Self::meta_ty)?;
                    self.unknown(fields, &["value", "type"]);
                    let built = self.context.constant_typed(constant, meta);
                    self.built(value, built)
                }
                "param_decl_ref" => {
                    let owner = self.req(value, fields, "owner", Self::string)?;
                    let slot = self.req(value, fields, "slot", Self::uint)?;
                    let name = self.req(value, fields, "name", Self::symbol)?;
                    let meta = self.req(value, fields, "type", Self::meta_ty)?;
                    self.unknown(fields, &["owner", "slot", "name", "type"]);
                    let id = self.upgraded_id(&owner, slot);
                    Some(self.context.decl_ref(id, &name, meta))
                }
                "param_origin" => self.param_origin(value, fields),
                "param_index_ref" => {
                    let depth = self.req(value, fields, "depth", Self::uint32)?;
                    let index = self.req(value, fields, "index", Self::uint32)?;
                    let meta = self.req(value, fields, "type", Self::meta_ty)?;
                    self.unknown(fields, &["depth", "index", "type"]);
                    Some(self.context.index_ref(depth, index, meta))
                }
                "param_expr" => {
                    let op_value = self.required(value, fields, "op")?;
                    let op_name = self.atom(op_value)?.to_string();
                    let Some(op) = ParamOp::from_name(&op_name) else {
                        self.error(
                            op_value.span,
                            format!("unknown parameter operator `{op_name}`"),
                        );
                        return None;
                    };
                    let meta = self.req(value, fields, "type", Self::meta_ty)?;
                    let operands = self.req(value, fields, "operands", Self::param_exprs)?;
                    self.unknown(fields, &["op", "type", "operands"]);
                    // Below 1.169 a `cast_from_builtin` gave the `Int`, where
                    // it gives the `Int`'s `!kgen.scalar<index>` storage, so
                    // the `Int` it recorded is the one created from it.
                    let built = if self.minor <= 168
                        && op == ParamOp::CastFromBuiltin
                        && meta == MetaTy::int()
                        && let [index] = operands.as_slice()
                    {
                        self.context.int_of_index(index)
                    } else {
                        self.context.rebuild(op, &operands)
                    };
                    let built = self.built(value, built)?;
                    if *built.meta() != meta {
                        self.error(
                            value.span,
                            format!(
                                "parameter expression has type `{}`, not the recorded `{meta}`",
                                built.meta()
                            ),
                        );
                        return None;
                    }
                    Some(built)
                }
                "param_identical" => {
                    let left = self.req(value, fields, "left", Self::param_expr)?;
                    let right = self.req(value, fields, "right", Self::param_expr)?;
                    self.unknown(fields, &["left", "right"]);
                    Some(self.context.identical(&left, &right))
                }
                "param_conforms" => {
                    let subject = self.req(value, fields, "subject", Self::param_expr)?;
                    let trait_name = self.req(value, fields, "trait", Self::symbol)?;
                    self.unknown(fields, &["subject", "trait"]);
                    let built = self.context.conforms(&subject, &trait_name);
                    self.built(value, built)
                }
                "param_trivial" => {
                    let lifecycle = self.req(value, fields, "lifecycle", Self::lifecycle)?;
                    let subject = self.req(value, fields, "subject", Self::param_expr)?;
                    self.unknown(fields, &["lifecycle", "subject"]);
                    let built = self.context.trivial(lifecycle, &subject);
                    self.built(value, built)
                }
                "param_select" => {
                    let elements = self.req(value, fields, "elements", |d, v| Some(d.types(v)))?;
                    let index = self.req(value, fields, "index", Self::param_expr)?;
                    let meta = self.optional_meta(fields).ok()?.unwrap_or(MetaTy::Type);
                    self.unknown(fields, &["elements", "index", "type"]);
                    let built = self.context.select_as(elements, &index, &meta);
                    self.built(value, built)
                }
                "param_pack_query" => {
                    let pack = self.req(value, fields, "pack", Self::pack_query_operand)?;
                    let query = self.req(value, fields, "query", Self::pack_query)?;
                    self.unknown(fields, &["pack", "query"]);
                    Some(self.context.pack_query(&pack, query))
                }
                "param_list_get" => {
                    let list = self.req(value, fields, "list", Self::param_expr)?;
                    let index = self.req(value, fields, "index", Self::param_expr)?;
                    let meta = self.optional_meta(fields).ok()?;
                    self.unknown(fields, &["list", "index", "type"]);
                    let built = self.context.list_get_as(&list, &index, meta.as_ref());
                    self.built(value, built)
                }
                "param_list_tabulate" => {
                    let count = self.req(value, fields, "count", Self::param_expr)?;
                    let element = self.req(value, fields, "element", Self::param_expr)?;
                    self.unknown(fields, &["count", "element"]);
                    let built = self.context.list_tabulate(&count, &element);
                    self.built(value, built)
                }
                "param_bind_params" => {
                    let generator = self.req(value, fields, "generator", Self::param_expr)?;
                    let args_value = self.required(value, fields, "args")?;
                    let args: Vec<Option<ParamExpr>> = self
                        .list(args_value)
                        .ok()?
                        .iter()
                        .map(|arg| match self.option_value(Some(arg)) {
                            Some(arg) => self.param_expr(arg).map(Some),
                            None => Some(None),
                        })
                        .collect::<Option<_>>()?;
                    self.unknown(fields, &["generator", "args", "type"]);
                    let built = self.context.bind_params(&generator, &args);
                    self.built(value, built)
                }
                "param_struct_value" => {
                    let fields_value = self.required(value, fields, "fields")?;
                    let entries: Vec<(String, ParamExpr)> = self
                        .list(fields_value)
                        .ok()?
                        .iter()
                        .map(|entry| {
                            let entry_fields = self.record(entry, "field").ok()?;
                            let name = self.req(entry, entry_fields, "name", Self::symbol)?;
                            let field = self.req(entry, entry_fields, "value", Self::param_expr)?;
                            self.unknown(entry_fields, &["name", "value"]);
                            Some((name, field))
                        })
                        .collect::<Option<_>>()?;
                    let spelling = self.req(value, fields, "spelling", Self::param_expr)?;
                    self.unknown(fields, &["fields", "spelling", "type"]);
                    Some(self.context.struct_value(&entries, &spelling))
                }
                "param_list_concat" => {
                    let lists = self.req(value, fields, "lists", Self::param_exprs)?;
                    self.unknown(fields, &["lists"]);
                    let built = self.context.list_concat(&lists);
                    self.built(value, built)
                }
                "param_list" => {
                    let elements = self.req(value, fields, "elements", Self::param_exprs)?;
                    self.unknown(fields, &["elements"]);
                    Some(self.context.value_list(&elements))
                }
                "param_field" => {
                    let base = self.req(value, fields, "base", Self::param_expr)?;
                    let name = self.req(value, fields, "name", Self::symbol)?;
                    let meta = self.req(value, fields, "type", Self::meta_ty)?;
                    self.unknown(fields, &["base", "name", "type"]);
                    let built = self.context.field(&base, &name, meta);
                    self.built(value, built)
                }
                "param_reflect" => {
                    let subject = self.req(value, fields, "subject", Self::param_expr)?;
                    let query_value = self.required(value, fields, "query")?;
                    let spelling = self.symbol(query_value)?;
                    let Some(query) =
                        mojito_types::param_expr::ReflectQuery::from_spelling(&spelling)
                    else {
                        self.error(
                            query_value.span,
                            format!("unknown reflection query `{spelling}`"),
                        );
                        return None;
                    };
                    self.unknown(fields, &["subject", "query"]);
                    Some(self.context.reflect_query(&subject, query))
                }
                "param_type_member" => {
                    let subject = self.req(value, fields, "subject", Self::param_expr)?;
                    let name = self.req(value, fields, "name", Self::symbol)?;
                    // Schema 1.80 writes a parameterized member's bound
                    // arguments; an unparameterized read has none.
                    let args: Vec<ParamExpr> = match self.field(fields, "args") {
                        Ok(args_value) => self
                            .list(args_value)
                            .ok()?
                            .iter()
                            .map(|arg| self.param_expr(arg))
                            .collect::<Option<_>>()?,
                        Err(()) => Vec::new(),
                    };
                    let meta = self.req(value, fields, "type", Self::meta_ty)?;
                    self.unknown(fields, &["subject", "name", "args", "type"]);
                    Some(self.context.type_member(&subject, &name, &args, meta))
                }
                "param_apply" => {
                    let function = self.req(value, fields, "function", Self::string)?;
                    let meta = self.req(value, fields, "type", Self::meta_ty)?;
                    let args = self.req(value, fields, "args", Self::param_exprs)?;
                    // Schema 1.37 and earlier wrote the value a compile-time
                    // route had established for the application; the
                    // application's identity never carried it.
                    if let Ok(evaluated) = self.field(fields, "evaluated")
                        && let Some(inner) = self.option_value(Some(evaluated))
                    {
                        self.ct_value(inner)?;
                    }
                    self.unknown(fields, &["function", "type", "args", "evaluated"]);
                    let args = self.upgraded_apply_arguments(&function, args);
                    Some(self.context.apply(&function, &args, meta))
                }
                // A hole or an unsolved slot is a boundary error at MIR,
                // never a parsed form.
                "param_hole" | "param_unsolved" => {
                    self.error(
                        value.span,
                        "an unknown or unbound parameter cannot cross MIR",
                    );
                    None
                }
                legacy
                @ ("ct_add" | "ct_sub" | "ct_mul" | "ct_floor_div" | "ct_mod" | "ct_pow") => {
                    self.require_legacy(value, legacy)?;
                    let op = match legacy {
                        "ct_add" => InfixOp::Add,
                        "ct_sub" => InfixOp::Sub,
                        "ct_mul" => InfixOp::Mul,
                        "ct_floor_div" => InfixOp::FloorDiv,
                        "ct_mod" => InfixOp::Mod,
                        _ => InfixOp::Pow,
                    };
                    let left = self.req(value, fields, "left", Self::param_expr)?;
                    let right = self.req(value, fields, "right", Self::param_expr)?;
                    self.unknown(fields, &["left", "right"]);
                    let built = self.context.infix(op, &left, &right);
                    self.built(value, built)
                }
                other => {
                    self.error(
                        value.span,
                        format!("unknown compile-time expression `{other}`"),
                    );
                    None
                }
            },
            _ => {
                self.error(value.span, "expected compile-time expression");
                None
            }
        }
    }

    /// `param_origin { origin, type }`: an origin binder's bound argument,
    /// typed by the binder's `Origin` value type (schema 1.212).
    fn param_origin(&mut self, value: &Value, fields: &[Field]) -> Option<ParamExpr> {
        let origin = self.req(value, fields, "origin", Self::origin)?;
        let meta = self.req(value, fields, "type", Self::meta_ty)?;
        self.unknown(fields, &["origin", "type"]);
        let ty = meta.as_value()?.clone();
        Some(self.context.origin(origin, ty))
    }

    /// A pack query's pack operand. Before MIR 1.166 the query named its
    /// pack by a `binder` record (schema 1.6 on) or by its bare spelling
    /// (older, an unbound reference of that spelling); either reads as the
    /// reference to that binder, of the meta it was declared with, or a
    /// type pack's when the artifact declares it later.
    fn pack_query_operand(&mut self, value: &Value) -> Option<ParamExpr> {
        let binder = match &value.kind {
            ValueKind::Record(tag, _) if tag == "binder" => self.binder_ref(value)?,
            ValueKind::Atom(_) | ValueKind::String(_) if self.minor < 166 => {
                ParamRef::unbound(&self.symbol(value)?)
            }
            _ => return self.param_expr(value),
        };
        let meta = self
            .binder_metas
            .get(&binder.id)
            .cloned()
            .unwrap_or_else(MetaTy::type_list);
        Some(self.context.decl_ref(binder.id, &binder.name, meta))
    }

    fn pack_query(&mut self, value: &Value) -> Option<PackQuery> {
        match &value.kind {
            ValueKind::Atom(atom) if atom == "pack_length" => Some(PackQuery::Length),
            ValueKind::Positional(tag, inner) => match tag.as_str() {
                "pack_conforms" => self.symbol(inner).map(PackQuery::Conforms),
                "pack_contains" => self.param_expr(inner).map(PackQuery::Contains),
                "pack_index_of" => self.param_expr(inner).map(PackQuery::IndexOf),
                other => {
                    self.error(value.span, format!("unknown pack query `{other}`"));
                    None
                }
            },
            ValueKind::Record(tag, fields) if tag == "pack_predicate" => {
                let predicate = self.req(value, fields, "predicate", Self::pack_predicate)?;
                let all = self.req(value, fields, "all", Self::boolean)?;
                self.unknown(fields, &["predicate", "all"]);
                Some(PackQuery::Predicate { predicate, all })
            }
            _ => {
                self.error(value.span, "expected pack query");
                None
            }
        }
    }

    /// A record's optional `type` field: `Ok(None)` when it is absent, and
    /// an error (already reported) when it is present and does not decode.
    fn optional_meta(&mut self, fields: &[Field]) -> Result<Option<MetaTy>, ()> {
        match self.field(fields, "type") {
            Ok(found) => self.meta_ty(found).map(Some).ok_or(()),
            Err(()) => Ok(None),
        }
    }

    fn meta_ty(&mut self, value: &Value) -> Option<MetaTy> {
        match &value.kind {
            ValueKind::Atom(atom) if atom == "meta_type" => Some(MetaTy::Type),
            ValueKind::Positional(tag, inner) => match tag.as_str() {
                "meta_value" => self.ty(inner).map(MetaTy::value),
                "meta_trait" => self.ty(inner).map(MetaTy::Trait),
                "meta_tuple" => self.meta_tys(inner).map(MetaTy::Tuple),
                "meta_list" => self.meta_tys(inner).map(MetaTy::List),
                "meta_set" => self.meta_tys(inner).map(MetaTy::Set),
                "meta_param_list" => self
                    .meta_ty(inner)
                    .map(|element| MetaTy::ParamList(Box::new(element))),
                "meta_dict" => self
                    .list(inner)
                    .ok()?
                    .iter()
                    .map(|entry| {
                        let fields = self.record(entry, "meta_entry").ok()?;
                        let key = self.req(entry, fields, "key", Self::meta_ty)?;
                        let value = self.req(entry, fields, "value", Self::meta_ty)?;
                        self.unknown(fields, &["key", "value"]);
                        Some((key, value))
                    })
                    .collect::<Option<_>>()
                    .map(MetaTy::Dict),
                other => {
                    self.error(value.span, format!("unknown meta-type `{other}`"));
                    None
                }
            },
            _ => {
                self.error(value.span, "expected meta-type");
                None
            }
        }
    }

    fn meta_tys(&mut self, value: &Value) -> Option<Vec<MetaTy>> {
        self.list(value)
            .ok()?
            .iter()
            .map(|meta| self.meta_ty(meta))
            .collect()
    }

    /// Report a constructor's rejection (bad arity, operand domain, budget)
    /// at the text that spelled the expression.
    fn built(
        &mut self,
        value: &Value,
        built: Result<ParamExpr, mojito_types::param_expr::ParamError>,
    ) -> Option<ParamExpr> {
        built
            .map_err(|error| self.error(value.span, error.to_string()))
            .ok()
    }

    /// A schema 1.0 form is an error in a 1.1 artifact.
    fn require_legacy(&mut self, value: &Value, tag: &str) -> Option<()> {
        if self.legacy_binders.is_some() {
            return Some(());
        }
        self.error(
            value.span,
            format!("`{tag}` is schema 1.0 syntax; schema 1.1 spells a typed `param_*` form"),
        );
        None
    }

    /// What a 1.0 name denotes, or `None` (with a diagnostic) when the
    /// artifact declares several value parameters of that name with different
    /// types, since a 1.0 reference carries nothing that chooses between them.
    fn legacy_reference(&mut self, value: &Value, name: &str) -> Option<LegacyBinder> {
        let metas = self
            .legacy_binders
            .as_ref()
            .and_then(|binders| binders.get(name.trim_start_matches('*')))
            .cloned()
            .unwrap_or_default();
        match metas.as_slice() {
            [] => Some(LegacyBinder::Undeclared),
            [meta] => Some(LegacyBinder::Typed(self.context.decl_ref(
                ParamId::new(&format!("$mir-1.0:{name}"), 0),
                name,
                meta.clone(),
            ))),
            _ => {
                self.error(
                    value.span,
                    format!(
                        "schema 1.0 parameter `{name}` is declared with more than one type;                          re-emit the artifact as schema 1.1"
                    ),
                );
                None
            }
        }
    }

    /// Every value parameter an artifact declares, by name, decoded on a
    /// scratch decoder so the real pass reports each diagnostic once.
    pub(super) fn legacy_value_binders(artifact: &Value) -> HashMap<String, Vec<MetaTy>> {
        fn walk(value: &Value, scratch: &mut Decoder, out: &mut HashMap<String, Vec<MetaTy>>) {
            match &value.kind {
                ValueKind::Record(tag, fields) => {
                    if tag == "value_param"
                        && let (Ok(name), Ok(ty)) =
                            (scratch.field(fields, "name"), scratch.field(fields, "type"))
                        && let (Some(name), Some(ty)) = (scratch.symbol(name), scratch.ty(ty))
                        && !matches!(ty.kind(), TyKind::Func(_) | TyKind::GenericFunc(_))
                    {
                        let metas = out
                            .entry(name.trim_start_matches('*').to_string())
                            .or_default();
                        let meta = MetaTy::value(ty);
                        if !metas.contains(&meta) {
                            metas.push(meta);
                        }
                    }
                    for field in fields {
                        walk(&field.value, scratch, out);
                    }
                }
                ValueKind::List(values) => {
                    for value in values {
                        walk(value, scratch, out);
                    }
                }
                ValueKind::Positional(_, inner) => walk(inner, scratch, out),
                ValueKind::Atom(_) | ValueKind::String(_) => {}
            }
        }
        let mut out = HashMap::new();
        // The scratch decoder reads no 1.0 reference itself: a parameter's
        // declared type never names another parameter by a bare `ct_param`.
        // It reads at schema 1.0, whose packs carry their element.
        let mut scratch = Self::new(false, 0);
        walk(artifact, &mut scratch, &mut out);
        out
    }

    pub(super) fn ct_values(&mut self, value: &Value) -> Vec<CtValue> {
        self.list(value)
            .map_or_default(|values| values.iter().filter_map(|v| self.ct_value(v)).collect())
    }

    /// The binder of an older artifact's deferred slot: the `binder`
    /// record of the parameter whose slot it fills. An artifact older than
    /// schema 1.5 spells it as a bare symbol, which reads as an unbound
    /// reference of that spelling; a symbol that spelled an elaborator
    /// marker, withdrawn by schema 1.185, no longer loads.
    fn deferred_slot(&mut self, value: &Value) -> Option<ParamRef> {
        if matches!(&value.kind, ValueKind::Record(tag, _) if tag == "binder") {
            return self.binder_ref(value);
        }
        let name = self.symbol(value)?;
        if is_withdrawn_marker(&name) {
            self.error(
                value.span,
                format!("withdrawn elaborator marker `{name}` (schema 1.185)"),
            );
            return None;
        }
        Some(ParamRef::unbound(&name))
    }

    pub(super) fn ct_value(&mut self, value: &Value) -> Option<CtValue> {
        match &value.kind {
            ValueKind::Positional(tag, inner) => match tag.as_str() {
                "ct_int" => self.int64(inner).map(CtValue::Int),
                "ct_uint" => self.uint64(inner).map(CtValue::UInt),
                "ct_index" => self.int64(inner).map(CtValue::Index),
                "ct_float_bits" => self.float_bits(inner).map(CtValue::Float),
                "ct_int_literal" => self.int_literal(inner).map(CtValue::IntLiteral),
                "ct_float_literal" => self.float_literal(inner).map(CtValue::FloatLiteral),
                "ct_bool" => self.boolean(inner).map(CtValue::Bool),
                "ct_string" => self.string(inner).map(CtValue::Str),
                "ct_func_symbol" => self
                    .string(inner)
                    .map(|symbol| CtValue::FuncSymbol(FuncSymbolRef::bare(symbol))),
                "ct_tuple" => Some(CtValue::Tuple(self.ct_values(inner))),
                "ct_list" => Some(CtValue::List(self.ct_values(inner))),
                "ct_store_to_mem" => self
                    .ct_value(inner)
                    .map(|referent| CtValue::StoreToMem(Box::new(referent))),
                "ct_dtype" => self.dtype(inner).map(CtValue::Dtype),
                "ct_type" => self.ty(inner).map(CtValue::Type),
                "ct_trait" => Some(CtValue::Trait(self.strings(inner))),
                "ct_kgen_string" => self.string(inner).map(CtValue::KgenString),
                "ct_pop_int_literal" => self.int_literal(inner).map(CtValue::PopIntLiteral),
                "ct_pop_float_literal" => self.float_literal(inner).map(CtValue::PopFloatLiteral),
                "ct_mlir_attr" => self.string(inner).map(CtValue::MlirAttr),
                "ct_kgen_target" => self
                    .string(inner)
                    .as_deref()
                    .and_then(|text| text.strip_prefix("#kgen.target<")?.strip_suffix('>'))
                    .and_then(mojito_types::ct::KgenTarget::parse)
                    .map(|target| CtValue::KgenTarget(Box::new(target))),
                "ct_deferred" => {
                    self.error(
                        value.span,
                        "a binder no argument decides is its `param_decl_ref` (schema 1.247), \
                         which only a value argument holds",
                    );
                    None
                }
                "ct_marker" => {
                    self.error(
                        value.span,
                        "withdrawn compile-time value `ct_marker` (schema 1.185)",
                    );
                    None
                }
                // Schema 1.0 spelled both a parameter reference and a
                // deferred callable-value slot this way; either is a
                // reference, which only a value argument holds
                // ([`Self::value_argument`]).
                "ct_param" => {
                    self.require_legacy(value, tag)?;
                    let name = self.symbol(inner)?;
                    self.error(
                        value.span,
                        format!("parameter `{name}` is not a compile-time value"),
                    );
                    None
                }
                other => {
                    self.error(value.span, format!("unknown compile-time value `{other}`"));
                    None
                }
            },
            ValueKind::Record(tag, fields) if tag == "ct_generator" => {
                let params = self.req(value, fields, "params", |d, v| Some(d.param_decls(v)))?;
                let body = self.req(value, fields, "body", Self::param_expr)?;
                self.unknown(fields, &["params", "body"]);
                Some(CtValue::Generator(Box::new(
                    mojito_types::ct::GeneratorValue { params, body },
                )))
            }
            ValueKind::Record(tag, fields) if tag == "ct_func_symbol" => {
                let function = self.req(value, fields, "function", Self::string);
                let arguments = self.req(value, fields, "arguments", |d, v| Some(d.ty_args(v)));
                self.unknown(fields, &["function", "arguments"]);
                Some(CtValue::FuncSymbol(FuncSymbolRef {
                    symbol: SymbolRef::new(function?),
                    arguments: arguments?,
                }))
            }
            ValueKind::Record(tag, fields) if tag == "ct_simd" => {
                let dtype_value = self.required(value, fields, "dtype")?;
                let dtype = self.dtype(dtype_value)?;
                let lanes_value = self.required(value, fields, "lanes")?;
                let mut lanes = Vec::new();
                if let Ok(values) = self.list(lanes_value) {
                    for lane in values {
                        let decoded = match &lane.kind {
                            ValueKind::Positional(tag, inner) => match tag.as_str() {
                                "lane_int" => self
                                    .atom(inner)
                                    .and_then(|text| text.parse::<i128>().ok())
                                    .map(mojito_types::ct::CtLane::Int),
                                "lane_float_bits" => {
                                    self.float_bits(inner).map(mojito_types::ct::CtLane::Float)
                                }
                                "lane_bool" => {
                                    self.boolean(inner).map(mojito_types::ct::CtLane::Bool)
                                }
                                _ => None,
                            },
                            _ => None,
                        };
                        match decoded {
                            Some(decoded) => lanes.push(decoded),
                            None => self.error(lane.span, "expected a SIMD lane value"),
                        }
                    }
                }
                self.unknown(fields, &["dtype", "lanes"]);
                Some(CtValue::Simd { dtype, lanes })
            }
            ValueKind::Record(tag, fields) if tag == "ct_pointer" => {
                let offset = self
                    .field(fields, "offset")
                    .ok()
                    .and_then(|v| self.int64(v))?;
                let slots = self.field(fields, "slots").ok()?;
                let memory =
                    if matches!(&slots.kind, ValueKind::Atom(atom) if atom == "dangling") {
                        None
                    } else {
                        Some(self.list(slots).ok()?.iter().map(|slot| {
                        if matches!(&slot.kind, ValueKind::Atom(atom) if atom == "absent") {
                            Some(None)
                        } else { self.ct_value(slot).map(Some) }
                    }).collect::<Option<Vec<_>>>()?)
                    };
                Some(CtValue::Pointer { memory, offset })
            }
            ValueKind::Record(tag, fields) if tag == "ct_pop_array" => {
                let element = self.req(value, fields, "element", Self::ty)?;
                let elements = self.req(value, fields, "elements", |d, v| Some(d.ct_values(v)))?;
                self.unknown(fields, &["element", "elements"]);
                Some(CtValue::PopArray { element, elements })
            }
            ValueKind::Record(tag, fields) if tag == "ct_struct" => {
                let name = self.req(value, fields, "name", Self::symbol)?;
                let fields_value = self.required(value, fields, "fields")?;
                let mut entries = Vec::new();
                if let Ok(values) = self.list(fields_value) {
                    for entry in values {
                        let Ok(entry_fields) = self.record(entry, "ct_field") else {
                            continue;
                        };
                        let field_name = self
                            .required(entry, entry_fields, "name")
                            .and_then(|v| self.symbol(v));
                        let field_value = self
                            .required(entry, entry_fields, "value")
                            .and_then(|v| self.ct_value(v));
                        self.unknown(entry_fields, &["name", "value"]);
                        if let (Some(field_name), Some(field_value)) = (field_name, field_value) {
                            entries.push((field_name, field_value));
                        }
                    }
                }
                self.unknown(fields, &["name", "fields"]);
                Some(CtValue::Struct {
                    name: SymbolRef::new(name),
                    fields: entries,
                })
            }
            ValueKind::Record(tag, fields) if tag == "ct_variant" => {
                let alternatives =
                    self.req(value, fields, "alternatives", |d, v| Some(d.types(v)))?;
                let index = self
                    .field(fields, "index")
                    .ok()
                    .and_then(|v| self.int64(v))
                    .and_then(|index| usize::try_from(index).ok())?;
                let payload = match self.field(fields, "payload") {
                    Ok(payload) => Some(Box::new(self.ct_value(payload)?)),
                    Err(()) => None,
                };
                self.unknown(fields, &["alternatives", "index", "payload"]);
                Some(CtValue::Variant {
                    alternatives,
                    index,
                    payload,
                })
            }
            ValueKind::Record(tag, fields) if tag == "ct_dict" => {
                let spelling = match self.field(fields, "spelling") {
                    Ok(spelling) => Some(self.ty(spelling)?),
                    Err(()) => None,
                };
                let entries_value = self.required(value, fields, "entries")?;
                let mut entries = Vec::new();
                if let Ok(values) = self.list(entries_value) {
                    for entry in values {
                        let Ok(entry_fields) = self.record(entry, "ct_entry") else {
                            continue;
                        };
                        let key = self
                            .required(entry, entry_fields, "key")
                            .and_then(|v| self.ct_value(v));
                        let element = self
                            .required(entry, entry_fields, "value")
                            .and_then(|v| self.ct_value(v));
                        self.unknown(entry_fields, &["key", "value"]);
                        if let (Some(key), Some(element)) = (key, element) {
                            entries.push((key, element));
                        }
                    }
                }
                self.unknown(fields, &["spelling", "entries"]);
                Some(CtValue::Dict { spelling, entries })
            }
            ValueKind::Record(tag, fields) if tag == "ct_set" => {
                let spelling = match self.field(fields, "spelling") {
                    Ok(spelling) => Some(self.ty(spelling)?),
                    Err(()) => None,
                };
                let elements_value = self.required(value, fields, "elements")?;
                let elements = self.ct_values(elements_value);
                self.unknown(fields, &["spelling", "elements"]);
                Some(CtValue::Set { spelling, elements })
            }
            ValueKind::Atom(tag) if tag == "ct_removed_arg" => Some(CtValue::RemovedArg),
            ValueKind::Atom(tag) if tag == "ct_none" => Some(CtValue::None),
            _ => {
                self.error(value.span, "expected compile-time value");
                None
            }
        }
    }
}

/// What a schema 1.0 parameter name resolves to.
enum LegacyBinder {
    /// The one value parameter the artifact declares under that name.
    Typed(ParamExpr),
    /// No value parameter of that name: a deferred slot in value position,
    /// an error in expression position.
    Undeclared,
}

/// Whether a deferred slot older than schema 1.5 spells an elaborator
/// marker, which schema 1.185 withdrew.
fn is_withdrawn_marker(name: &str) -> bool {
    matches!(name, "$local" | "$type" | "$applied") || name.starts_with("$tuple-origin:")
}

/// The `SIMDLength` a schema 1.125 width's lane count `lanes` is:
/// upstream's `SIMDLength.__init__(Int)` of it.
fn legacy_lane_count_length(
    context: &mojito_types::param_expr::ParamContext,
    lanes: &ParamExpr,
) -> Result<ParamExpr, mojito_types::param_expr::ParamError> {
    mojito_types::types::simd_length_converted(
        context,
        LangMethod::SimdLengthFromInt.symbol(),
        lanes,
    )
}

/// The declaration reference an older artifact's binder no argument
/// decides reads as, of a kind the artifact did not record.
fn undecided_reference(binder: &ParamRef) -> mojito_types::param_expr::ParamExpr {
    mojito_types::param_expr::ParamContext::detached().decl_ref(
        binder.id.clone(),
        &binder.name,
        mojito_types::param_expr::MetaTy::value(mojito_types::types::Ty::infer()),
    )
}
