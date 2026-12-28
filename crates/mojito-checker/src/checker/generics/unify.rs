//! Solving a declaration's parameters from the types of a use's arguments, as
//! upstream unifies the type an argument is declared with against the one it
//! has.
//!
//! Both walks read the dialects' types and bind what the callers hold, a `Ty`
//! and a `ParamExpr`, through the check's [`Seam`].

use super::solve_applied_args;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use crate::checker::*;
use mojito_checked::ast_type::{AstType, Seam};
use mojito_dialect::kgen::param::boolean::read_binder;
use mojito_dialect::kgen::param::domain::LiteralKind;
use mojito_dialect::kgen::param::list::type_list;
use mojito_dialect::kgen::param::{ParamKey, PayloadBinder};
use mojito_dialect::kgen::types::{
    FuncType, NeverType, ParamListType, ParamType, ParamTypeBody, PointerType, SimdDtypeSlot,
    SimdType, SimdWidthSlot, VariantType,
};
use mojito_dialect::lit::types::{RefPackType, RefType, StructType};
use mojito_dialect::mojito::InferType;
use mojito_dialect::type_facts::environment_coerces;
use mojito_dialect::types::{PayloadAddressSpace, PayloadDtype, PayloadTyArg};
use mojito_types::types::{address_space_value, dtype_value, simd_length_value};
use pliron::printable::Printable;

/// What a type parameter binds when an argument of the type it is given
/// solves it.
pub(in crate::checker) type Deduce<'a> = &'a dyn Fn(AstType) -> AstType;

/// The walk that solves type parameters.
pub(in crate::checker) struct TypeSolver<'a, 'c> {
    pub seam: &'a Seam<'c>,
    pub subst: &'a mut TySubst,
    pub deduce: Deduce<'a>,
}

impl TypeSolver<'_, '_> {
    /// Bind each type parameter `pattern` names to the part of `actual` at its
    /// position.
    ///
    /// Two types of different shapes solve nothing, which the conversion of
    /// the argument reports.
    pub fn unify(&mut self, pattern: AstType, actual: AstType) -> Result<(), TypeError> {
        let ctx = self.seam.ctx();
        if let Some(held) = pattern.dyn_cast::<ParamType>(ctx) {
            return match &held.0 {
                ParamTypeBody::Binder {
                    binder,
                    callable_bound,
                    ..
                } => self.bind(binder, callable_bound.is_none(), actual),
                // A projection solves through its base against the same
                // projection of another base (`I.Element` against
                // `T.IteratorOwnedType.Element` solves `I =
                // T.IteratorOwnedType`), as the pin's deduction matches an
                // associated-type access structurally.
                ParamTypeBody::Assoc { base, name, args } => {
                    match actual.dyn_cast::<ParamType>(ctx).as_deref() {
                        Some(ParamType(ParamTypeBody::Assoc {
                            base: actual_base,
                            name: actual_name,
                            args: actual_args,
                        })) if name == actual_name && args.len() == actual_args.len() => {
                            self.unify(AstType(*base), AstType(*actual_base))?;
                            self.arguments(args, actual_args)
                        }
                        _ => Ok(()),
                    }
                }
                ParamTypeBody::SelfType | ParamTypeBody::Expr(_) => Ok(()),
            };
        }
        if let Some(held) = pattern.non_pointer_struct(ctx) {
            return self.applications(&held, actual);
        }
        // A pointer solves through its pointee (`Pointer[Self.T, Self.origin]`
        // against `Pointer[Int, …]` solves `T = Int`). Its provenance binds
        // with the call's origins.
        if let Some(element) = pattern.pointer_element(ctx) {
            return actual
                .pointer_element(ctx)
                .map_or(Ok(()), |actual| self.unify(element, actual));
        }
        if let Some((held, actual)) = pair::<VariantType>(ctx, pattern, actual) {
            return if held.0.len() == actual.0.len() {
                self.each(&held.0, &actual.0)
            } else {
                Ok(())
            };
        }
        if let Some((held, actual)) = pair::<FuncType>(ctx, pattern, actual) {
            return self.functions(&held, &actual);
        }
        // A raw parameter list solves through its element
        // (`KGENParamList[type]` against `KGENParamList[Int]`).
        if let Some((held, actual)) = pair::<ParamListType>(ctx, pattern, actual) {
            return self.unify(AstType(held.0), AstType(actual.0));
        }
        if let Some((held, actual)) = pair::<RefType>(ctx, pattern, actual) {
            return self.unify(AstType(held.referent), AstType(actual.referent));
        }
        if let Some((held, actual)) = pair::<PointerType>(ctx, pattern, actual) {
            return self.unify(AstType(held.element), AstType(actual.element));
        }
        if let Some((held, actual)) = pair::<RefPackType>(ctx, pattern, actual) {
            return self.each(&held.elements, &actual.elements);
        }
        Ok(())
    }

