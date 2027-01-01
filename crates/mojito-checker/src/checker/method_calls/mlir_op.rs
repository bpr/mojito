//! The `__mlir_op` forms Mojito admits: upstream's
//! `lit.ownership.mark_initialized` and `lit.ownership.mark_destroyed` over a
//! place, which the bundled standard library spells before writing a value's
//! storage through pointers or lane by lane and after moving it out through
//! them,
//! `kgen.struct.extract` of an element of a literal struct,
//! `kgen.struct.load_indirect` of the values a literal struct of pointers
//! addresses,
//! `kgen.source_loc` of the call site an inline chain was entered from,
//! `lit.mojo.version.major`, `.minor`, and `.patch` of the language version,
//! `pop.global_constant` of a compile-time value's static address,
//! `lit.ref.pack.extract` of an element reference of a reference pack,
//! `pop.string.size` and `pop.string.address` over a `!kgen.string`, the
//! `pop.array` ops of `pop_array_ops.rs`, the pointer ops of
//! `pointer_ops.rs`, the atomic ops of `atomic_ops.rs`, the
//! `pop` and `index` ops of `pop_ops.rs` with its `pop.simd.shuffle`, and the LLVM
//! intrinsic call and `llvm.intr.trap` of `llvm_intrinsic.rs`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::param::list::pointer_remove;
use mojito_dialect::kgen::param::operator;
use mojito_dialect::kgen::param::param_op::ParamOp;
use mojito_dialect::kgen::types::{PointerType, StringType, StructType as LiteralStructType};
use mojito_dialect::lit::application::{scalar, static_pointer};
use mojito_dialect::lit::types::{RefPackType, RefType};
use mojito_dialect::mojito::IndexType;
use mojito_dialect::pop::attrs::StringSizeAttr;
use mojito_dialect::types::PayloadAddressSpace;

/// The `__mlir_op` that marks a place initialized.
pub(in crate::checker) const MARK_INITIALIZED: &str = "lit.ownership.mark_initialized";

/// The `__mlir_op` that ends a place's value without destroying it.
pub(in crate::checker) const MARK_DESTROYED: &str = "lit.ownership.mark_destroyed";

