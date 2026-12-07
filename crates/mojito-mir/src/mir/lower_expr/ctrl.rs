//! Control-flow expressions: short-circuit/ternary/compare chains,
//! collection plans, and comprehensions.

use super::expr::OperatorDispatch;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use crate::mir::call_results::OperandBinding;
use mojito_checked::checked::{
    CheckedCallArgumentSource, CheckedCompareLink, CheckedComprehensionClause, CheckedConstruction,
    CheckedExpr, CheckedOp, DictLiteral, ImplicitOp,
};
use mojito_types::origin::Mutability;

/// The construction the checker selected for display or comprehension
/// `node`. Collection syntax is deliberately absent from this decision:
/// lowering consumes the nominal plan just like any other resolved call.
pub(super) struct CollectionPlan<'n> {
    pub(super) target: &'n Ty,
    /// The exact lowered `__init__` the construction calls.
    pub(super) constructor: Option<&'n str>,
    /// The literal keyword `constructor` is called with, bound to `None`.
    pub(super) marker: Option<&'n str>,
    /// A comprehension's insertion method.
    pub(super) insert: Option<&'n str>,
}

/// Return the collection construction the checker selected for display or
/// comprehension `node`.
pub(super) fn collection_plan(node: &CheckedExpr) -> Option<CollectionPlan<'_>> {
    match construction(node)? {
        CheckedConstruction::Collection(collection) => Some(CollectionPlan {
            target: &collection.target,
            constructor: collection.constructor.as_deref(),
            marker: collection.marker.as_deref(),
            insert: collection.insert.as_deref(),
        }),
        _ => None,
    }
}

/// Return the literal constructors the checker selected for dictionary
/// display `node`, when it is upstream's `__dict_literal__` construction.
pub(super) fn dict_literal_plan(node: &CheckedExpr) -> Option<&DictLiteral> {
    match construction(node)? {
        CheckedConstruction::Collection(collection) => collection.literal.as_deref(),
        _ => None,
    }
}

/// Return the fixed-size array literal constructor the checker selected for
/// list display `node`: the concrete target type and the exact lowered
/// `__init__` overload symbol of the variadic literal constructor.
pub(super) fn array_literal_plan(node: &CheckedExpr) -> Option<(Ty, String)> {
    match construction(node)? {
        CheckedConstruction::ArrayLiteral {
            target,
            constructor,
        } => Some((target.clone(), constructor.clone())),
        _ => None,
    }
}

impl<'a> Flatten<'a> {
    /// The `Bool` of scalar `value` (a numeric scalar, a numeric literal, a
    /// `Bool`): its `scalar.cast`, the folded body of the
    /// `@always_inline("builtin")` `__bool__` upstream calls.
    pub(in crate::mir) fn scalar_truth(&mut self, span: SourceSpan, value: Reg) -> Reg {
        let dest = self.fresh_typed(span, None, Ty::bool());
        self.emit(MirInstr::ScalarCast {
            dest,
            value,
            target: ScalarConversion::Bool,
        });
        dest
    }

    /// The truth of `value`, the receiver [`Self::truthiness_operand`]
    /// lowered for the truthiness test of `operand`: its `x.__bool__()`
    /// call `truthiness`, as upstream's IR generation emits for every
    /// truthiness test, raising what that `__bool__` raises, or a scalar's
    /// [`Self::scalar_truth`].
    pub(in crate::mir) fn truthiness_test(
        &mut self,
        operand: Node<'a>,
        truthiness: Option<&'a mojito_checked::checked::CheckedTruthinessCall>,
        value: Reg,
    ) -> Reg {
        let span = operand.location();
        let Some(truthiness) = truthiness else {
            if operand
                .ty()
                .is_some_and(|ty| !ScalarConversion::Bool.casts_from(&ty))
            {
                return self.unsupported_value(
                    span,
                    "a truthiness test of a non-scalar operand recorded no `__bool__` call",
                );
            }
            return self.scalar_truth(span, value);
        };
        let call = &truthiness.call;
        let dest = self.fresh_typed(span.clone(), None, Ty::bool());
        let mut raises = self.raises(call.raises.clone(), span.clone());
        self.convert_raised(
            raises.as_mut(),
            truthiness.raise_conversion.as_deref().cloned(),
            span,
        );
        self.emit_call(MirInstr::MethodCall {
            dest,
            recv: value,
            method: "__bool__".to_string(),
            resolved: Some(SymbolRef::new(call.target.clone())),
            raises: raises.clone(),
            reference_result: None,
            result_adapter: None,
            args: Vec::new(),
            recv_writes: matches!(
                call.receiver_convention,
                Some(
                    mojito_ast::ast::ArgConvention::Mut
                        | mojito_ast::ast::ArgConvention::Ref
                        | mojito_ast::ast::ArgConvention::Var
                        | mojito_ast::ast::ArgConvention::Deinit
                )
            ),
            receiver_convention: call.receiver_convention,
            capture_accesses: Vec::new(),
            param_arg_regs: Vec::new(),
            param_decls: call.param_decls.clone(),
            instantiated_args: if call.param_decls.is_empty() {
                Vec::new()
            } else {
                truthiness.instantiated_args.clone()
            },
            spread: None,
            refined_bound: call
                .refined_bound
                .clone()
                .map(crate::mir::MirRefinedBound::boxed),
        });
        self.error_region(raises);
        dest
    }

    /// Lower `a and b` / `a or b` as upstream's `hlcf.if` on `a`'s truth:
    /// for `and` the then arm evaluates and yields `b` and the else arm
    /// yields `a`; `or` swaps the arms. The right operand is evaluated only
    /// when needed, which matters for observable side effects and for
    /// ownership, where a moved operand on the not-taken side must not
    /// count as moved. A truthiness test of the left operand is its
    /// `a.__bool__()`: when the result is `Bool` that test is what its arm
    /// yields, and the right arm converts `b` likewise.
    /// Otherwise the arm yields `a`'s own value: a scalar's directly, and
    /// any other's from the slot it is held in for its `__bool__` to read
    /// ([`Self::hold_tested_operand`]), moved out in its arm, or into a
    /// result slot when the result is not register-passable.
    pub(in crate::mir) fn short_circuit(
        &mut self,
        node: Node<'a>,
        op: InfixOp,
        a: Node<'a>,
        b: Node<'a>,
    ) -> Reg {
        let (truthiness, tested) = a
            .truthiness()
            .map_or((None, a), |(call, tested)| (call, tested));
        let value_result = (a.truthiness().is_some() || converts_left_operand(tested))
            && !node.ty().is_some_and(|ty| ty.is_bool());
        if value_result && !node.register_passable_result() {
            return self.short_circuit_into_slot(node, op, (tested, truthiness), b);
        }
        let (cond, lhs) = if value_result {
            let ra = self.tested_operand(tested);
            let ty = self
                .f
                .reg_types
                .get(&ra.0)
                .cloned()
                .or_else(|| tested_source(tested).ty());
            if ty
                .as_ref()
                .is_some_and(|ty| ScalarConversion::Bool.casts_from(ty))
            {
                let cond = self.scalar_truth(a.location(), ra);
                let lhs = self.region(|this| MirTerm::Yield(vec![this.convert_tested(tested, ra)]));
                (cond, lhs)
            } else {
                let (held, cond) = self.hold_tested_operand((tested, truthiness), ra, ty.as_ref());
                let lhs = self.region(|this| {
                    let moved = this.move_out_held(tested, held, ty);
                    MirTerm::Yield(vec![this.convert_tested(tested, moved)])
                });
                (cond, lhs)
            }
        } else {
            let ra = self.condition_value(a);
            (ra, self.region(|_| MirTerm::Yield(vec![ra])))
        };
        let rhs = self.region(|this| MirTerm::Yield(vec![this.condition_value(b)]));
        let (then, orelse) = short_circuit_arms(op, lhs, rhs);
        let d = self.fresh(node.location(), None);
        self.emit(MirInstr::If {
            results: vec![d],
            cond,
            then: Box::new(then),
            elifs: Vec::new(),
            else_args: Vec::new(),
            orelse: Box::new(orelse),
        });
        d
    }