    /// Bind the type parameter `binder` to what an argument of the type
    /// `actual` deduces. `holds_values` tells one no callable contract bounds.
    fn bind(
        &mut self,
        binder: &PayloadBinder,
        holds_values: bool,
        actual: AstType,
    ) -> Result<(), TypeError> {
        let ctx = self.seam.ctx();
        // A `_` in the type the pattern meets leaves the parameter for the
        // call's arguments to deduce, as upstream's unbound parameter does.
        if actual.isa::<InferType>(ctx) {
            return Ok(());
        }
        // A generic function leaving its own parameters unbound is no runtime
        // value, so it solves no type parameter but one bounded by a callable
        // contract (`F: def(Int) -> Int`).
        if holds_values && actual.generic_func(ctx).is_some() {
            let actual = held(self.seam.ty(actual))?;
            if is_unbound_generic_function(&actual) {
                return Err(parametric_runtime_closure(&actual));
            }
        }
        // An argument binds the type it materializes to, as the pin's
        // deduction materializes a `@__nonmaterializable` struct.
        let solved = (self.deduce)(actual);
        let id = held(
            binder
                .reference()
                .map_err(|error| error.disp(ctx).to_string()),
        )?
        .id;
        let Some(existing) = self.subst.get(&id) else {
            self.subst.insert(id, held(self.seam.ty(solved))?);
            return Ok(());
        };
        let bound = held(self.seam.handle(existing))?;
        // A literal argument against an already-bound parameter
        // (`Pair[Float64](0.5, 1)`) materializes to the binding, as it does
        // against a concrete parameter type.
        if bound.is_equal_canon(ctx, solved)
            || (actual.is_numeric_literal(ctx) && actual.coerces(ctx, bound))
        {
            return Ok(());
        }
        Err(TypeError::TypeMismatch {
            expected: existing.to_string(),
            found: held(self.seam.ty(solved))?.to_string(),
            context: format!("type parameter '{}'", binder.name),
        })
    }

    /// Solve the type arguments of the application `pattern` from another of
    /// its struct (`Pair[T]` against `Pair[Int]` solves `T = Int`).
    fn applications(&mut self, pattern: &StructType, actual: AstType) -> Result<(), TypeError> {
        let ctx = self.seam.ctx();
        let applied = actual.non_pointer_struct(ctx);
        // A spread of a pack against a closed element list is a whole argument
        // list, which `ValueSolver` binds: its one slot is no element pattern.
        // Against another spread it forwards that pack, which the slot binds.
        if spread_argument(ctx, &pattern.args).is_some()
            && applied
                .as_ref()
                .is_none_or(|actual| spread_argument(ctx, &actual.args).is_none())
        {
            return Ok(());
        }
        if let Some(actual) = applied
            && pattern.symbol == actual.symbol
            && pattern.args.len() == actual.args.len()
        {
            return self.arguments(&pattern.args, &actual.args);
        }
        // `Span`'s `@implicit` constructor from a `List`: a `List[X]` argument
        // solves the element of a `Span[T, _]` parameter (`join[T](elems:
        // Span[T, _])` called with a `List[String]`), and converts as a call's
        // argument does.
        if super::is_span_struct_name(&pattern.symbol)
            && let Some(element) = pattern.args.iter().find_map(type_argument)
            && let Some(actual) = actual.list_element(ctx)
        {
            return self.unify(element, actual);
        }
        Ok(())
    }