impl Checker<'_> {
    /// Type the `__mlir_op` statement `lit.ownership.mark_initialized` or
    /// `lit.ownership.mark_destroyed` over `__get_mvalue_as_litref(place)`.
    /// The first marks `place` initialized, so a constructor may write its
    /// storage through pointers (`Tuple.__init__`); the second ends its
    /// value without destroying it, after its storage was moved out through
    /// pointers (`Tuple.consume_elements`). Each is accepted only in the
    /// bundled modules that reach compiler-private storage or, as `SIMD`'s
    /// element list and `StaticTuple`'s initializers do, initialize `out
    /// self` element by element, and over the error the `with` desugar
    /// stashes (`with_stmt.rs`). Every other
    /// spelling is an LLVM intrinsic call ([`Self::infer_llvm_intrinsic_op`]),
    /// the LLVM dialect's trap ([`Self::infer_llvm_trap_op`]),
    /// a type rebind ([`Self::infer_kgen_rebind_op`]),
    /// a struct element read ([`Self::infer_kgen_struct_extract_op`]), an
    /// indirect struct load ([`Self::infer_kgen_load_indirect_op`]), a
    /// source location ([`Self::infer_kgen_source_loc_op`]), a global
    /// constant's address ([`Self::infer_global_constant_op`]), a language
    /// version component ([`Self::infer_mojo_version_op`]), a
    /// KGEN string read ([`Self::infer_string_op`]), a pointer op
    /// ([`Self::infer_pointer_op`]), an atomic op
    /// ([`Self::infer_atomic_op`]), a lane gather
    /// ([`Self::infer_simd_shuffle_op`]), or a
    /// `pop` or `index` op ([`Self::infer_pop_op`]). The
    /// statement's op is `MlirOpKind::MarkInitialized` or
    /// `MlirOpKind::MarkDestroyed`.
    pub(super) fn infer_mlir_op(
        &self,
        span: &SourceSpan,
        method: &str,
        call: MethodCallArguments<'_>,
    ) -> Result<AstType, TypeError> {
        const LLVM_INTRINSIC: &str = "pop.call_llvm_intrinsic";
        const STRUCT_EXTRACT: &str = "kgen.struct.extract";
        const REF_PACK_EXTRACT: &str = "lit.ref.pack.extract";
        const LOAD_INDIRECT: &str = "kgen.struct.load_indirect";
        const SIMD_SHUFFLE: &str = "pop.simd.shuffle";
        const STRING_SIZE: &str = "pop.string.size";
        const STRING_ADDRESS: &str = "pop.string.address";
        const SOURCE_LOC: &str = "kgen.source_loc";
        const REBIND: &str = "kgen.rebind";
        const LLVM_TRAP: &str = "llvm.intr.trap";
        const GLOBAL_CONSTANT: &str = "pop.global_constant";
        if method == LLVM_INTRINSIC {
            return self.infer_llvm_intrinsic_op(span, method, call);
        }
        if method == LLVM_TRAP {
            return self.infer_llvm_trap_op(span, method, call);
        }
        if matches!(method, STRUCT_EXTRACT | REF_PACK_EXTRACT) {
            return self.infer_kgen_struct_extract_op(span, method, call);
        }
        if method == LOAD_INDIRECT {
            return self.infer_kgen_load_indirect_op(span, method, call);
        }
        if method == REBIND {
            return self.infer_kgen_rebind_op(span, method, call);
        }
        if method == SIMD_SHUFFLE {
            return self.infer_simd_shuffle_op(span, method, call);
        }
        if method == SOURCE_LOC {
            return self.infer_kgen_source_loc_op(span, method, call);
        }
        if method == GLOBAL_CONSTANT {
            return self.infer_global_constant_op(span, method, call);
        }
        if matches!(
            method,
            super::atomic_ops::ATOMIC_RMW
                | super::atomic_ops::ATOMIC_CMPXCHG
                | super::atomic_ops::FENCE
        ) {
            return self.infer_atomic_op(span, method, call);
        }
        if let Some(op) = mojito_dialect::mlir::PointerOp::parse(method) {
            return self.infer_pointer_op(span, op, call);
        }
        if let Some(op) = mojito_dialect::mlir::MojoVersionOp::parse(method) {
            return self.infer_mojo_version_op(span, method, op, call);
        }
        if matches!(
            method,
            super::pop_array_ops::POP_ARRAY_REPEAT
                | super::pop_array_ops::POP_ARRAY_GET
                | super::pop_array_ops::POP_ARRAY_REPLACE
        ) {
            return self.infer_pop_array_op(span, method, call);
        }
        if method == super::pop_array_ops::POP_ARRAY_GEP {
            return self.infer_pop_array_gep(span, call);
        }
        if method == STRING_SIZE {
            return self.infer_string_op(span, method, StringOp::Size, call);
        }
        if method == STRING_ADDRESS
            && super::super::overload_support::is_bundled_kgen_string_source(span.source.as_deref())
        {
            return self.infer_string_op(span, method, StringOp::Address, call);
        }
        if !matches!(method, MARK_INITIALIZED | MARK_DESTROYED) {
            return self.infer_pop_op(span, method, call);
        }
        let MethodCallArguments {
            param_args,
            args,
            kwargs,
            ..
        } = call;
        let rejected = || {
            TypeError::Unsupported(format!(
                "'__mlir_op' is accepted only as '{MARK_INITIALIZED}' or '{MARK_DESTROYED}' over \
                 '__get_mvalue_as_litref(place)' in the bundled standard library"
            ))
        };
        if !param_args.is_empty() || !kwargs.is_empty() {
            return Err(rejected());
        }
        let [
            Expr {
                kind:
                    ExprKind::Call {
                        name,
                        param_args,
                        args,
                        kwargs,
                    },
                ..
            },
        ] = args
        else {
            return Err(rejected());
        };
        let [place] = args.as_slice() else {
            return Err(rejected());
        };
        let admitted = super::super::overload_support::is_bundled_ownership_marker_source(
            span.source.as_deref(),
        ) || matches!(&place.kind, ExprKind::Identifier(name) if with_stmt::is_hidden_binding(name));
        if !admitted
            || name != "__get_mvalue_as_litref"
            || !param_args.is_empty()
            || !kwargs.is_empty()
        {
            return Err(rejected());
        }
        if method == MARK_INITIALIZED
            && let ExprKind::Identifier(name) = &place.kind
            && let Some(owner) = self.lookup_owner(name)
        {
            self.uninitialized.borrow_mut().remove(&owner);
        }
        self.origin_place(place).map_err(|error| match error {
            TypeError::UndefinedVariable(_) => error,
            _ => rejected(),
        })?;
        self.infer(place)?;
        self.record_mlir_op(
            span.clone(),
            if method == MARK_INITIALIZED {
                mojito_checked::checked::MlirOpKind::MarkInitialized
            } else {
                mojito_checked::checked::MlirOpKind::MarkDestroyed
            },
        );
        Ok(AstType::none(self.ctx))
    }

    /// Type ``__mlir_op.`kgen.rebind`[_type=T](v)``, recording it as
    /// `MlirOpKind::Rebind`: `v` read at `T`, as upstream's `rebind` body
    /// spells it. The check judges neither type: whether the two agree is
    /// each instance's question, which the elaborator answers.
    fn infer_kgen_rebind_op(
        &self,
        span: &SourceSpan,
        name: &str,
        call: MethodCallArguments<'_>,
    ) -> Result<AstType, TypeError> {
        let MethodCallArguments {
            param_args,
            args,
            kwargs,
            ..
        } = call;
        let invalid = |reason: String| TypeError::BadCall {
            func: name.to_string(),
            reason,
        };
        if !kwargs.is_empty() {
            return Err(invalid("op operands are positional".to_string()));
        }
        let mut result = None;
        for argument in param_args {
            match argument {
                mojito_ast::ast::ParamArg::Named {
                    name: attribute,
                    value,
                } if attribute == "_type" => result = Some(value.as_ref()),
                mojito_ast::ast::ParamArg::Named {
                    name: attribute, ..
                } => {
                    return Err(invalid(format!(
                        "attribute '{attribute}' is not an inherent attribute of '{name}'"
                    )));
                }
                mojito_ast::ast::ParamArg::Value(_) => {
                    return Err(invalid("op attributes are named".to_string()));
                }
            }
        }
        let result = result.ok_or_else(|| {
            invalid(format!(
                "unable to infer result type from MLIR operation '{name}'"
            ))
        })?;
        let [operand] = args else {
            return Err(invalid(format!(
                "op expected 1 operand, but found {}",
                args.len()
            )));
        };
        let result = self.mlir_result_type(result)?;
        self.infer(operand)?;
        self.record_mlir_op(span.clone(), mojito_checked::checked::MlirOpKind::Rebind);
        Ok(result)
    }

    /// Type ``__mlir_op.`kgen.struct.load_indirect`(p)``, recording it as
    /// `MlirOpKind::StructLoadIndirect`: the literal struct of
    /// the values the literal struct of `!kgen.pointer`s `p` addresses, as
    /// upstream's `VariadicPack` spells its elements' load over
    /// `get_as_kgen_pack()`. A struct whose list of pointers is still open
    /// loads the list's `variadic_ptrremove_map`.
    fn infer_kgen_load_indirect_op(
        &self,
        span: &SourceSpan,
        name: &str,
        call: MethodCallArguments<'_>,
    ) -> Result<AstType, TypeError> {
        let MethodCallArguments {
            param_args,
            args,
            kwargs,
            ..
        } = call;
        let invalid = |reason: String| TypeError::BadCall {
            func: name.to_string(),
            reason,
        };
        if !param_args.is_empty() || !kwargs.is_empty() {
            return Err(invalid("op takes no attributes".to_string()));
        }
        let [operand] = args else {
            return Err(invalid(format!(
                "op expected 1 operand, but found {}",
                args.len()
            )));
        };
        let operand_ty = self.infer(operand)?;
        let not_pointers = || {
            invalid(format!(
                "op operand must be a '!kgen.struct' of '!kgen.pointer's, but got '{operand_ty}'",
                operand_ty = operand_ty.display(self.printer())
            ))
        };
        let ctx = &*self.ctx;
        let elements = self
            .literal_struct_elements(operand_ty)
            .ok_or_else(not_pointers)?;
        let loaded = match elements.as_slice() {
            [spread] if let Some(list) = spread.list_spread(ctx) => {
                let pointees = pointer_remove(ctx, list).map_err(|_| not_pointers())?;
                self.param_list_tuple(pointees, operand)?
            }
            _ => {
                let pointees = elements
                    .iter()
                    .map(|element| element.kgen_pointee(ctx).map(|pointee| pointee.0))
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(not_pointers)?;
                AstType(LiteralStructType::get(ctx, pointees).into())
            }
        };
        self.record_mlir_op(
            span.clone(),
            mojito_checked::checked::MlirOpKind::StructLoadIndirect,
        );
        Ok(loaded)
    }

    /// Type ``__mlir_op.`kgen.struct.extract`[index=i.__mlir_index__()](s)``,
    /// recording it as `MlirOpKind::StructExtract`: element `i`
    /// of the literal struct `s` (`!kgen.struct<…>`), typed as a compile-time subscript of that storage types it. The
    /// `index` attribute is a compile-time `Int`'s `__mlir_index__()`, as
    /// upstream's `_RegisterPackType.__getitem_param__` spells it.
    ///
    /// ``__mlir_op.`lit.ref.pack.extract`[index=…](p)`` reads the same way
    /// from a reference pack `p` (`!lit.ref.pack`): its `i`th element reference, a `!lit.ref` under the pack's origin,
    /// as `VariadicPack.__getitem_param__` spells it.
    fn infer_kgen_struct_extract_op(
        &self,
        span: &SourceSpan,
        name: &str,
        call: MethodCallArguments<'_>,
    ) -> Result<AstType, TypeError> {
        let MethodCallArguments {
            param_args,
            args,
            kwargs,
            ..
        } = call;
        let invalid = |reason: &str| TypeError::BadCall {
            func: name.to_string(),
            reason: reason.to_string(),
        };
        if !kwargs.is_empty() {
            return Err(invalid("op operands are positional"));
        }
        let mut index = None;
        for argument in param_args {
            match argument {
                mojito_ast::ast::ParamArg::Named {
                    name: attribute,
                    value,
                } if attribute == "index" => index = Some(value.as_ref()),
                mojito_ast::ast::ParamArg::Named {
                    name: attribute, ..
                } => {
                    return Err(invalid(&format!(
                        "attribute '{attribute}' is not an inherent attribute of '{name}'"
                    )));
                }
                mojito_ast::ast::ParamArg::Value(_) => {
                    return Err(invalid("op attributes are named"));
                }
            }
        }
        // An `index` attribute literal (``__mlir_attr.`1:index` ``) is the
        // `Int` it spells.
        let literal = match index {
            Some(attribute @ mojito_ast::ast::ParamArg::Value(expression)) => {
                super::pop_ops::mlir_attribute(attribute)
                    .and_then(|attribute| attribute.strip_suffix(":index"))
                    .and_then(|digits| mojito_common::literal::IntLiteral::parse_radix(digits, 10))
                    .map(|value| Expr::new(ExprKind::Int(value), expression.span))
            }
            _ => None,
        };
        let index = match (index, literal.as_ref()) {
            (_, Some(literal)) => literal,
            (
                Some(mojito_ast::ast::ParamArg::Value(Expr {
                    kind:
                        ExprKind::MethodCall {
                            object,
                            method,
                            args,
                            kwargs,
                        },
                    ..
                })),
                None,
            ) if method == "__mlir_index__" && args.is_empty() && kwargs.is_empty() => object,
            (Some(_), None) => {
                return Err(TypeError::Unsupported(format!(
                    "'{name}' takes its 'index' attribute as a compile-time \
                     'Int.__mlir_index__()'"
                )));
            }
            (None, None) => return Err(invalid("op requires attribute 'index'")),
        };
        let [operand] = args else {
            return Err(invalid(&format!(
                "op takes 1 operand(s), got {}",
                args.len()
            )));
        };
        let operand_ty = self.infer(operand)?;
        let extracted = operand_ty;
        let (elements, origin) = if name == "lit.ref.pack.extract" {
            let pack = extracted.dyn_cast::<RefPackType>(self.ctx).ok_or_else(|| {
                invalid(&format!(
                    "operand #0 must be a '!lit.ref.pack', but got '{operand_ty}'",
                    operand_ty = operand_ty.display(self.printer())
                ))
            })?;
            let elements = pack.elements.iter().copied().map(AstType).collect();
            (elements, Some(pack.origin))
        } else {
            let elements = self.literal_struct_elements(extracted).ok_or_else(|| {
                invalid(&format!(
                    "operand #0 must be a '!kgen.struct', but got '{operand_ty}'",
                    operand_ty = operand_ty.display(self.printer())
                ))
            })?;
            (elements, None)
        };
        let built = self.compile_dependent_ct_expr(index)?;
        if !self
            .value_type(built)
            .is_some_and(|ty| ty.is_int(self.ctx) || ty.is_int_literal(self.ctx))
        {
            return Err(invalid("attribute 'index' takes a compile-time 'Int'"));
        }
        let element = self.tuple_storage_element(&elements, index)?;
        let result = match origin {
            Some(origin) => {
                let space = PayloadAddressSpace::Known(0);
                AstType(RefType::get(self.ctx, element.0, origin, space).into())
            }
            None => element,
        };
        self.record_mlir_op(
            span.clone(),
            mojito_checked::checked::MlirOpKind::StructExtract {
                index: built.into(),
            },
        );
        Ok(result)
    }

    /// Type ``__mlir_op.`kgen.source_loc`[inlineCount=n.__mlir_index__(),
    /// _type=Tuple[index, index, !kgen.string]]()``, recording it as
    /// `MlirOpKind::SourceLoc`: the line, column, and file of
    /// the call site `n` inlined frames out from the op, as upstream's
    /// `source_location` and `call_location` spell it. `inlineCount` is a
    /// compile-time `Int`'s `__mlir_index__()`, and `_type` must name that
    /// tuple, the op's only result type.
    fn infer_kgen_source_loc_op(
        &self,
        span: &SourceSpan,
        name: &str,
        call: MethodCallArguments<'_>,
    ) -> Result<AstType, TypeError> {
        let MethodCallArguments {
            param_args,
            args,
            kwargs,
            ..
        } = call;
        let invalid = |reason: &str| TypeError::BadCall {
            func: name.to_string(),
            reason: reason.to_string(),
        };
        if !kwargs.is_empty() || !args.is_empty() {
            return Err(invalid(&format!(
                "op takes 0 operand(s), got {}",
                args.len() + kwargs.len()
            )));
        }
        let (mut count, mut result) = (None, None);
        for argument in param_args {
            match argument {
                mojito_ast::ast::ParamArg::Named {
                    name: attribute,
                    value,
                } if attribute == "inlineCount" => count = Some(value.as_ref()),
                mojito_ast::ast::ParamArg::Named {
                    name: attribute,
                    value,
                } if attribute == "_type" => result = Some(value.as_ref()),
                mojito_ast::ast::ParamArg::Named {
                    name: attribute, ..
                } => {
                    return Err(invalid(&format!(
                        "attribute '{attribute}' is not an inherent attribute of '{name}'"
                    )));
                }
                mojito_ast::ast::ParamArg::Value(_) => {
                    return Err(invalid("op attributes are named"));
                }
            }
        }
        let count = match count {
            Some(mojito_ast::ast::ParamArg::Value(Expr {
                kind:
                    ExprKind::MethodCall {
                        object,
                        method,
                        args,
                        kwargs,
                    },
                ..
            })) if method == "__mlir_index__" && args.is_empty() && kwargs.is_empty() => object,
            Some(_) => {
                return Err(TypeError::Unsupported(format!(
                    "'{name}' takes its 'inlineCount' attribute as a compile-time \
                     'Int.__mlir_index__()'"
                )));
            }
            None => return Err(invalid("op requires attribute 'inlineCount'")),
        };
        let Some(result) = result else {
            return Err(invalid("op requires attribute '_type'"));
        };
        let result = self.mlir_result_type(result)?;
        let ctx = &*self.ctx;
        let is_location = result.tuple_elements(ctx).is_some_and(|elements| {
            matches!(elements.as_slice(), [line, column, file]
                    if line.isa::<IndexType>(ctx)
                        && column.isa::<IndexType>(ctx)
                        && file.isa::<StringType>(ctx))
        });
        if !is_location {
            return Err(invalid(&format!(
                "result type must be 'Tuple[index, index, !kgen.string]', but got '{}'",
                result.display(self.printer())
            )));
        }
        let built = self.compile_dependent_ct_expr(count)?;
        if !self.value_type(built).is_some_and(|ty| ty.is_int(ctx)) {
            return Err(invalid(
                "attribute 'inlineCount' takes a compile-time 'Int'",
            ));
        }
        self.record_mlir_op(
            span.clone(),
            mojito_checked::checked::MlirOpKind::SourceLoc {
                inline_count: built.into(),
            },
        );
        Ok(result)
    }

    /// Type ``__mlir_op.`lit.mojo.version.major`()`` (or `.minor`, `.patch`),
    /// which upstream's `MojoVersion` spells: no attributes or operands, and
    /// an `index` result the op folds to, the component of
    /// [`mojito_dialect::mlir::MOJO_VERSION`]. It records that constant as the
    /// parameter value the emitter lowers. Type
    /// ``__mlir_op.`pop.global_constant`[value=v]()``: the static, read-only
    /// address of the compile-time value `v`, a `!kgen.pointer` to `v`'s type,
    /// as upstream's op infers it. `v` is built as a dependent expression, so
    /// a template's instance closes it. The op's optional `alignment`
    /// attribute is outside the subset.
    fn infer_global_constant_op(
        &self,
        span: &SourceSpan,
        name: &str,
        call: MethodCallArguments<'_>,
    ) -> Result<AstType, TypeError> {
        let MethodCallArguments {
            param_args,
            args,
            kwargs,
            ..
        } = call;
        let invalid = |reason: String| TypeError::BadCall {
            func: name.to_string(),
            reason,
        };
        if !args.is_empty() || !kwargs.is_empty() {
            return Err(invalid("op requires zero operands".to_string()));
        }
        let mut value = None;
        for argument in param_args {
            match argument {
                mojito_ast::ast::ParamArg::Named {
                    name: attribute,
                    value: argument,
                } if attribute == "value" => value = Some(argument.as_ref()),
                mojito_ast::ast::ParamArg::Named {
                    name: attribute, ..
                } if attribute == "alignment" => {
                    return Err(TypeError::Unsupported(format!(
                        "the 'alignment' attribute of '{name}' is not supported; omit it"
                    )));
                }
                mojito_ast::ast::ParamArg::Named {
                    name: attribute, ..
                } => {
                    return Err(invalid(format!(
                        "attribute '{attribute}' is not an inherent attribute of '{name}'"
                    )));
                }
                mojito_ast::ast::ParamArg::Value(_) => {
                    return Err(invalid("op attributes are named".to_string()));
                }
            }
        }
        let Some(mojito_ast::ast::ParamArg::Value(value)) = value else {
            return Err(invalid("op requires attribute 'value'".to_string()));
        };
        let value = {
            let _lifting = self.lifting_position();
            self.compile_dependent_ct_expr(value)?
        };
        let element = self.value_type(value).ok_or_else(|| {
            invalid(format!(
                "attribute 'value' must be a compile-time value, but got '{}'",
                self.spelled_kind(value)
            ))
        })?;
        self.record_mlir_op(
            span.clone(),
            mojito_checked::checked::MlirOpKind::GlobalConstant {
                value: value.into(),
            },
        );
        let space = PayloadAddressSpace::Known(0);
        Ok(AstType(PointerType::get(self.ctx, element.0, space).into()))
    }

    fn infer_mojo_version_op(
        &self,
        span: &SourceSpan,
        name: &str,
        op: mojito_dialect::mlir::MojoVersionOp,
        call: MethodCallArguments<'_>,
    ) -> Result<AstType, TypeError> {
        let MethodCallArguments {
            param_args,
            args,
            kwargs,
            ..
        } = call;
        let invalid = |reason: String| TypeError::BadCall {
            func: name.to_string(),
            reason,
        };
        if let Some(argument) = param_args.first() {
            let attribute = match argument {
                mojito_ast::ast::ParamArg::Named { name, .. } => name.as_str(),
                mojito_ast::ast::ParamArg::Value(_) => "",
            };
            return Err(invalid(format!(
                "attribute '{attribute}' is not an inherent attribute of '{name}'"
            )));
        }
        if !args.is_empty() || !kwargs.is_empty() {
            return Err(invalid("op requires zero operands".to_string()));
        }
        let value = ParamKey::index(self.ctx, op.value());
        self.record_param_read(span.clone(), value, None);
        Ok(AstType::index(self.ctx))
    }

    /// The element types of a `!kgen.struct<…>`.
    fn literal_struct_elements(&self, ty: AstType) -> Option<Vec<AstType>> {
        ty.dyn_cast::<LiteralStructType>(self.ctx)
            .map(|storage| storage.0.iter().copied().map(AstType).collect())
    }

    /// Type ``__mlir_op.`pop.string.size`(s)`` or
    /// ``__mlir_op.`pop.string.address`(s)`` over a `!kgen.string`: the
    /// string's byte length, a `!kgen.scalar<index>` (an `Int`'s storage,
    /// as at the pin), or the address of its static
    /// bytes. A compile-time operand (`Self.value` in
    /// `StringLiteral.byte_length`) records the parameter value `op` folds
    /// once the string is bound; a run-time one (`StaticString(_kgen)`)
    /// records the `pop` op that reads it. The address is a `Pointer[Byte]`, accepted only in the bundled
    /// library, where upstream's is the `!kgen.pointer` its `Pointer` wraps.
    fn infer_string_op(
        &self,
        span: &SourceSpan,
        name: &str,
        op: StringOp,
        call: MethodCallArguments<'_>,
    ) -> Result<AstType, TypeError> {
        let MethodCallArguments {
            param_args,
            args,
            kwargs,
            ..
        } = call;
        let invalid = |reason: String| TypeError::BadCall {
            func: name.to_string(),
            reason,
        };
        if !kwargs.is_empty() {
            return Err(invalid("op operands are positional".to_string()));
        }
        if let Some(argument) = param_args.first() {
            let attribute = match argument {
                mojito_ast::ast::ParamArg::Named { name, .. } => name.as_str(),
                mojito_ast::ast::ParamArg::Value(_) => "",
            };
            return Err(invalid(format!(
                "attribute '{attribute}' is not an inherent attribute of '{name}'"
            )));
        }
        let [operand] = args else {
            return Err(invalid(format!(
                "op takes 1 operand(s), got {}",
                args.len()
            )));
        };
        let operand_ty = self.infer(operand)?;
        if !operand_ty.isa::<StringType>(self.ctx) {
            return Err(invalid(format!(
                "operand #0 must be a '{}', but got '{}'",
                mojito_dialect::display::KGEN_STRING_TYPE_SPELLING,
                operand_ty.display(self.printer())
            )));
        }
        match self.compile_dependent_ct_expr(operand) {
            Ok(string) => {
                let folded = match op {
                    StringOp::Size => StringSizeAttr::get(self.ctx, string),
                    StringOp::Address => operator::get(self.ctx, ParamOp::StringAddress, &[string]),
                };
                let value = folded.map_err(|error| TypeError::Unsupported(error.to_string()))?;
                self.record_at(span.clone()).operation = Some(Box::new(
                    mojito_checked::checked::DecidedOp::ParamConstant {
                        value: value.into(),
                        literal_target: None,
                    },
                ));
            }
            Err(_) => self.record_mlir_op(
                span.clone(),
                mojito_checked::checked::MlirOpKind::Pop {
                    op: match op {
                        StringOp::Size => mojito_dialect::mlir::MlirOp::PopStringSize,
                        StringOp::Address => mojito_dialect::mlir::MlirOp::PopStringAddress,
                    },
                    fastmath: None,
                },
            ),
        }
        Ok(match op {
            StringOp::Size => AstType::scalar_storage(self.ctx, Dtype::Int),
            StringOp::Address => AstType(static_pointer(self.ctx, scalar(self.ctx, Dtype::UInt8))),
        })
    }
}

/// The read of a `!kgen.string` an op makes.
#[derive(Clone, Copy)]
enum StringOp {
    Size,
    Address,
}