    /// Lower a ternary `then_e if cond else else_e` as upstream's `hlcf.if`
    /// on `cond`, or its `hlcf.comptime.if` when the checker found `cond` a
    /// parameter value, so the elaborator keeps the live arm alone. A result
    /// the checker proved register-passable is yielded by the arms as the
    /// op's value; any other is moved by each arm into a result slot
    /// ([`Self::conditional_into_slot`]), which a consumer with a
    /// destination receives as a forward.
    pub(in crate::mir) fn ternary(
        &mut self,
        node: Node<'a>,
        cond: Node<'a>,
        then_e: Node<'a>,
        else_e: Node<'a>,
    ) -> Reg {
        let sp = node.location();
        if node.register_passable_result() {
            let test = self.arm_test(node, cond);
            let then = self.region(|this| test.yield_values(vec![this.expr(then_e)]));
            let orelse = self.region(|this| test.yield_values(vec![this.expr(else_e)]));
            let d = self.fresh(sp, None);
            self.emit(test.op(vec![d], then, orelse));
            return d;
        }
        let result = self.conditional_into_slot(node, cond, then_e, else_e);
        let d = self.fresh(sp, None);
        self.emit(MirInstr::UseVar {
            dest: d,
            var: result,
            mode: UseMode::Forward,
            constructor: None,
        });
        d
    }