    /// Solve a function type's arguments, result, and error from a function of
    /// the type `actual`, when its environment serves the pattern's.
    fn functions(&mut self, pattern: &FuncType, actual: &FuncType) -> Result<(), TypeError> {
        let ctx = self.seam.ctx();
        if !environment_coerces(
            ctx,
            &actual.metadata.origins.environment,
            &pattern.metadata.origins.environment,
        ) {
            return Ok(());
        }
        self.signatures(
            &SignatureTypes::of(ctx, pattern),
            &SignatureTypes::of(ctx, actual),
        )
    }

    /// Solve the types `pattern` spells for its regular arguments, its result,
    /// and its error from `actual`'s.
    pub fn signatures(
        &mut self,
        pattern: &SignatureTypes,
        actual: &SignatureTypes,
    ) -> Result<(), TypeError> {
        let ctx = self.seam.ctx();
        for (pattern, actual) in pattern.arguments.iter().zip(&actual.arguments) {
            self.unify(*pattern, *actual)?;
        }
        if let Some((pattern, actual)) = pattern.result.zip(actual.result) {
            self.unify(pattern, actual)?;
        }
        pattern.error.map_or(Ok(()), |pattern| {
            let raised = (actual.error).unwrap_or_else(|| AstType(NeverType::get(ctx).into()));
            self.unify(pattern, raised)
        })
    }

    fn arguments(
        &mut self,
        patterns: &[PayloadTyArg],
        actuals: &[PayloadTyArg],
    ) -> Result<(), TypeError> {
        patterns
            .iter()
            .zip(actuals)
            .filter_map(|(pattern, actual)| type_argument(pattern).zip(type_argument(actual)))
            .try_for_each(|(pattern, actual)| self.unify(pattern, actual))
    }

    fn each(&mut self, patterns: &[TypeHandle], actuals: &[TypeHandle]) -> Result<(), TypeError> {
        patterns
            .iter()
            .zip(actuals)
            .try_for_each(|(pattern, actual)| self.unify(AstType(*pattern), AstType(*actual)))
    }
}

/// The walk that solves value parameters, by name. The first solution of each
/// stands.
pub(in crate::checker) struct ValueSolver<'a, 'c> {
    pub seam: &'a Seam<'c>,
    pub out: &'a mut HashMap<String, ParamExpr>,
}

