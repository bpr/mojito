//! Method calls a receiver's type answers without a declared signature.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

impl Checker<'_> {
    /// Type a call the receiver's type answers without a declared signature:
    /// the compiler-known collections, string literals, tuples, packs, pointers, and uninit
    /// storage. `None` leaves the call to signature resolution, as it does
    /// a string literal's or a pointer's declared member no rule answers.
    pub(super) fn infer_intrinsic_receiver_call(
        &self,
        site: MethodCallSite<'_>,
    ) -> Result<Option<AstType>, TypeError> {
        let MethodCallSite {
            span,
            object,
            method,
            call,
            obj_ty,
        } = site;
        let MethodCallArguments {
            param_args,
            args,
            kwargs,
            ..
        } = call;
        // A string literal's or a pointer's declared member is its struct's body.
        if (obj_ty.is_string_literal(self.ctx) || obj_ty.is_pointer(self.ctx))
            && self.declared_receiver_member(obj_ty, method).is_some()
        {
            return Ok(None);
        }
        if let Some(applied) = obj_ty.non_pointer_struct(self.ctx)
            && !self.structs.contains_key(applied.symbol.as_str())
            && let Some(ty) = self.infer_unregistered_collection_method(site)?
        {
            return Ok(Some(ty));
        }
        // Raw-seam compatibility only: with the linked stdlib present the
        // nominal prelude `Optional` owns its full method surface below.
        if obj_ty
            .optional_element(self.ctx)
            .is_some_and(|element| element.is_int(self.ctx))
            && !self.declares_lang_struct(LangItem::Optional)
        {
            return self.infer_raw_optional_method(site).map(Some);
        }
        // A `VariadicPack` whose pack is still a parameter answers
        // `__len__()` through its static overload, `Self.Ts.length`, as the
        // pin resolves a register-passable receiver's in a parameter
        // context: the receiver is not read. Its other members are its
        // declared ones.
        if obj_ty.variadic_pack_owned(self.ctx).is_some()
            && method == "__len__"
            && args.is_empty()
            && kwargs.is_empty()
            && param_args.is_empty()
            && let Some(pack) = self.collector_pack(object)
        {
            self.record_pack_query_value(
                span.clone(),
                &pack,
                mojito_types::param_expr::PackQuery::Length,
            );
            return Ok(Some(AstType::int(self.ctx)));
        }
        // A heterogeneous pack that is still a parameter answers its length;
        // any other member waits for the specialization's concrete storage.
        if obj_ty
            .collected_element(self.ctx)
            .is_some_and(|element| element.is_pack_spread(self.ctx))
        {
            reject_kwargs(kwargs)?;
            if method == "__len__" && args.is_empty() && param_args.is_empty() {
                // Upstream's `__len__` forwards to the static
                // `Self.Ts.length`: the call reads no runtime value.
                if let Some(pack) = self.collector_pack(object) {
                    self.record_pack_query_value(
                        span.clone(),
                        &pack,
                        mojito_types::param_expr::PackQuery::Length,
                    );
                }
                return Ok(Some(AstType::int(self.ctx)));
            }
            return Err(TypeError::SymbolicBoundary(format!(
                "method '{method}' of an unbound pack"
            )));
        }
        // A pointer member its declaration does not declare.
        if obj_ty.is_pointer(self.ctx) {
            return Err(TypeError::NoSuchMethod {
                object_type: obj_ty.display(self.printer()).to_string(),
                method: method.to_string(),
            });
        }
        Ok(None)
    }

    /// A `List` or `Set` receiver no linked declaration registers.
    fn infer_unregistered_collection_method(
        &self,
        site: MethodCallSite<'_>,
    ) -> Result<Option<AstType>, TypeError> {
        let MethodCallSite {
            span,
            object,
            method,
            call,
            obj_ty,
        } = site;
        let MethodCallArguments { args, kwargs, .. } = call;
        if let Some(element) = obj_ty.list_element(self.ctx) {
            reject_kwargs(kwargs)?;
            let result = self.infer_list_method(object, method, element, args)?;
            if matches!(
                method,
                "append" | "insert" | "remove" | "pop" | "clear" | "reverse" | "extend"
            ) {
                self.record_interior_invalidation(span.clone(), object);
            }
            return Ok(Some(result));
        }
        if let Some(element) = obj_ty.set_element(self.ctx) {
            return self.infer_set_method(site, element).map(Some);
        }
        Ok(None)
    }

    /// The compiler-known `Set` surface.
    fn infer_set_method(
        &self,
        site: MethodCallSite<'_>,
        element: AstType,
    ) -> Result<AstType, TypeError> {
        let MethodCallSite {
            object,
            method,
            call,
            obj_ty,
            ..
        } = site;
        let MethodCallArguments { args, kwargs, .. } = call;
        reject_kwargs(kwargs)?;
        match method {
            "add" => {
                self.check_place(object)?;
                let add = format!("{}.add", LangItem::Set.name());
                let values = self.builtin_args(&add, 1, args)?;
                if !self.converts_by_origins(values[0], element) {
                    return Err(TypeError::TypeMismatch {
                        expected: element.display(self.printer()).to_string(),
                        found: values[0].display(self.printer()).to_string(),
                        context: format!("{add} value"),
                    });
                }
                self.check_consuming(&args[0], values[0], &format!("{add} value"))?;
                Ok(AstType::none(self.ctx))
            }
            _ => Err(TypeError::NoSuchMethod {
                object_type: obj_ty.display(self.printer()).to_string(),
                method: method.to_string(),
            }),
        }
    }

    /// The raw-seam `Optional[Int]`, present only without the linked stdlib.
    fn infer_raw_optional_method(&self, site: MethodCallSite<'_>) -> Result<AstType, TypeError> {
        let MethodCallSite {
            method,
            call,
            obj_ty,
            ..
        } = site;
        let MethodCallArguments { args, kwargs, .. } = call;
        reject_kwargs(kwargs)?;
        match method {
            "or_else" => {
                let or_else = format!("{}.or_else", LangItem::Optional.name());
                let types = self.builtin_args(&or_else, 1, args)?;
                if self.converts_to_int(types[0]) {
                    Ok(AstType::int(self.ctx))
                } else {
                    Err(TypeError::TypeMismatch {
                        expected: ScalarKind::Int.name().to_string(),
                        found: types[0].display(self.printer()).to_string(),
                        context: format!("{or_else} default"),
                    })
                }
            }
            _ => Err(TypeError::NoSuchMethod {
                object_type: obj_ty.display(self.printer()).to_string(),
                method: method.to_string(),
            }),
        }
    }
}