    /// Lower ternary `node` whose result is not proven register-passable
    /// into a result slot each arm moves its value into, as upstream moves
    /// an arm's value into its destination buffer: a `^` arm by its own
    /// move, and any other (a temporary, or a place arm's copy) by a move
    /// out of the temporary that holds it. Returns the slot.
    pub(in crate::mir) fn conditional_into_slot(
        &mut self,
        node: Node<'a>,
        cond: Node<'a>,
        then_e: Node<'a>,
        else_e: Node<'a>,
    ) -> VarId {
        let test = self.arm_test(node, cond);
        let result = self.fresh_var();
        let arm = |this: &mut Self, value: Node<'a>| {
            this.region(|this| {
                let src = this.expr(value);
                let src = if value.transfer_operand().is_some() {
                    src
                } else {
                    this.move_out_of_temporary(value, src)
                };
                this.emit(MirInstr::DefVar {
                    var: result,
                    src,
                    binding_ty: None,
                    in_place: false,
                });
                let loans = this.aggregate_borrows(value);
                this.establish_storage_loans(value, result, loans);
                test.yield_values(Vec::new())
            })
        };
        let then = arm(self, then_e);
        let orelse = arm(self, else_e);
        self.emit(test.op(Vec::new(), then, orelse));
        result
    }

    /// How conditional expression `node` tests `cond`: by the parameter
    /// condition the elaborator decides, or by its run-time `Bool`.
    fn arm_test(&mut self, node: Node<'a>, cond: Node<'a>) -> ArmTest {
        match node.op() {
            CheckedOp::IfExpr {
                comptime: Some(value),
                ..
            } => ArmTest::Comptime(self.comptime_condition(Some(value))),
            _ => ArmTest::Run(self.condition_value(cond)),
        }
    }

    /// Lower `a and b` / `a or b` whose result is `a`'s type and not
    /// register-passable, as upstream emits a memory-only result: `a` is
    /// held for its `a.__bool__()` test ([`Self::hold_tested_operand`]), and
    /// each arm moves its operand into the result slot, which the consumer
    /// receives as a forward.
    fn short_circuit_into_slot(
        &mut self,
        node: Node<'a>,
        op: InfixOp,
        (a, truthiness): (
            Node<'a>,
            Option<&'a mojito_checked::checked::CheckedTruthinessCall>,
        ),
        b: Node<'a>,
    ) -> Reg {
        let ra = self.tested_operand(a);
        let ty = self
            .f
            .reg_types
            .get(&ra.0)
            .cloned()
            .or_else(|| tested_source(a).ty());
        let (held, cond) = self.hold_tested_operand((a, truthiness), ra, ty.as_ref());
        let result = self.fresh_var();
        // Each arm moves its operand into the result slot and puts that
        // operand's loans on it, as upstream keeps the storage the result
        // type's origins name live.
        let define = |this: &mut Self, operand: Node<'a>, src| {
            this.emit(MirInstr::DefVar {
                var: result,
                src,
                binding_ty: None,
                in_place: false,
            });
            let loans = this.aggregate_borrows(operand.converted());
            this.establish_storage_loans(operand.converted(), result, loans);
            MirTerm::Yield(Vec::new())
        };
        let rhs = self.region(|this| {
            let src = this.expr(b);
            let src = if b.transfer_operand().is_some() {
                src
            } else {
                this.move_out_of_temporary(b, src)
            };
            define(this, b, src)
        });
        let lhs = self.region(|this| {
            let moved = this.move_out_held(a, held, ty);
            let converted = this.convert_tested(a, moved);
            define(this, a, converted)
        });
        let (then, orelse) = short_circuit_arms(op, lhs, rhs);
        self.emit(MirInstr::If {
            results: Vec::new(),
            cond,
            then: Box::new(then),
            elifs: Vec::new(),
            else_args: Vec::new(),
            orelse: Box::new(orelse),
        });
        let d = self.fresh(node.location(), None);
        self.emit(MirInstr::UseVar {
            dest: d,
            var: result,
            mode: UseMode::Forward,
            constructor: None,
        });
        d
    }

    /// The value `a and b` / `a or b` tests: `a` at its own type, as
    /// upstream's `emitAndOr` tests the left operand before converting it
    /// to the result's type ([`Self::convert_tested`]).
    fn tested_operand(&mut self, a: Node<'a>) -> Reg {
        if !converts_left_operand(a) {
            return self.expr(a);
        }
        let source = tested_source(a);
        let value = self.expr_with_adjustments(source);
        if let Some(ty) = source.ty() {
            self.f.reg_types.entry(value.0).or_insert(ty);
        }
        value
    }

    /// `value`, the tested left operand `a`, converted to the result's
    /// type in its arm: by its literal's materialization or its recorded
    /// implicit conversion.
    fn convert_tested(&mut self, a: Node<'a>, value: Reg) -> Reg {
        if let Some((target, _)) = a.literal_materialization() {
            return self.materialize_literal(value, target, a.location());
        }
        let converted = a.converted();
        let value = match converted.implicit() {
            Some((ImplicitOp::Construct(conversion), source)) => match &conversion.source_literal {
                Some(parameter) => self.materialize_literal(value, parameter, source.location()),
                None => value,
            },
            _ => value,
        };
        self.apply_conversion(converted, value, None, None)
    }

    /// Hold `value`, the owned value of `a`'s operand of type `ty`, in a
    /// slot of its own and read it there for its `a.__bool__()` test, as
    /// upstream decays a non-trivial left operand of `and`/`or` to memory
    /// so the test borrows it: a type the check did not prove
    /// register-passable is passed as the slot's immutable address, the
    /// receiver of its `__bool__`. Returns the slot and the test's `Bool`.
    fn hold_tested_operand(
        &mut self,
        (a, truthiness): (
            Node<'a>,
            Option<&'a mojito_checked::checked::CheckedTruthinessCall>,
        ),
        value: Reg,
        ty: Option<&Ty>,
    ) -> (VarId, Reg) {
        let held = self.fresh_var();
        if let Some(ty) = ty {
            self.var_types.insert(held, ty.clone());
        }
        self.emit(MirInstr::DefVar {
            var: held,
            src: value,
            binding_ty: ty.cloned(),
            in_place: false,
        });
        let read = self.fresh_typed(
            a.location(),
            Some(held),
            ty.cloned().unwrap_or_else(Ty::error),
        );
        let place = MirPlace::root(held, ty.cloned());
        self.emit(MirInstr::LoadPlace {
            dest: read,
            place: place.clone(),
        });
        let read = if a.reads_by_value() {
            read
        } else {
            self.address_lowered_operand(
                a.location(),
                (read, Some(place)),
                mojito_types::origin::Mutability::Immutable,
            )
            .0
        };
        (
            held,
            self.truthiness_test(tested_source(a), truthiness, read),
        )
    }

    /// Move `a`'s value out of `held`, the slot holding it, of type `ty`.
    fn move_out_held(&mut self, a: Node<'a>, held: VarId, ty: Option<Ty>) -> Reg {
        let moved = self.fresh_typed(a.location(), Some(held), ty.unwrap_or_else(Ty::error));
        self.emit(MirInstr::UseVar {
            dest: moved,
            var: held,
            mode: UseMode::Move,
            constructor: None,
        });
        moved
    }

    /// Hold `src`, the owned temporary `value` evaluated to, in a slot of
    /// its own and move it out, which runs its move constructor.
    fn move_out_of_temporary(&mut self, value: Node<'a>, src: Reg) -> Reg {
        let ty = self.f.reg_types.get(&src.0).cloned().or_else(|| value.ty());
        let slot = self.fresh_var();
        if let Some(ty) = ty.clone() {
            self.var_types.insert(slot, ty);
        }
        self.emit(MirInstr::DefVar {
            var: slot,
            src,
            binding_ty: ty.clone(),
            in_place: false,
        });
        let moved = self.fresh_typed(value.location(), Some(slot), ty.unwrap_or_else(Ty::error));
        self.emit(MirInstr::UseVar {
            dest: moved,
            var: slot,
            mode: UseMode::Move,
            constructor: None,
        });
        moved
    }

    /// Lower chained comparison `chain`, `a op1 b op2 c …`, to a `Bool`, as
    /// upstream's nested `hlcf.if`s: each link after the first is evaluated
    /// in the then arm of an `if` on the previous comparison, whose else arm
    /// yields that comparison, so a false link short-circuits the rest.
    /// Each operand is evaluated **once**, left to right. Each link is the
    /// call of the dunder the checker recorded for it, reading its operands
    /// in place at its own setup, as a lone operator does. Right after the
    /// first link, before its `if`, the first middle operand becomes an
    /// owned temporary for the second link (a place is copied, a temporary
    /// or `^` is moved), which dies after that link or on the first link's
    /// false arm. A later middle is read in place by both of its links; a
    /// temporary there is held in a slot likewise. An operand a link's
    /// `mut` or `ref` parameter or receiver binds is lent by its place's
    /// mutable address, as any call lends it, and a middle a link lent is
    /// read again from its place by the next link, after the write. `links`
    /// are the dunders the op's links call ([`CheckedOp::Compare`]).
    pub(in crate::mir) fn compare_chain(
        &mut self,
        chain: Node<'a>,
        links: &[CheckedCompareLink],
        first: Node<'a>,
        rest: &[(InfixOp, Node<'a>)],
    ) -> Reg {
        self.chain_link(chain, links, first, rest, 0, None)
    }

    /// Install the caller-side loans a callee's transfer effects imply at
    /// this call. The checker recorded the substituted sources per
    /// occurrence; the destination actual's root var receives the merged
    /// `EstablishLoans`, so ownership analysis sees mutation conflicts and
    /// the drops pass keeps the loan roots alive while the carrier lives.
    pub(in crate::mir) fn install_call_transfers(
        &mut self,
        call: Node<'a>,
        recv_place: Option<&MirPlace>,
        arg_places: &[Option<MirPlace>],
    ) {
        fn flatten(
            origin: &mojito_types::origin::Origin,
            out: &mut Vec<mojito_types::origin::OriginPlace>,
        ) {
            match origin {
                mojito_types::origin::Origin::Place(place) => out.push(place.clone()),
                mojito_types::origin::Origin::Union(origins) => {
                    for origin in origins {
                        flatten(origin, out);
                    }
                }
                mojito_types::origin::Origin::MutCast(inner, _) => flatten(inner, out),
                _ => {}
            }
        }

        for transfer in &call.checked.call_transfers {
            let dest_root = match transfer.dest {
                mojito_checked::checked::CheckedTransferDest::Receiver => {
                    recv_place.map(|place| place.root)
                }
                mojito_checked::checked::CheckedTransferDest::Argument(index) => arg_places
                    .get(index)
                    .and_then(|place| place.as_ref())
                    .map(|place| place.root),
                // A captured owner resolves only in the frame that owns the
                // storage; elsewhere the verbatim-propagated effect covers it.
                mojito_checked::checked::CheckedTransferDest::Owner(owner) => {
                    self.owner_vars.get(&owner).copied()
                }
            };
            let Some(dest_root) = dest_root else {
                continue;
            };
            // A destination rooted at one of THIS function's parameters is
            // covered transitively: the enclosing callable's derived effect
            // installs the loan at ITS caller, where the storage actually
            // lives. Installing here would also read source vars the callee
            // may already have moved.
            if (dest_root as usize) < self.f.n_params {
                continue;
            }
            let mut places = Vec::new();
            for origin in &transfer.sources {
                flatten(origin, &mut places);
            }
            // Merge with the destination DOMAIN's existing loans: a second
            // transfer (a loop iteration, another append) extends that
            // generation's loan set rather than replacing it, while sibling
            // interior domains keep independent generations.
            let dest_interior = (!transfer.dest_path.is_empty()).then(|| MirInteriorOrigin {
                root: dest_root,
                path: transfer.dest_path.clone(),
            });
            let mut loans = match &dest_interior {
                Some(domain) => self
                    .transfer_domain_loans
                    .get(&(dest_root, domain.path.clone()))
                    .cloned()
                    .unwrap_or_default(),
                None => self
                    .aggregate_loans
                    .get(&dest_root)
                    .cloned()
                    .unwrap_or_default(),
            };
            let before = loans.len();
            for origin in places {
                let Some(canonical) = self.mir_interior_origin(&origin, None) else {
                    continue;
                };
                if loans.iter().any(|loan| {
                    loan.place.root == canonical.root
                        && loan.interior.as_ref().map(|interior| &interior.path)
                            == Some(&canonical.path)
                }) || loans
                    .iter()
                    .any(|loan| loan.place.root == canonical.root && loan.interior.is_none())
                {
                    continue;
                }
                let place =
                    MirPlace::root(canonical.root, self.var_types.get(&canonical.root).cloned());
                let interior = canonical
                    .path
                    .iter()
                    .any(|segment| {
                        matches!(
                            segment,
                            mojito_types::origin::OriginSeg::Interior(_)
                                | mojito_types::origin::OriginSeg::Subtree
                        )
                    })
                    .then_some(canonical);
                loans.push(MirLoan {
                    place,
                    mutable: transfer.mutable,
                    interior,
                    shared: false,
                    setup: false,
                });
            }
            if loans.is_empty() || loans.len() == before {
                continue;
            }
            let marker = self.fresh_typed(call.location(), Some(dest_root), Ty::none());
            match &dest_interior {
                Some(domain) => {
                    self.transfer_domain_loans
                        .insert((dest_root, domain.path.clone()), loans.clone());
                }
                None => {
                    self.aggregate_loans.insert(dest_root, loans.clone());
                }
            }
            self.emit(MirInstr::EstablishLoans {
                reference: dest_root,
                loans,
                marker,
                dest_interior,
            });
        }
    }

    /// Construct an empty nominal collection by `constructor`, the empty
    /// `__init__` its check selected, and bind it to a synthetic slot so
    /// each checked mutating insertion can use the ordinary method-call ABI.
    pub(in crate::mir) fn begin_nominal_collection(
        &mut self,
        expression: Node<'a>,
        target: &Ty,
        constructor: &str,
    ) -> VarId {
        let empty = self.constructor_call(
            expression,
            constructor,
            target.clone(),
            Vec::new(),
            Vec::new(),
        );
        let collection = self.fresh_var();
        self.var_types.insert(collection, target.clone());
        self.emit(MirInstr::DefVar {
            var: collection,
            src: empty,
            binding_ty: Some(target.clone()),
            in_place: false,
        });
        collection
    }

    /// Execute one checked append/add/setitem operation on a synthetic nominal
    /// collection slot, whose `mut self` receiver is the slot's address, as
    /// upstream's call passes it.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "the callee needs the Vec; `&[Reg]` would add an allocation"
    )]
    pub(in crate::mir) fn insert_nominal_collection(
        &mut self,
        expression: Node<'a>,
        collection: VarId,
        target: &Ty,
        resolved: &str,
        args: Vec<Reg>,
    ) {
        let method = mojito_symbol::symbol::split_method_symbol(resolved)
            .map_or(resolved, |(_, method)| method)
            .to_string();
        let recv_place = MirPlace::root(collection, Some(target.clone()));
        let recv = self.place_address(
            expression.location(),
            &recv_place,
            mojito_types::origin::Mutability::Mutable,
        );
        let dest = self.fresh_typed(expression.location(), None, Ty::none());
        self.emit(MirInstr::MethodCall {
            dest,
            recv,
            method,
            resolved: Some(SymbolRef::new(resolved.to_string())),
            raises: None,
            reference_result: None,
            result_adapter: None,
            args,
            recv_writes: true,
            receiver_convention: Some(mojito_ast::ast::ArgConvention::Mut),
            capture_accesses: Vec::new(),
            param_arg_regs: Vec::new(),
            param_decls: Vec::new(),
            instantiated_args: Vec::new(),
            spread: None,
            refined_bound: None,
        });
    }

    pub(in crate::mir) fn finish_nominal_collection(
        &mut self,
        expression: Node<'a>,
        collection: VarId,
        target: &Ty,
    ) -> Reg {
        let result = self.fresh_typed(expression.location(), Some(collection), target.clone());
        self.emit(MirInstr::UseVar {
            dest: result,
            var: collection,
            mode: UseMode::Move,
            constructor: None,
        });
        result
    }

    /// Lower comprehension clauses directly into MIR control flow. This is the
    /// same left-to-right nesting as an explicit series of `for`/`if` blocks;
    /// the final leaf performs the collection family's insertion protocol.
    pub(in crate::mir) fn comprehension_clauses(
        &mut self,
        plan: &ComprehensionPlan<'_, 'a>,
        index: usize,
    ) {
        if index == plan.clauses.len() {
            // A dictionary comprehension evaluates each entry's key, then its
            // value, as Mojo does. List/set leaves evaluate one item.
            let key = plan.key.map(|expression| self.expr(expression));
            let value_reg = self.expr(plan.value);
            let mut arguments = Vec::with_capacity(1 + usize::from(key.is_some()));
            if let Some(key) = key {
                arguments.push(key);
            }
            arguments.push(value_reg);
            self.insert_nominal_collection(
                plan.value,
                plan.collection,
                plan.target,
                plan.insert,
                arguments,
            );
            return;
        }

        match &plan.clauses[index] {
            CheckedComprehensionClause::If(condition) => {
                let condition = self.condition_value(plan.operand(*condition));
                let then = self.region(|this| {
                    this.comprehension_clauses(plan, index + 1);
                    MirTerm::Yield(Vec::new())
                });
                self.emit(MirInstr::If {
                    results: Vec::new(),
                    cond: condition,
                    then: Box::new(then),
                    elifs: Vec::new(),
                    else_args: Vec::new(),
                    orelse: Box::new(MirBlock {
                        instrs: Vec::new(),
                        term: MirTerm::Yield(Vec::new()),
                    }),
                });
            }
            CheckedComprehensionClause::For {
                var,
                iter,
                unpack,
                protocol,
                ..
            } => {
                let iter = plan.operand(*iter);
                let iterator_name = format!("$compiter{}", self.vars.len());
                let iterator = self.var(&iterator_name);
                let iterator_ty = iter.ty();
                let Some(protocol) = protocol.as_deref() else {
                    self.emit(MirInstr::Unsupported(
                        "a comprehension clause without its checked iteration protocol reached MIR"
                            .to_string(),
                    ));
                    return;
                };
                if let Some(origin) = &protocol.borrowed_origin {
                    let place = self.place(iter);
                    let value_ty = iterator_ty
                        .or_else(|| place.ty.clone())
                        .expect("checked borrowed comprehension iterable has a type");
                    self.borrow_iteration_source(
                        iterator,
                        iter.location(),
                        place,
                        value_ty,
                        origin,
                        false,
                    );
                } else {
                    if let Some(ty) = iterator_ty.clone() {
                        self.var_types.insert(iterator, ty);
                    }
                    let iterator_value = self.expr(iter);
                    self.emit(MirInstr::DefVar {
                        var: iterator,
                        src: iterator_value,
                        binding_ty: iterator_ty,
                        in_place: false,
                    });
                }
                // The same source/iterator-object slot split as the
                // statement path: the iterator is a value of its own type in
                // its own slot, so the `__iter__` call cannot clobber the
                // storage (or the reference handle) a borrowing iterator
                // still refers to, and an owned one empties the source.
                let borrowed = protocol.borrowed_origin.is_some();
                let iterator_object = self.var(&format!("$compiterobj{}", self.vars.len()));
                self.var_types
                    .insert(iterator_object, protocol.iterator_ty.clone());
                self.normalize_iterator(iterator, iterator_object, protocol);

                let binding_index = plan.clauses[..index]
                    .iter()
                    .filter(|clause| matches!(clause, CheckedComprehensionClause::For { .. }))
                    .count();
                let binding = plan
                    .bindings
                    .get(binding_index)
                    .expect("checked comprehension binder metadata");
                // `emitForStmt` after `LowerSemanticCF`: a raising `__next__`
                // in a `try` whose handler breaks, or `__has_next__`, an `if`
                // that breaks when it fails, and `__next__`; then the body
                // and `continue`.
                let label = Some(self.loop_label());
                let body = self.region(|this| {
                    let binding_var = this.var(&format!("$comp{}${}", var, binding.owner.0));
                    // Retain the raw `__next__` result in a compiler-owned slot, then
                    // adapt it to the comprehension target with the same checked
                    // matrix the statement path uses via `BindIteration`.
                    let raw_var = this.var(&format!("$compyield{}${}", var, binding.owner.0));
                    this.var_types
                        .insert(raw_var, binding.plan.yielded_ty.clone());
                    let raw = (raw_var, &binding.plan.yielded_ty);
                    this.raising_next_try(
                        iterator_object,
                        raw,
                        &protocol.next,
                        &protocol.exhaustion,
                        label,
                    );
                    this.bind_iteration_result(
                        &binding.plan,
                        raw_var,
                        binding_var,
                        iterator_object,
                        binding.owner,
                    );
                    // A destructuring target distributes the binder to its
                    // leaves, as the statement `target = binder` would.
                    if let Some(unpack) = unpack {
                        let places = unpack
                            .target
                            .expressions()
                            .into_iter()
                            .map(|id| plan.operand(id))
                            .collect::<Vec<_>>();
                        let value = plan.operand(unpack.value);
                        this.with_statement_loans(|this| {
                            this.lower_destructure(
                                &unpack.target,
                                &unpack.elements,
                                &places,
                                value,
                            );
                        });
                    }
                    this.comprehension_clauses(plan, index + 1);
                    MirTerm::Continue {
                        label,
                        values: Vec::new(),
                    }
                });
                self.emit(MirInstr::Loop {
                    label,
                    operands: Vec::new(),
                    args: Vec::new(),
                    results: Vec::new(),
                    body: Box::new(body),
                });
                if !borrowed
                    && protocol.source_retained
                    && protocol.mode == mojito_checked::checked::IterationMode::Borrowed
                {
                    // An owned temporary source is used only by `GetIter` before
                    // the loop, so when the iterator may refer to its storage a
                    // liveness anchor at the exit keeps it live through the loop,
                    // and elaboration destroys it exactly once, after the loop. A source
                    // the iterator cannot refer to dies right after `GetIter`. A
                    // borrowed source is kept live by its loan and owned (dropped)
                    // by its enclosing scope. Mirrors the statement loop's exit
                    // anchor.
                    self.emit(MirInstr::KeepAlive { var: iterator });
                }
            }
        }
    }

    pub(in crate::mir) fn comprehension(
        &mut self,
        node: Node<'a>,
        clauses: &[CheckedComprehensionClause],
        key: Option<Node<'a>>,
        value: Node<'a>,
    ) -> Reg {
        let Some(CollectionPlan {
            target,
            constructor: Some(constructor),
            insert: Some(insert),
            ..
        }) = collection_plan(node.checked)
        else {
            return self.unsupported_value(
                node.location(),
                "a comprehension without its checked construction reached MIR",
            );
        };
        let collection = self.begin_nominal_collection(node, target, constructor);
        let plan = ComprehensionPlan {
            collection,
            target,
            insert,
            key,
            value,
            clauses,
            node,
            bindings: &node.checked.comprehension_bindings,
        };
        self.comprehension_clauses(&plan, 0);
        self.finish_nominal_collection(node, collection, target)
    }

    /// Lower `build` as a region of its own: one block, ended by the
    /// terminator `build` returns, sharing this frame's registers and slots.
    /// An enclosing operand's pending setup read is set aside while it
    /// builds, so a read never starts inside the region. A temporary an
    /// argument of the region makes dies in the region, as upstream's does:
    /// its anchor's `lifetime.keep_alive` ends the region's block.
    fn region(&mut self, build: impl FnOnce(&mut Self) -> MirTerm) -> MirBlock {
        let outer = std::mem::take(&mut self.f.body);
        let reference = self.setup_reference.take();
        let anchors = std::mem::take(&mut self.pending_argument_anchors);
        let setups = self.call_setups.len();
        let term = build(self);
        debug_assert_eq!(self.call_setups.len(), setups);
        self.flush_argument_anchors();
        self.pending_argument_anchors = anchors;
        self.f.body.term = term;
        self.setup_reference = reference;
        std::mem::replace(&mut self.f.body, outer)
    }

    /// A fresh label for a loop of this function, unique beside HIR's.
    const fn loop_label(&mut self) -> LoopLabel {
        self.next_label += 1;
        LoopLabel(self.next_label - 1)
    }

    /// A comprehension loop's step over a typed-raising iterator: `raw =
    /// iter.__next__()` in a `try` whose handler breaks out of loop
    /// `label`, as upstream's `emitForStmt` calls it.
    fn raising_next_try(
        &mut self,
        iter: VarId,
        raw: (VarId, &Ty),
        call: &mojito_checked::checked::CheckedIteratorCall,
        error: &Ty,
        label: Option<LoopLabel>,
    ) {
        let try_label = TryLabel(self.next_try);
        self.next_try += 1;
        let slot = self.try_error_slot(try_label, None, 0);
        let enclosing = self
            .raise_target
            .replace(TryTarget::single(try_label, slot));
        let body = self.region(|this| {
            this.call_raising_next(iter, raw, call, error);
            MirTerm::TryYield(Vec::new())
        });
        self.raise_target = enclosing;
        self.var_types.entry(slot).or_insert_with(|| error.clone());
        let handler = MirHandler {
            error: Some(ErrorSlot::Var(slot)),
            args: Vec::new(),
            block: MirBlock {
                instrs: Vec::new(),
                term: MirTerm::Break {
                    label,
                    values: Vec::new(),
                },
            },
        };
        self.emit(MirInstr::Try {
            label: try_label,
            results: Vec::new(),
            body: Box::new(body),
            handlers: vec![handler],
            else_args: Vec::new(),
            orelse: None,
        });
    }

    /// What a chain's next link reads for middle operand `operand`, whose
    /// link just read it as `value`. The first middle becomes an owned
    /// temporary (a place copied from where it lies after the link, a
    /// temporary or `^` taken as is); a later
    /// middle place stays where it lies, and a named one is read there again
    /// at the next link, so its owner lives through that link. An owned
    /// temporary of a type with a destructor lives in a hidden slot, so it
    /// is destroyed after its last link or on a false edge. A middle the
    /// link lent at `lent`, its place, is read from there again: the first
    /// one's copy reads what the link wrote, and a later one stays lent.
    fn chain_middle(
        &mut self,
        operand: Node<'a>,
        value: Reg,
        first: bool,
        lent: Option<MirPlace>,
    ) -> ChainMiddle<'a> {
        if let Some(place) = lent {
            return self.lent_chain_middle(operand, place, first);
        }
        let place = (matches!(
            operand.op(),
            CheckedOp::Identifier(..) | CheckedOp::Member { .. } | CheckedOp::Index { .. }
        ) || operand.variant_projection().is_some())
            && !operand.is_fresh_temporary();
        if place && !first {
            return if is_field_chain(operand) {
                ChainMiddle::Place(operand)
            } else {
                ChainMiddle::Read(value, self.read_place(value))
            };
        }
        let ty = self
            .f
            .reg_types
            .get(&value.0)
            .cloned()
            .or_else(|| operand.checked.ty.clone());
        let Some(ty) = ty.filter(crate::mir::calls::owns_droppable_storage) else {
            return ChainMiddle::Read(value, self.read_place(value));
        };
        let owned = if place {
            // The place the first link read is read again for the copy,
            // where the copy runs, as upstream copies the middle through its
            // `!lit.ref` after the link's call; for a whole slot, copy
            // elision also sees the source's death right after it.
            let source = self.read_place(value);
            let copied_from = match source {
                Some(place) => {
                    let reread = self.fresh_typed(operand.location(), Some(place.root), ty.clone());
                    self.emit(MirInstr::LoadPlace {
                        dest: reread,
                        place,
                    });
                    reread
                }
                None => value,
            };
            let copied = self.fresh_typed(operand.location(), None, ty.clone());
            self.emit(MirInstr::CopyValue {
                dest: copied,
                value: copied_from,
                constructor: None,
            });
            copied
        } else {
            value
        };
        let variable = self.var(&format!("$chain_middle_r{}", owned.0));
        self.var_types.insert(variable, ty.clone());
        self.emit(MirInstr::DefVar {
            var: variable,
            src: owned,
            binding_ty: Some(ty.clone()),
            in_place: false,
        });
        ChainMiddle::Slot(variable, ty)
    }

    /// What the next link reads for middle `operand`, which its link lent
    /// at `place`: a later middle stays lent, re-evaluated where it is a
    /// field chain; the first is read from `place` after the link's write
    /// and, when it owns droppable storage, copied into a hidden slot, as
    /// [`Self::chain_middle`] copies a middle read in place.
    fn lent_chain_middle(
        &mut self,
        operand: Node<'a>,
        place: MirPlace,
        first: bool,
    ) -> ChainMiddle<'a> {
        if !first {
            return if is_field_chain(operand) {
                ChainMiddle::Place(operand)
            } else {
                ChainMiddle::Lent(place)
            };
        }
        let Some(ty) = place.ty.clone() else {
            return ChainMiddle::Lent(place);
        };
        let reread = self.fresh_typed(operand.location(), Some(place.root), ty.clone());
        self.emit(MirInstr::LoadPlace {
            dest: reread,
            place: place.clone(),
        });
        if !crate::mir::calls::owns_droppable_storage(&ty) {
            return ChainMiddle::Read(reread, Some(place));
        }
        let copied = self.fresh_typed(operand.location(), None, ty.clone());
        self.emit(MirInstr::CopyValue {
            dest: copied,
            value: reread,
            constructor: None,
        });
        let variable = self.var(&format!("$chain_middle_r{}", copied.0));
        self.var_types.insert(variable, ty.clone());
        self.emit(MirInstr::DefVar {
            var: variable,
            src: copied,
            binding_ty: Some(ty.clone()),
            in_place: false,
        });
        ChainMiddle::Slot(variable, ty)
    }

    /// The address link argument `value`, of chain operand `operand`, passes
    /// at a slot the link's dunder takes by address, as upstream's `lit.call`
    /// takes a `!lit.ref` of each comparison's operand: the place `value`
    /// was read from where it lies, else a hidden slot holding the
    /// temporary, which is returned with its type so a middle operand's next
    /// link reads it there. The address is `mutability`, mutable for a
    /// `mut` or `ref` receiver.
    fn chain_link_address(
        &mut self,
        operand: Node<'a>,
        (value, read): (Reg, Option<MirPlace>),
        site: &SourceSpan,
        mutability: Mutability,
    ) -> (Reg, Option<(VarId, Ty)>) {
        let ty = self
            .f
            .reg_types
            .get(&value.0)
            .cloned()
            .or_else(|| operand.ty());
        let Some(ty) = ty.filter(|_| !self.passes_address(value, operand)) else {
            return (value, None);
        };
        let read = read.or_else(|| self.read_place(value));
        // The read stays: a middle's next link reads `value` again.
        if let Some(place) = read {
            let address = if self.place_holds_reference(&place) {
                self.address_lowered_operand(site.clone(), (value, Some(place)), mutability)
                    .0
            } else {
                self.place_address(site.clone(), &place, mutability)
            };
            return (address, None);
        }
        if !self.materializable(operand, value) {
            return (value, None);
        }
        let (read, place) = self.materialize_operand_in_slot(operand, value, ty.clone());
        let Some(place) = place else {
            return (read, None);
        };
        let root = place.root;
        let address = self.address_lowered_operand(site.clone(), (read, Some(place)), mutability);
        (address.0, Some((root, ty)))
    }

    /// `value`, a middle operand read unconverted, as one link takes it:
    /// through `adjustments`, the adaptations that link's check froze.
    fn chain_link_operand(
        &mut self,
        adjustments: &[mojito_checked::checked::CheckedCallValueAdjustment],
        parameter_ty: Option<Ty>,
        value: Reg,
        site: &SourceSpan,
    ) -> Reg {
        if adjustments.is_empty() {
            return value;
        }
        self.apply_call_value_adjustments(adjustments, parameter_ty, value, site.clone())
    }

    /// A read of chain middle `place` at the next link's setup.
    fn load_chain_middle(&mut self, site: &SourceSpan, place: MirPlace) -> Reg {
        let ty = place.ty.clone().unwrap_or_else(Ty::error);
        let read = self.fresh_typed(site.clone(), Some(place.root), ty);
        self.emit(MirInstr::LoadPlace { dest: read, place });
        read
    }

    /// The place the current block's read of `value` loaded it from.
    fn read_place(&self, value: Reg) -> Option<MirPlace> {
        self.f
            .body
            .instrs
            .iter()
            .rev()
            .find_map(|instruction| match instruction {
                MirInstr::LoadPlace { dest, place } if *dest == value => Some(place.clone()),
                _ => None,
            })
    }

    /// Record how link `index` of a chain binds its fresh operands, as
    /// each link's selected dunder `links` declares: the first operand as
    /// the first link's receiver, and the last as the last link's argument,
    /// the two roles swapped for a reflected link
    /// ([`CheckedCompareLink::reflected`]). A middle operand, held for the
    /// next link, is never read in its call-result slot; one an owned
    /// parameter or receiver of either of its links takes is taken. An
    /// operand a `mut` or `ref` parameter or receiver lends takes no
    /// binding: it is lowered as its place.
    fn bind_chain_operands(
        &mut self,
        links: &[CheckedCompareLink],
        first: Node<'a>,
        rest: &[(InfixOp, Node<'a>)],
        index: usize,
    ) {
        let call = |index: usize| links.get(index).and_then(|link| link.call.as_ref());
        // The binding link `index`'s call gives its right operand when
        // `right`, else its left one.
        let binding = |index: usize, right: bool| {
            let reflected = links.get(index).is_some_and(|link| link.reflected);
            call(index).and_then(|contract| {
                if right == reflected {
                    OperandBinding::of_receiver(contract)
                } else {
                    OperandBinding::of_argument(contract, CheckedCallArgumentSource::Positional(0))
                }
            })
        };
        if index == 0 {
            self.bind_operand(first, binding(0, false));
        }
        let reflected = links.get(index).is_some_and(|link| link.reflected);
        let lent = call(index).is_some_and(|contract| {
            if reflected {
                lends_receiver(contract)
            } else {
                lends_argument(contract)
            }
        });
        let operand = if index + 1 == rest.len() || lent {
            binding(index, true)
        } else {
            [binding(index, true), binding(index + 1, false)]
                .contains(&Some(OperandBinding::Owned))
                .then_some(OperandBinding::Owned)
        };
        self.bind_operand(rest[index].1, operand);
    }

    /// Lower link `index` of chain `chain` and every link after it, the
    /// left operand read from `prev` (`first` for the first link): the
    /// comparison, and for a link before the last an `if` on it whose then
    /// arm yields the rest of the chain and whose else arm yields it.
    fn chain_link(
        &mut self,
        chain: Node<'a>,
        links: &[CheckedCompareLink],
        first: Node<'a>,
        rest: &[(InfixOp, Node<'a>)],
        index: usize,
        prev: Option<ChainMiddle<'a>>,
    ) -> Reg {
        let sp = chain.location();
        let (op, operand) = rest[index];
        let link = links.get(index);
        let contract = link.and_then(|link| link.call.as_deref());
        let reflected = link.is_some_and(|link| link.reflected);
        let receiver_lent = contract.is_some_and(lends_receiver);
        let argument_lent = contract.is_some_and(lends_argument);
        // The operands the link's call lends: a reflected link's receiver
        // is its right operand and its argument its left one.
        let (left_lends, right_lends) = if reflected {
            (argument_lent, receiver_lent)
        } else {
            (receiver_lent, argument_lent)
        };
        self.bind_chain_operands(links, first, rest, index);
        self.open_call_setup();
        let mut left_place = None;
        let mut left_lent = false;
        let left = match prev {
            None if left_lends => {
                left_lent = true;
                if reflected {
                    self.lower_call_argument(first).0
                } else {
                    self.mutable_receiver_operand(first).0
                }
            }
            None => self.lower_operator_operand(chain, first),
            Some(ChainMiddle::Read(value, place)) => {
                left_place = place;
                value
            }
            Some(ChainMiddle::Place(place)) => self.lower_operator_operand(chain, place),
            Some(ChainMiddle::Slot(variable, ty)) => {
                self.load_chain_middle(&sp, MirPlace::root(variable, Some(ty)))
            }
            Some(ChainMiddle::Lent(place)) => {
                left_place = Some(place.clone());
                self.load_chain_middle(&sp, place)
            }
        };
        let (cur, cur_place) = if right_lends {
            if reflected {
                self.mutable_receiver_operand(operand)
            } else {
                self.lower_call_argument(operand)
            }
        } else {
            (self.lower_operator_operand(chain, operand), None)
        };
        self.close_call_setup(None);
        let mut materialized_middle = None;
        let left_operand = index
            .checked_sub(1)
            .map_or(first, |previous| rest[previous].1);
        let (left, right) = match link {
            Some(link) => {
                let parameter_ty = link
                    .call
                    .as_ref()
                    .and_then(|call| call.arguments.first())
                    .map(|argument| argument.parameter_ty.clone());
                let (left_parameter_ty, right_parameter_ty) = if reflected {
                    (parameter_ty, None)
                } else {
                    (None, parameter_ty)
                };
                let read = left;
                let left =
                    self.chain_link_operand(&link.left_adjustments, left_parameter_ty, left, &sp);
                // The link's dunder takes a memory-only `read self` by
                // address, as upstream's `lit.call` takes a `!lit.ref` of
                // the receiver, and a memory-only read argument likewise; a
                // hidden slot holding a temporary first operand dies after
                // this link, and one holding a middle is the next link's.
                let receiver_by_address = if receiver_lent {
                    Some(Mutability::Mutable)
                } else {
                    let receiver = if reflected { operand } else { left_operand };
                    contract.and_then(|contract| {
                        crate::mir::calls::receiver_by_address(contract, receiver.reads_by_value())
                    })
                };
                let argument_by_address = if argument_lent {
                    Some(Mutability::Mutable)
                } else {
                    (contract.and_then(|contract| {
                        OperandBinding::of_argument(
                            contract,
                            CheckedCallArgumentSource::Positional(0),
                        )
                    }) == Some(OperandBinding::Read { by_address: true }))
                    .then_some(Mutability::Immutable)
                };
                let (left_by_address, right_by_address) = if reflected {
                    (argument_by_address, receiver_by_address)
                } else {
                    (receiver_by_address, argument_by_address)
                };
                let left = match left_by_address.filter(|_| !left_lent) {
                    Some(mutability) => {
                        let place = left_place.filter(|_| left == read);
                        self.chain_link_address(left_operand, (left, place), &sp, mutability)
                            .0
                    }
                    None => left,
                };
                let argument = if right_lends {
                    cur
                } else {
                    self.chain_link_operand(&link.right_adjustments, right_parameter_ty, cur, &sp)
                };
                let right = match right_by_address.filter(|_| !right_lends) {
                    Some(mutability) => {
                        let (address, slot) =
                            self.chain_link_address(operand, (argument, None), &sp, mutability);
                        if argument == cur {
                            materialized_middle = slot;
                        }
                        address
                    }
                    None => argument,
                };
                (left, right)
            }
            None => (left, cur),
        };
        if let Some(link) = link {
            self.emit_interior_invalidation_facts(&link.interior_invalidations, &sp, None);
        }
        if argument_lent {
            let argument = if reflected { left_operand } else { operand };
            self.emit_interior_invalidations(argument, None);
        }
        // A reflected link calls its right operand's mirrored comparison,
        // its left operand the argument: `0 < v` is `v.__gt__(0)`.
        let (compared, receiver, (receiver_value, argument_value)) =
            match op.mirrored_comparison().filter(|_| reflected) {
                Some(mirrored) => (mirrored, operand, (right, left)),
                None => (op, left_operand, (left, right)),
            };
        let resolved = link.and_then(|link| link.target.as_deref().map(SymbolRef::new));
        // A link raises what the chain does; its own effects are its
        // operands' bindings and its interior invalidations.
        let dispatch = OperatorDispatch {
            raises: resolved.as_ref().and_then(|_| chain.raises()),
            raise_conversion: resolved.as_ref().and_then(|_| chain.raise_conversion()),
            resolved,
            method: super::expr::struct_operator_method(compared, receiver),
            contract: link.and_then(|link| {
                let call = link.call.as_ref()?;
                Some(super::expr::OperatorContract {
                    recv_writes: matches!(
                        call.receiver_convention,
                        Some(
                            mojito_ast::ast::ArgConvention::Mut
                                | mojito_ast::ast::ArgConvention::Ref
                                | mojito_ast::ast::ArgConvention::Var
                                | mojito_ast::ast::ArgConvention::Deinit
                        )
                    ),
                    receiver_convention: call.receiver_convention,
                    param_decls: call.param_decls.clone(),
                    instantiated_args: link.instantiated_args.clone(),
                    refined_bound: call.refined_bound.clone(),
                })
            }),
        };
        let cmp = self.emit_comparison(
            sp.clone(),
            compared,
            receiver_value,
            argument_value,
            dispatch,
        );
        if index + 1 == rest.len() {
            return cmp;
        }
        let middle = match materialized_middle {
            Some((variable, ty)) => ChainMiddle::Slot(variable, ty),
            None => self.chain_middle(operand, cur, index == 0, cur_place),
        };
        let then = self.region(|this| {
            MirTerm::Yield(vec![this.chain_link(
                chain,
                links,
                first,
                rest,
                index + 1,
                Some(middle),
            )])
        });
        let orelse = self.region(|_| MirTerm::Yield(vec![cmp]));
        let d = self.fresh(sp, None);
        self.emit(MirInstr::If {
            results: vec![d],
            cond: cmp,
            then: Box::new(then),
            elifs: Vec::new(),
            else_args: Vec::new(),
            orelse: Box::new(orelse),
        });
        d
    }
}

/// What selects a ternary's arm: a run-time `Bool` register (`hlcf.if`),
/// or a parameter condition the elaborator decides (`hlcf.comptime.if`).
enum ArmTest {
    Run(Reg),
    Comptime(Const),
}

impl ArmTest {
    /// The terminator ending an arm that yields `values`.
    const fn yield_values(&self, values: Vec<Reg>) -> MirTerm {
        match self {
            Self::Run(_) => MirTerm::Yield(values),
            Self::Comptime(_) => MirTerm::ComptimeYield(values),
        }
    }

    /// The two-armed op selecting `then` or `orelse`, defining `results`.
    fn op(self, results: Vec<Reg>, then: MirBlock, orelse: MirBlock) -> MirInstr {
        match self {
            Self::Run(cond) => MirInstr::If {
                results,
                cond,
                then: Box::new(then),
                elifs: Vec::new(),
                else_args: Vec::new(),
                orelse: Box::new(orelse),
            },
            Self::Comptime(value) => MirInstr::ComptimeIf {
                results,
                values: vec![value],
                arms: vec![then],
                orelse: Box::new(orelse),
            },
        }
    }
}

/// What a chained comparison's next link reads as its left operand.
enum ChainMiddle<'a> {
    /// The register the previous link read, with the place it read it
    /// from, which a later link's region no longer sees the read of.
    Read(Reg, Option<MirPlace>),
    /// A named place (`x`, `x.f`) the next link reads where it lies.
    Place(Node<'a>),
    /// The hidden slot holding the first middle's owned temporary, of its
    /// type, read at the next link's setup.
    Slot(VarId, Ty),
    /// The place a later middle lies at, which its link lent by address
    /// and the next link reads again at its setup.
    Lent(MirPlace),
}

/// Whether the dunder `contract` selected lends its receiver a `mut` or
/// `ref` place.
const fn lends_receiver(contract: &mojito_checked::checked::CheckedCallContract) -> bool {
    matches!(
        contract.receiver_convention,
        Some(mojito_ast::ast::ArgConvention::Mut | mojito_ast::ast::ArgConvention::Ref)
    )
}

/// Whether the dunder `contract` selected lends its argument a `mut` or
/// `ref` parameter's place.
fn lends_argument(contract: &mojito_checked::checked::CheckedCallContract) -> bool {
    contract.arguments.iter().any(|argument| {
        argument.source == CheckedCallArgumentSource::Positional(0)
            && matches!(
                argument.convention,
                Some(mojito_ast::ast::ArgConvention::Mut | mojito_ast::ast::ArgConvention::Ref)
            )
    })
}

/// What the construction display or comprehension `node` applies, as its
/// op's callee carries it.
fn construction(node: &CheckedExpr) -> Option<&CheckedConstruction> {
    node.op.callee()?.construction.as_deref()
}

/// Whether `node` is a named place, `x` or a field chain off one (`x.f.g`),
/// which reading again evaluates nothing.
fn is_field_chain(node: Node<'_>) -> bool {
    match node.op() {
        CheckedOp::Identifier(..) => true,
        CheckedOp::Member { .. } => node.member_object().is_some_and(is_field_chain),
        _ => false,
    }
}

/// Whether left operand `a` of `a and b` / `a or b`, under its truthiness
/// test, converts to the result's type, by a literal's materialization or
/// a recorded implicit conversion.
fn converts_left_operand(a: Node<'_>) -> bool {
    a.literal_materialization().is_some() || a.conversion().is_some()
}

/// Left operand `a` of `a and b` / `a or b` at its own type, before its
/// conversion to the result's type: the literal its materialization
/// takes, else the source of its `@implicit` conversion, else itself. It
/// is the value upstream's `emitAndOr` tests.
fn tested_source(a: Node<'_>) -> Node<'_> {
    a.literal_materialization()
        .map_or_else(|| a.unconverted(), |(_, literal)| literal)
}

/// The then and else arms of `a and b` / `a or b`, from the arm yielding
/// `a` and the one evaluating `b`: `and` evaluates `b` when `a` is true,
/// `or` when it is false.
const fn short_circuit_arms<T>(op: InfixOp, lhs: T, rhs: T) -> (T, T) {
    match op {
        InfixOp::And => (rhs, lhs),
        _ => (lhs, rhs),
    }
}