impl ValueSolver<'_, '_> {
    /// Bind each value parameter that is an argument of its own in `pattern`
    /// to the argument at its position in `actual` (`Array[T, length]` against
    /// `Array[Int, 3]` solves `length = 3`).
    ///
    /// Two types of different shapes solve nothing, as for [`TypeSolver`].
    pub fn solve(&mut self, pattern: AstType, actual: AstType) -> Result<(), String> {
        let ctx = self.seam.ctx();
        // `!kgen.simd` storage solves its slots as the vector it stores, but
        // only from a slot a binder spells (`!kgen.simd<width._mlir_value,
        // dtype._mlir_value>` in a body generic over them), as the pin's
        // unifier does. A concrete slot binds nothing, so
        // `SIMD(mlir_value=v._mlir_value)` over a concrete `v` infers no
        // `dtype` or `length`, and neither does a width an `Int` binder
        // converts to (`SIMD[dt, n]` over `n: Int`). A template's selection is
        // the one every instance runs; no instance solves these again.
        if let Some((pattern, actual)) = pair::<SimdType>(ctx, pattern, actual) {
            let holds_addresses = |vector: &SimdType| vector.dtype == SimdDtypeSlot::Address;
            if holds_addresses(&pattern) != holds_addresses(&actual) {
                return Ok(());
            }
            let reads = |key: ParamKey| read_binder(ctx, key).is_some();
            let dtype = matches!(actual.dtype, SimdDtypeSlot::Expr(key) if reads(key));
            let width = matches!(actual.width, SimdWidthSlot::Expr(key) if reads(key));
            return self.vectors(
                &pattern,
                dtype.then_some(&actual.dtype),
                width.then_some(&actual.width),
            );
        }
        // A literal's value binds the binder of an `IntLiteral[v]` or
        // `FloatLiteral[v]` pattern.
        for kind in [LiteralKind::Int, LiteralKind::Float] {
            if let Some((pattern, actual)) = pattern
                .literal_slot(ctx, kind)
                .zip(actual.literal_slot(ctx, kind))
            {
                return self.literals(pattern, actual);
            }
        }
        if let Some(slot) = pattern.literal_slot(ctx, LiteralKind::Float)
            && actual.is_int_literal(ctx)
        {
            if let Some(binder) = read_binder(ctx, slot)
                && let Some(value) =
                    mojito_types::types::int_literal_as_float(&self.seam.ty(actual)?)
            {
                self.bind(binder, ParamContext::shared().argument_node(value));
            }
            return Ok(());
        }
        if let Some(pattern) = pattern.simd(ctx) {
            // A `Bool` is no SIMD but converts into `Scalar[DType.bool]`, so it
            // binds `DType.bool`. A numeric literal binds the lane it
            // materializes to (`kind(3)` solves `DType.int`).
            if actual.is_bool(ctx) {
                let (dtype, width) = (
                    SimdDtypeSlot::Known(PayloadDtype(Dtype::Bool)),
                    SimdWidthSlot::Known(1),
                );
                return self.vectors(&pattern, Some(&dtype), Some(&width));
            }
            return actual.simd_slots(ctx).map_or(Ok(()), |actual| {
                self.vectors(&pattern, Some(&actual.dtype), Some(&actual.width))
            });
        }
        // An address space is an argument of its own (`Pointer[T, _,
        // address_space=a]`), and the pointees solve as types do.
        if let (Some((element, space)), Some((actual_element, actual_space))) =
            (pattern.address_parts(ctx), actual.address_parts(ctx))
            && pattern.is_pointer(ctx) == actual.is_pointer(ctx)
            && pattern.isa::<RefType>(ctx) == actual.isa::<RefType>(ctx)
            && pattern.isa::<PointerType>(ctx) == actual.isa::<PointerType>(ctx)
        {
            if let PayloadAddressSpace::Expr(key) = space
                && let Some(binder) = read_binder(ctx, key)
            {
                let space = self.address_space(&actual_space)?;
                self.bind(binder, space);
            }
            return self.solve(element, actual_element);
        }
        if let Some((pattern, applied)) = pair::<StructType>(ctx, pattern, actual) {
            return self.applications(&pattern, &applied, actual);
        }
        if let Some(reference) = pattern.dyn_cast::<RefType>(ctx) {
            return self.solve(AstType(reference.referent), actual);
        }
        Ok(())
    }

