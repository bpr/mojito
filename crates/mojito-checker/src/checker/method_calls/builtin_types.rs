//! Built-in receiver methods: Pointer's rule members, struct dunders, List,
//! and field invocations.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

/// The members of the declared `Pointer` a checker rule answers ahead of
/// the declaration: the construction rules. A member off this list
/// resolves to the declared body: the subscript syntax (`p[]`, `p[i]`,
/// `p[unsafe_offset=i]`) and an explicit `p.__getitem__(…)` call both run
/// a declared getter.
pub(in crate::checker) const POINTER_RULE_MEMBERS: &[&str] = &["__init__", "__merge_with__"];

/// Whether a checker rule answers the declared `Pointer`'s `member`
/// ([`POINTER_RULE_MEMBERS`]).
pub(in crate::checker) fn pointer_rule_member(member: &str) -> bool {
    POINTER_RULE_MEMBERS.contains(&member)
}

impl Checker<'_> {
    /// If `recv` is a `struct` defining dunder method `name`, type the implicit
    /// call `recv.name(args…)` — the operator / subscript / builtin dispatch that
    /// turns a user struct into a first-class value type. Checks arity and argument
    /// coercion and returns the (type-argument-substituted) result type. Returns
    /// `None` when `recv` isn't a struct or has no such method, so the caller falls
    /// back to its own operator/builtin error.
    pub(in crate::checker) fn struct_dunder(
        &self,
        recv: AstType,
        name: &str,
        args: &[AstType],
    ) -> Option<Result<AstType, TypeError>> {
        let (info, sig, targs) = self.struct_dunder_signature_for(recv, name, args)?;
        let at_receiver =
            |ty: &TableType| self.type_handle(&self.substitute_at(ty.ty(), info, &targs));
        let params: Vec<AstType> = match sig.params.iter().map(at_receiver).collect() {
            Ok(params) => params,
            Err(error) => return Some(Err(error)),
        };
        if params.len() != args.len() {
            return Some(Err(TypeError::ArityMismatch {
                name: name.to_string(),
                expected: params.len(),
                got: args.len(),
            }));
        }
        for (arg, expected) in args.iter().zip(&params) {
            if !self.converts_by_origins(*arg, *expected) {
                return Some(Err(TypeError::TypeMismatch {
                    expected: expected.display(self.printer()).to_string(),
                    found: arg.display(self.printer()).to_string(),
                    context: format!("argument to '{name}'"),
                }));
            }
        }
        Some(at_receiver(&sig.ret))
    }

    /// The dunder overload implicit dispatch selects for `args`: among the
    /// same-arity declarations, the first whose parameters accept the operand
    /// types (`StringSpan.__eq__(rhs: Self)` beside `__eq__(rhs: String)`), else
    /// the first same-arity declaration so the mismatch diagnostic names a
    /// real signature. A compiler-typed receiver answers from the struct
    /// it is an instance of ([`Self::nominal_struct`]).
    pub(in crate::checker) fn struct_dunder_signature_for<'a>(
        &'a self,
        recv: AstType,
        name: &str,
        args: &[AstType],
    ) -> Option<(&'a StructInfo, &'a MethodSig, Vec<TyArg>)> {
        let applied = self.nominal_struct(recv)?;
        let targs = self.held_arguments(&applied.args).ok()?;
        let info = self.structs.get(applied.symbol.as_str())?;
        let candidates = info.methods.get(name)?;
        let same_arity = || {
            candidates
                .iter()
                .filter(|sig| sig.params.len() == args.len())
        };
        let accepts = |sig: &MethodSig| {
            sig.params.iter().zip(args).all(|(param, arg)| {
                self.value_coerces(
                    *arg,
                    self.asked(&self.substitute_at(param.ty(), info, &targs)),
                )
            })
        };
        let sig = same_arity()
            .find(|sig| accepts(sig))
            .or_else(|| same_arity().next())?;
        Some((info, sig, targs))
    }

    /// Type a `List` method call. The **mutating** methods (`append`, `insert`,
    /// `remove`, `pop`, `clear`, `reverse`, `extend`) require a plain variable
    /// receiver (so they can mutate its binding in place); the **query** methods
    /// (`count`, `index`) work on any list. `remove`/`count`/`index` require an
    /// equatable element type.
    pub(in crate::checker) fn infer_list_method(
        &self,
        object: &Expr,
        method: &str,
        elem: AstType,
        args: &[Expr],
    ) -> Result<AstType, TypeError> {
        let no_such = || TypeError::NoSuchMethod {
            object_type: AstType::list_of(self.ctx, elem)
                .display(self.printer())
                .to_string(),
            method: method.to_string(),
        };
        let mutating = matches!(
            method,
            "append" | "insert" | "remove" | "pop" | "clear" | "reverse" | "extend"
        );
        // A mutating method mutates its receiver, so the receiver must be a
        // writable place (a variable or a field/index chain rooted at one) —
        // not a temporary. Reading `check_place` validates exactly that.
        if mutating && self.check_place(object).is_err() {
            return Err(TypeError::MutationRequiresVariable(method.to_string()));
        }
        // `remove`/`count`/`index` compare elements, so require an equatable type.
        if matches!(method, "remove" | "count" | "index") && !self.is_list_equatable(elem) {
            return Err(TypeError::TypeMismatch {
                expected: "an equatable element type".to_string(),
                found: elem.display(self.printer()).to_string(),
                context: format!("'{method}'"),
            });
        }
        // Require the argument at position `i` to coerce to the element type.
        let expect_elem = |tys: &[AstType], i: usize| -> Result<(), TypeError> {
            if self.converts_by_origins(tys[i], elem) {
                Ok(())
            } else {
                Err(TypeError::TypeMismatch {
                    expected: elem.display(self.printer()).to_string(),
                    found: tys[i].display(self.printer()).to_string(),
                    context: format!("argument to '{method}'"),
                })
            }
        };
        match method {
            "append" => {
                let tys = self.builtin_args("append", 1, args)?;
                expect_elem(&tys, 0)?;
                Ok(AstType::none(self.ctx))
            }
            "insert" => {
                let tys = self.builtin_args("insert", 2, args)?;
                if !self.converts_to_int(tys[0]) {
                    return Err(TypeError::TypeMismatch {
                        expected: ScalarKind::Int.name().to_string(),
                        found: tys[0].display(self.printer()).to_string(),
                        context: "insert index".to_string(),
                    });
                }
                expect_elem(&tys, 1)?;
                Ok(AstType::none(self.ctx))
            }
            "remove" => {
                let tys = self.builtin_args("remove", 1, args)?;
                expect_elem(&tys, 0)?;
                Ok(AstType::none(self.ctx))
            }
            "pop" => {
                // `pop()` (last) or `pop(i)` — an optional `Int` index.
                if args.len() > 1 {
                    return Err(TypeError::ArityMismatch {
                        name: "pop".into(),
                        expected: 1,
                        got: args.len(),
                    });
                }
                if let Some(a) = args.first() {
                    let ity = self.infer(a)?;
                    if !self.converts_to_int(ity) {
                        return Err(TypeError::TypeMismatch {
                            expected: ScalarKind::Int.name().to_string(),
                            found: ity.display(self.printer()).to_string(),
                            context: "pop index".to_string(),
                        });
                    }
                }
                Ok(elem)
            }
            "clear" | "reverse" => {
                self.builtin_args(method, 0, args)?;
                Ok(AstType::none(self.ctx))
            }
            "extend" => {
                let tys = self.builtin_args("extend", 1, args)?;
                let expected = AstType::list_of(self.ctx, elem);
                if !tys[0].is_equal_canon(self.ctx, expected) {
                    return Err(TypeError::TypeMismatch {
                        expected: expected.display(self.printer()).to_string(),
                        found: tys[0].display(self.printer()).to_string(),
                        context: "argument to 'extend'".to_string(),
                    });
                }
                Ok(AstType::none(self.ctx))
            }
            "count" | "index" => {
                let tys = self.builtin_args(method, 1, args)?;
                expect_elem(&tys, 0)?;
                Ok(AstType::int(self.ctx))
            }
            _ => Err(no_such()),
        }
    }

    /// Type a call through a callable-typed struct field: validate the
    /// arguments against the stored contract and record the field's callable
    /// type, so the call is the invocation of the field's read.
    pub(super) fn infer_field_invocation(
        &self,
        span: SourceSpan,
        _object: &Expr,
        callable: AstType,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<AstType, TypeError> {
        let (ret, _, error, ..) =
            self.infer_callable_ty(&span, "<callable>", callable, (&[], None), args, kwargs)?;
        self.record_call_environment_effects(span.clone(), callable, &[], &[], args, kwargs)?;
        if let Some(target) = self.indirect_callable_target(callable) {
            self.record_at(span.clone()).overload_target = Some(target);
        }
        self.record_at(span.clone()).field_invocation = Some(self.held_type(callable)?);
        if let Some(error) = error.filter(|ty| !self.is_never(*ty)) {
            self.require_call_error(span, "call through a stored callable field", error)?;
        }
        Ok(ret)
    }
}