    fn applications(
        &mut self,
        pattern: &StructType,
        applied: &StructType,
        actual: AstType,
    ) -> Result<(), String> {
        let ctx = self.seam.ctx();
        // A spread of a pack that is still a parameter (`Tuple[*Self.Ts]`
        // against `Tuple[Int, Bool]`, the fieldwise constructor of a variadic
        // struct) binds the pack to the actual's whole element list, whether
        // the actual spells it element by element or as one bound pack. A pack
        // forwarded from another still-open pack solves nothing here.
        let is_tuple = pattern.symbol == LangItem::Tuple.linked();
        if let Some(pack) = spread_argument(ctx, &pattern.args)
            && spread_argument(ctx, &applied.args).is_none()
            && (pattern.symbol == applied.symbol
                || (is_tuple && actual.tuple_elements(ctx).is_some()))
        {
            if let Some(elements) = self.element_list(applied, actual, is_tuple)? {
                self.out
                    .entry(pack.trim_start_matches('*').to_string())
                    .or_insert(elements);
            }
            return Ok(());
        }
        if pattern.symbol != applied.symbol || pattern.args.len() != applied.args.len() {
            return Ok(());
        }
        for arguments in pattern.args.iter().zip(&applied.args) {
            match arguments {
                // A direct reference binds. Any other residual (`n + 1`
                // against `4`) is an equation this solver leaves alone: the
                // substituted signature compares canonically later.
                (PayloadTyArg::Val(pattern), PayloadTyArg::Val(actual)) => {
                    if let Some(binder) = read_binder(ctx, *pattern) {
                        let value = self.seam.param(*actual)?;
                        self.bind(binder, value);
                    } else {
                        self.applied(*pattern, *actual)?;
                    }
                }
                (PayloadTyArg::Ty(pattern), PayloadTyArg::Ty(actual)) => {
                    self.solve(AstType(*pattern), AstType(*actual))?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The element list `applied`, the application `actual` is, binds a pack
    /// to: its one list, or the types it spells one by one, which a `Tuple`
    /// specialized by an earlier round retains.
    fn element_list(
        &self,
        applied: &StructType,
        actual: AstType,
        is_tuple: bool,
    ) -> Result<Option<ParamExpr>, String> {
        let ctx = self.seam.ctx();
        if let [PayloadTyArg::Val(list)] = applied.args.as_slice() {
            let list = self.seam.param(*list)?;
            if list.type_list_elements().is_some() {
                return Ok(Some(list));
            }
        }
        let elements = if is_tuple {
            actual.tuple_elements(ctx)
        } else {
            applied.args.iter().map(type_argument).collect()
        };
        elements
            .map(|elements| {
                let elements: Vec<TypeHandle> = elements.into_iter().map(|ty| ty.0).collect();
                self.seam
                    .param(type_list(ctx, &elements))
                    .map(|list| ParamContext::shared().argument_node(list))
            })
            .transpose()
    }

    /// Solve the `dtype` and `length` binders of a vector's slots from an
    /// actual's; a slot given as `None` binds nothing.
    ///
    /// The width holds a `SIMDLength`, so an `Int` binder is solved from the
    /// construction that converted the actual's width, `SIMDLength(w)` against
    /// `SIMDLength(n)`, as at the pin. A known width, or a length no
    /// conversion spells (`m`, `m + 1`, an alias), solves no `Int` binder.
    fn vectors(
        &mut self,
        pattern: &SimdType,
        dtype: Option<&SimdDtypeSlot>,
        width: Option<&SimdWidthSlot>,
    ) -> Result<(), String> {
        let ctx = self.seam.ctx();
        let context = ParamContext::shared();
        if let SimdDtypeSlot::Expr(key) = pattern.dtype
            && let Some(binder) = read_binder(ctx, key)
        {
            let value = match dtype {
                Some(SimdDtypeSlot::Known(dtype)) => {
                    Some(context.value_argument(dtype_value(dtype.0)))
                }
                Some(SimdDtypeSlot::Expr(key)) => {
                    Some(context.argument_node(self.seam.param(*key)?))
                }
                Some(SimdDtypeSlot::Address) | None => None,
            };
            if let Some(value) = value {
                self.bind(binder, value);
            }
        }
        let (SimdWidthSlot::Expr(length), Some(width)) = (&pattern.width, width) else {
            return Ok(());
        };
        if let Some(binder) = read_binder(ctx, *length) {
            let value = match width {
                SimdWidthSlot::Known(count) => context.value_argument(simd_length_value(*count)),
                SimdWidthSlot::Expr(key) => context.argument_node(self.seam.param(*key)?),
            };
            self.bind(binder, value);
        } else if let SimdWidthSlot::Expr(actual) = width {
            self.applied(*length, *actual)?;
        }
        Ok(())
    }

    fn literals(&mut self, pattern: ParamKey, actual: ParamKey) -> Result<(), String> {
        let Some(binder) = read_binder(self.seam.ctx(), pattern) else {
            return self.applied(pattern, actual);
        };
        if let Some(value) = TyArg::Val(self.seam.param(actual)?).value_expr() {
            self.bind(binder, value);
        }
        Ok(())
    }

    /// Solve the arguments of one function's application from another's
    /// ([`solve_applied_args`]), when neither is a constant.
    fn applied(&mut self, pattern: ParamKey, actual: ParamKey) -> Result<(), String> {
        let constant = |key: ParamKey| key.get(self.seam.ctx()).node.as_constant().is_some();
        if constant(pattern) || constant(actual) {
            return Ok(());
        }
        let (pattern, actual) = (self.seam.param(pattern)?, self.seam.param(actual)?);
        solve_applied_args(self.seam, &pattern, &actual, self.out)
    }

    fn address_space(&self, space: &PayloadAddressSpace) -> Result<ParamExpr, String> {
        let context = ParamContext::shared();
        Ok(match space {
            PayloadAddressSpace::Known(space) => {
                context.value_argument(address_space_value(*space))
            }
            PayloadAddressSpace::Expr(key) => context.argument_node(self.seam.param(*key)?),
        })
    }

    fn bind(&mut self, binder: &PayloadBinder, value: ParamExpr) {
        self.out.entry(binder.name.clone()).or_insert(value);
    }
}

impl Checker<'_> {
    /// Bind the type parameters `pattern` names to what an argument of the
    /// type `actual` solves them to ([`TypeSolver::unify`]), each to the type
    /// the argument materializes to.
    pub(in crate::checker) fn unify(
        &self,
        pattern: &Ty,
        actual: &Ty,
        subst: &mut TySubst,
    ) -> Result<(), TypeError> {
        let (pattern, actual) = (
            held(self.seam.handle(pattern))?,
            held(self.seam.handle(actual))?,
        );
        TypeSolver {
            seam: &self.seam,
            subst,
            deduce: &|actual| self.deduced_type(actual),
        }
        .unify(pattern, actual)
    }
}

/// [`ValueSolver::solve`] of two `Ty`s. A type no dialect has, an overload
/// set, solves nothing.
pub(in crate::checker) fn solve_value_args(
    seam: &Seam<'_>,
    pattern: &Ty,
    actual: &Ty,
    out: &mut HashMap<String, ParamExpr>,
) {
    if let (Ok(pattern), Ok(actual)) = (seam.handle(pattern), seam.handle(actual)) {
        // Every part of a type the dialects have has its `Ty`.
        let _ = ValueSolver { seam, out }.solve(pattern, actual);
    }
}

/// `result`, with what [`Seam`] refused reported as the check's own fault: a
/// type that reaches a solve is one a value has.
pub(in crate::checker) fn held<T>(result: Result<T, String>) -> Result<T, TypeError> {
    result.map_err(TypeError::InvariantViolation)
}

/// Whether `binder` is the one a declaration identifies as `id`.
pub(in crate::checker) fn is_declared_by(binder: &PayloadBinder, id: &ParamId) -> bool {
    *binder.owner == *id.owner && binder.slot == id.slot as u64
}

/// The two types as a `T` each, when both are.
fn pair<T: pliron::r#type::Type + Clone>(
    ctx: &Context,
    left: AstType,
    right: AstType,
) -> Option<(T, T)> {
    left.dyn_cast::<T>(ctx)
        .zip(right.dyn_cast::<T>(ctx))
        .map(|(left, right)| (left.clone(), right.clone()))
}

const fn type_argument(argument: &PayloadTyArg) -> Option<AstType> {
    match argument {
        PayloadTyArg::Ty(ty) => Some(AstType(*ty)),
        PayloadTyArg::Val(_) | PayloadTyArg::Origin { .. } => None,
    }
}

/// The name of the pack `args` spreads as its one argument (`*Ts`).
fn spread_argument(ctx: &Context, args: &[PayloadTyArg]) -> Option<String> {
    let [PayloadTyArg::Ty(pack)] = args else {
        return None;
    };
    AstType(*pack).pack_binder(ctx).map(|binder| binder.name)
}
