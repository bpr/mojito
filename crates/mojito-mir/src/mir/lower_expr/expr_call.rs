//! Direct-call and callable-value invocation arms of `expr_op`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_checked::checked::{CheckedConstruction, CheckedExpr};
use mojito_ir::call_contract::is_callable_bound;
use mojito_types::types::TyKind;

impl<'a> Flatten<'a> {
    pub(super) fn call_expr(&mut self, call: Node<'a>, name: &str) -> Reg {
        let node = call.checked;
        let args = call.args();
        let args = args.as_slice();
        let kwargs = call.kwargs();
        let kwargs = kwargs.as_slice();
        if let Some(dest) = self.checked_construction(call, kwargs) {
            return dest;
        }
        // A call of a nested `def` by name: a direct call of its lifted
        // body passing its storage or the captured places as leading
        // arguments, or, where the frame holds neither, a call through its
        // closure value (`lower_nested_call`).
        if let Some(info) = node
            .binding
            .and_then(|binding| self.nested.get(&binding))
            .cloned()
        {
            return self.lower_nested_call(call, name, &info, args, kwargs);
        }
        // The callee is the slot of the local the call's binding names,
        // read in place: a call borrows its callee, as upstream passes a
        // closure's storage to its `__call__` by address, rather than
        // calling a copy of it.
        let local = self.local_callee(call, name);
        // A callable binder's read is its parameter constant, which the
        // elaborator closes to the function or closure it is bound to.
        if local.is_none()
            && let Some((value, ty)) = self.enclosing_binders.callable(name)
        {
            let callee = self.constant_at(call.location(), Some(ty), Const::Param(value));
            return self.call_through_value(call, callee, None, args, kwargs);
        }
        if let Some(variable) = local {
            let place = self.var_place(variable);
            // A reference parameter's `def(...)` bound callee is addressed
            // where it lies, so its own place is read, not its referent
            // through a handle the call would leave unread.
            let callee = if let Some(ty) = place.ty.clone().filter(is_callable_bound)
                && self.runtime_aliases.contains(&variable)
                && !self.place_holds_reference(&place)
            {
                self.read_callee_place(call.location(), place, ty)
            } else if self.runtime_aliases.contains(&variable)
                || self.aliases.contains_key(&variable)
            {
                self.read_slot(variable, call.location(), None)
            } else {
                let dest = self.fresh(call.location(), Some(variable));
                self.emit(MirInstr::UseVar {
                    dest,
                    var: variable,
                    mode: UseMode::BorrowShared,
                    constructor: None,
                });
                // The argument fill places what the call names or collects
                // by the callee's type.
                if let Some(ty) = self.var_types.get(&variable) {
                    self.f.reg_types.insert(dest.0, ty.clone());
                }
                dest
            };
            return self.call_through_value(call, callee, Some(variable), args, kwargs);
        }
        // `__RuntimeTuple` is the compiler-private heterogeneous pack
        // storage primitive. Public `Tuple` is an ordinary nominal
        // variadic struct and follows the call path below.
        if name == "__RuntimeTuple" && kwargs.is_empty() && !self.overloads.is_function(name) {
            // Moving a whole pack into its storage (`__RuntimeTuple(*args^)`)
            // is one relocation: the collector already holds the elements
            // in storage shape.
            if let [argument] = args
                && let Some(spread) = argument.spread_operand()
                && spread.transfer_operand().is_some_and(Node::is_name)
            {
                return self.expr(spread);
            }
            let regs = self.args(args);
            let element_types = match node.ty.clone().as_ref().map(Ty::kind) {
                Some(TyKind::Tuple(elements)) => Some(elements.clone()),
                _ => None,
            };
            let dest = self.fresh(call.location(), None);
            self.emit(MirInstr::MakeTuple {
                dest,
                elems: regs,
                element_types,
            });
            return dest;
        }
        self.direct_call(call, name, args, kwargs)
    }

    /// `operand`'s address retyped to `node`'s checked type, a `Pointer`'s
    /// `!kgen.pointer` (`p._mlir_value`, `pointer.convert`).
    pub(super) fn pointer_convert(&mut self, node: Node<'a>, operand: Node<'a>) -> Reg {
        let value = self.expr(operand);
        let dest = self.fresh(node.location(), None);
        self.emit(MirInstr::PointerConvert { dest, value });
        dest
    }

    /// A call the check recorded as a construction or an intrinsic: a
    /// scalar zero, or the construction of a type the check left symbolic
    /// through the initializer witness its callee carries
    /// ([`Self::initializer_witness_call`]): `None` for any other call.
    fn checked_construction(
        &mut self,
        call: Node<'a>,
        kwargs: &[(&'a str, Node<'a>)],
    ) -> Option<Reg> {
        let node = call.checked;
        if let Some(zero) = self.default_scalar_construction(node) {
            return Some(zero);
        }
        self.initializer_witness_call(call, kwargs)
    }

    pub(super) fn invoke_expr(&mut self, call: Node<'a>) -> Reg {
        let node = call.checked;
        let callee = call
            .callee()
            .expect("an invocation's callee is its operand");
        let args = call.args();
        let args = args.as_slice();
        let kwargs = call.kwargs();
        let kwargs = kwargs.as_slice();
        if let Some(dest) = self.initializer_witness_call(call, &[]) {
            return dest;
        }
        if parameterized_method_decls(node).is_some() {
            return self.parameterized_method_call(call, callee, args, kwargs);
        }
        // A field of a value, not a struct's callable parameter
        // (`Self.f`), which is a compile-time value.
        if let (
            CheckedOp::Member {
                field,
                selected: None,
                ..
            },
            Some(object),
            Some(callable),
        ) = (callee.op(), callee.member_object(), callee.ty())
            && call.param_args().is_empty()
            && self.type_receiver_name(object).is_none()
        {
            return self.field_invocation(call, object, field, &callable, args, kwargs);
        }
        let lambda_callee = matches!(callee.op(), CheckedOp::Lambda { .. });
        // An immediately invoked capturing lambda builds its storage where
        // it stands and calls its lifted body directly, passing it, as
        // upstream calls the storage's method.
        if lambda_callee
            && let Some(info) = self.nested_info(callee)
            && let Some(storage) = &info.storage
        {
            let slot = self.lambda_storage_slot(&info, storage, &callee.location());
            self.owner_vars.insert(info.binding, slot);
            return self.lower_direct_nested_call(call, &info, args, kwargs);
        }
        let mut callee_place = self.callable_receiver_place(callee);
        let callable_ty = callee.ty();
        let mut callee = self.expr(callee);
        let callable_ty = callable_ty.or_else(|| self.f.reg_types.get(&callee.0).cloned());
        if lambda_callee && callee_place.is_none() {
            // An immediately invoked lambda without storage makes a
            // temporary closure; bind it to a synthetic slot so it is
            // called from stable storage like a declaration-owned
            // closure.
            let slot = self.fresh_var();
            if let Some(ty) = &callable_ty {
                self.var_types.insert(slot, ty.clone());
            }
            self.emit(MirInstr::DefVar {
                var: slot,
                src: callee,
                binding_ty: callable_ty.clone(),
                in_place: false,
            });
            let place = MirPlace::root(slot, callable_ty.clone());
            // The slot now owns the closure, which the call reads from it.
            callee = self.fresh_typed(
                call.location(),
                Some(slot),
                callable_ty.clone().unwrap_or_else(Ty::error),
            );
            self.emit(MirInstr::LoadPlace {
                dest: callee,
                place: place.clone(),
            });
            callee_place = place.is_typed().then_some(place);
        }
        let param_arg_regs = Self::param_arg_regs(call);
        let resolved = callable_target(&node.op);
        let raises = call.raises();
        self.emit_indirect_invocation(
            call,
            callee,
            callee_place.as_ref(),
            callable_ty.as_ref(),
            resolved,
            raises,
            param_arg_regs,
            args,
            kwargs,
            true,
        )
    }

    /// The callee of type `ty` read whole from `place` at `location`: one
    /// `place.load`, which [`Self::address_bound_callee`] turns into the
    /// place's reference for a `def(...)` bound.
    fn read_callee_place(&mut self, location: SourceSpan, place: MirPlace, ty: Ty) -> Reg {
        let callee = self.fresh_typed(location, Some(place.root), ty);
        self.emit(MirInstr::LoadPlace {
            dest: callee,
            place,
        });
        callee
    }

    /// The invocation of callable field `field` of `object`
    /// (`holder.callback(1)`), its checked type `callable`: the field of an
    /// object with a place is read from its own place, as a named callee
    /// is, and that of any other out of the object's value; it is called
    /// indirectly, its place the callee's, so a stored closure environment
    /// stays reachable.
    fn field_invocation(
        &mut self,
        call: Node<'a>,
        object: Node<'a>,
        field: &str,
        callable: &Ty,
        args: &[Node<'a>],
        kwargs: &[(&'a str, Node<'a>)],
    ) -> Reg {
        let (callee, callee_place) = if let Some(mut place) = self.callable_receiver_place(object) {
            place.project(Proj::Field(field.to_owned()), callable.clone());
            let callee = self.read_callee_place(call.location(), place.clone(), callable.clone());
            (callee, Some(place))
        } else {
            let (recv, recv_place) = self.lower_call_receiver(object);
            let callee = self.fresh_typed(call.location(), None, callable.clone());
            self.emit(MirInstr::GetField {
                dest: callee,
                base: recv,
                field: field.to_owned(),
            });
            let callee_place = recv_place.map(|mut place| {
                place.project(Proj::Field(field.to_owned()), callable.clone());
                place
            });
            (callee, callee_place)
        };
        let resolved = callable_target(&call.checked.op);
        let raises = call.raises();
        self.emit_indirect_invocation(
            call,
            callee,
            callee_place.as_ref(),
            Some(callable),
            resolved,
            raises,
            Vec::new(),
            args,
            kwargs,
            true,
        )
    }

    /// A call of the callable value `callee`, read from the slot `variable`
    /// when it is a local's: the slot is the callee's place, which the
    /// call borrows.
    fn call_through_value(
        &mut self,
        call: Node<'a>,
        callee: Reg,
        variable: Option<VarId>,
        args: &[Node<'a>],
        kwargs: &[(&'a str, Node<'a>)],
    ) -> Reg {
        let node = call.checked;
        let callable_ty = variable
            .and_then(|variable| self.var_types.get(&variable).cloned())
            .or_else(|| self.f.reg_types.get(&callee.0).cloned());
        let param_decls = callable_ty
            .as_ref()
            .map_or_default(generic_callable_param_decls);
        let param_arg_regs = Self::param_arg_regs(call);
        let saved_anchor_permission = self.allow_argument_anchors;
        self.allow_argument_anchors = call.call_anchors_arguments();
        self.open_call_setup();
        self.bind_call_operands(call, 0, args, kwargs);
        let (mut regs, arg_places) = self.lower_call_arguments(args);
        let keywords = Self::append_keywords(&mut regs, self.lower_call_keywords(kwargs).0);
        self.close_call_setup(Some(call));
        self.allow_argument_anchors = saved_anchor_permission;
        let callee_place = variable
            .map(|variable| self.var_place(variable))
            .filter(MirPlace::is_typed);
        let dest = self.fresh(call.location(), None);
        self.emit_call_invalidations(call, args, kwargs);
        let capture_accesses = self.call_capture_accesses(call);
        let (instantiated_contract, instantiated_args) =
            Self::indirect_instantiation(call, callable_ty.as_ref())
                .map_or((None, Vec::new()), |(contract, arguments)| {
                    (Some(contract), arguments)
                });
        // A callable-struct value is the receiver of its own
        // `__call__` transfer effects; its place is the callee's.
        self.record_keyword_call(dest, callable_target(&node.op), 0, keywords);
        self.record_unpacked(dest, args, 0);
        let raises = self.call_raises(call, call.raises());
        let callee = self.address_bound_callee(
            call.location(),
            callee,
            callee_place.as_ref(),
            callable_ty.as_ref(),
        );
        self.emit_call(crate::mir::bound_calls::bound_call_from_indirect(
            MirInstr::CallIndirect {
                dest,
                callee,
                resolved: callable_target(&node.op),
                raises: raises.clone(),
                args: regs,
                capture_accesses,
                param_arg_regs,
                param_decls,
                instantiated_contract,
                instantiated_args,
                spread: Self::spread_position(args),
            },
            callable_ty.as_ref(),
            call.reference_result(),
        ));
        self.install_call_transfers(call, callee_place.as_ref(), &arg_places);
        self.error_region(raises);
        dest
    }

    /// The ordinary direct call: compile-time arguments, runtime arguments
    /// and keywords, then the `Call` on the checker-selected target.
    fn direct_call(
        &mut self,
        call: Node<'a>,
        name: &str,
        args: &[Node<'a>],
        kwargs: &[(&'a str, Node<'a>)],
    ) -> Reg {
        let node = call.checked;
        // Compile-time parameter arguments (`Name[param_args](...)`) name
        // their slots only: the call's instantiated arguments carry them.
        let param_arg_regs = Self::param_arg_regs(call);
        // Retain only checker-selected `mut`/`ref` caller places. A
        // syntactically simple copied argument remains eligible for
        // ASAP destruction after its value has been evaluated.
        // A call's argument list anchors nested loan-carrying
        // temporaries unless another channel already carries their
        // loans (see `call_anchors_arguments`). A construction's
        // aggregate result additionally carries its arguments' loans
        // forward instead (its binding — or its own anchor one call
        // level up — installs them).
        let saved_anchor_permission = self.allow_argument_anchors;
        self.allow_argument_anchors = node
            .ty
            .clone()
            .as_ref()
            .and_then(|ty| ty.kind().as_non_simd_struct())
            .is_none_or(|(constructed, _)| *constructed != *name)
            && call.call_anchors_arguments();
        self.open_call_setup();
        self.bind_call_operands(call, 0, args, kwargs);
        let (mut regs, arg_places) = self.lower_call_arguments(args);
        self.allow_argument_anchors = saved_anchor_permission;
        let copy_construction = args.is_empty()
            && node.ty.as_ref().is_some_and(
                |ty| matches!(ty.kind(), TyKind::Struct(constructed, _) if *constructed == *name),
            );
        let (kw, _) = copy_construction
            .then(|| self.copy_construction_keywords(kwargs))
            .flatten()
            .unwrap_or_else(|| self.lower_call_keywords(kwargs));
        // A display's construction awaiting its consumer's setup reads its
        // arguments, and is built, there.
        self.begin_awaited_setup_read(call);
        self.close_call_setup(Some(call));
        let target = callable_target(&node.op)
            .unwrap_or_else(|| SymbolRef::new(self.overloaded_name(name, args.len())));
        let d = self.fresh(call.location(), None);
        self.emit_call_invalidations(call, args, kwargs);
        let capture_accesses = self.call_capture_accesses(call);
        let instantiated_args = call.instantiated_args();
        let keywords = Self::append_keywords(&mut regs, kw);
        self.record_keyword_call(d, Some(target.clone()), 0, keywords);
        self.record_unpacked(d, args, 0);
        let raises = self.call_raises(call, call.raises());
        self.emit_call(MirInstr::Call {
            dest: d,
            func: FuncRef::named(&target),
            raises: raises.clone(),
            args: regs,
            capture_accesses,
            param_arg_regs,
            receiver: None,
            instantiated_args,
            spread: Self::spread_position(args),
            result: None,
        });
        self.emit_nested_closure_argument_keepalives(args, kwargs);
        self.install_call_transfers(call, None, &arg_places);
        self.error_region(raises);
        d
    }

    /// A checked parameterized method call (`recv.method[params](args)`).
    fn parameterized_method_call(
        &mut self,
        call: Node<'a>,
        callee: Node<'a>,
        args: &[Node<'a>],
        kwargs: &[(&'a str, Node<'a>)],
    ) -> Reg {
        let node = call.checked;
        let (CheckedOp::Member { field, .. }, Some(object)) = (callee.op(), callee.member_object())
        else {
            unreachable!("checked parameterized method call has a member callee")
        };
        let field = field.clone();
        let param_decls = parameterized_method_decls(node).unwrap_or_default();
        // A parameterized **static** call (`Bag[Int, String].has[Bool]()`,
        // `Lanes.ident[Int](3)`): the receiver is a type, so this
        // is a call on the checker-selected symbol with the
        // method's own compile-time arguments, exactly like the
        // unparameterized static spelling.
        if let Some(name) = self.type_receiver_name(object) {
            // A per-call clone declares no compile-time
            // parameters: the source type arguments are baked
            // into its symbol and occupy no slots.
            let (param_arg_regs, instantiated_args) = if param_decls.is_empty() {
                (Vec::new(), Vec::new())
            } else {
                (Self::param_arg_regs(call), call.instantiated_args())
            };
            let saved_anchor_permission = self.allow_argument_anchors;
            self.allow_argument_anchors = call.call_anchors_arguments();
            self.open_call_setup();
            self.bind_call_operands(call, 0, args, kwargs);
            let (mut regs, _) = self.lower_call_arguments(args);
            self.allow_argument_anchors = saved_anchor_permission;
            let keywords = Self::append_keywords(&mut regs, self.lower_call_keywords(kwargs).0);
            self.close_call_setup(Some(call));
            let dest = self.fresh(call.location(), None);
            let target = callable_target(&node.op)
                .unwrap_or_else(|| SymbolRef::new(format!("{name}.{field}")));
            self.emit_call_invalidations(call, args, kwargs);
            let receiver = Self::static_receiver(object);
            self.record_keyword_call(dest, Some(target.clone()), 0, keywords);
            self.record_unpacked(dest, args, 0);
            let raises = self.call_raises(call, call.raises());
            self.emit_call(MirInstr::Call {
                dest,
                func: FuncRef::named(&target),
                raises: raises.clone(),
                args: regs,
                capture_accesses: self.call_capture_accesses(call),
                param_arg_regs,
                receiver,
                instantiated_args,
                spread: Self::spread_position(args),
                result: None,
            });
            self.emit_nested_closure_argument_keepalives(args, kwargs);
            self.error_region(raises);
            return dest;
        }
        // Keep this as a direct method invocation. In particular,
        // do not synthesize a bound-method value (which would make
        // its receiver/environment escapable).
        if let Some(dest) = self.lower_elided_receiver_call(call, object, args, kwargs) {
            return dest;
        }
        let receiver_expr = object.destroyed_receiver();
        let (recv, recv_place) = self.lower_setup_receiver(call, receiver_expr);
        // A per-call clone has baked its method parameters into
        // the selected symbol. Source brackets remain in the AST,
        // but an empty declaration list means they occupy no MIR
        // ABI slots.
        let (param_arg_regs, instantiated_args) = if param_decls.is_empty() {
            (Vec::new(), Vec::new())
        } else {
            (Self::param_arg_regs(call), call.instantiated_args())
        };
        let saved_anchor_permission = self.allow_argument_anchors;
        self.allow_argument_anchors = call.call_anchors_arguments();
        self.bind_call_operands(call, 0, args, kwargs);
        let (mut argument_regs, arg_places) = self.lower_call_arguments(args);
        self.allow_argument_anchors = saved_anchor_permission;
        let keywords =
            Self::append_keywords(&mut argument_regs, self.lower_call_keywords(kwargs).0);
        self.close_call_setup(Some(call));
        let dest = self.fresh(call.location(), None);
        if !self.emitted_call_effects(receiver_expr) {
            self.emit_interior_invalidations(receiver_expr, None);
        }
        self.emit_call_invalidations(call, args, kwargs);
        self.record_keyword_call(dest, callable_target(&node.op), 0, keywords);
        self.record_unpacked(dest, args, 0);
        let raises = self.call_raises(call, call.raises());
        self.emit_call(MirInstr::MethodCall {
            dest,
            recv,
            method: field,
            resolved: callable_target(&node.op),
            raises: raises.clone(),
            reference_result: (call
                .call_contract()
                .and_then(|contract| contract.reference_result))
            .map(Box::new),
            result_adapter: call
                .call_contract()
                .and_then(|contract| contract.result_adapter)
                .map(MirResultAdapter::new),
            args: argument_regs,
            recv_writes: call.receiver_writes(),
            receiver_convention: call.receiver_convention(),
            capture_accesses: self.call_capture_accesses(call),
            param_arg_regs,
            param_decls: param_decls.to_vec(),
            instantiated_args,
            spread: Self::spread_position(args),
            refined_bound: call
                .call_contract()
                .and_then(|contract| contract.refined_bound)
                .map(MirRefinedBound::boxed),
        });
        self.emit_nested_closure_argument_keepalives(args, kwargs);
        self.install_call_transfers(call, recv_place.as_ref(), &arg_places);
        self.error_region(raises);
        dest
    }
}

impl<'a> Flatten<'a> {
    /// The construction the check recorded through an initializer's
    /// witness (`T()`, `Ts[i]()`, `FT()`, `T(copy=x)`), its keywords the
    /// call's own: the `call.param` of that witness, which takes no
    /// receiver, its `out self` the result, as upstream's `kgen.call_param`
    /// over `#kgen.get_witness`. `None` for any other call.
    pub(super) fn initializer_witness_call(
        &mut self,
        call: Node<'a>,
        kwargs: &[(&'a str, Node<'a>)],
    ) -> Option<Reg> {
        let CheckedConstruction::Initializer(initializer) =
            call.checked.op.callee()?.construction.as_deref()?
        else {
            return None;
        };
        self.bind_call_operands(call, 0, &[], kwargs);
        let (kwargs, _) = self
            .copy_construction_keywords(kwargs)
            .unwrap_or_else(|| self.lower_call_keywords(kwargs));
        let dest = self.fresh_typed(call.location(), None, initializer.ty.clone());
        self.emit(crate::mir::initializer_witness_call(
            dest,
            MirWitness {
                ty: initializer.ty.clone(),
                trait_name: initializer.trait_name.clone(),
                requirement: initializer.requirement.clone(),
            },
            kwargs.into_iter().map(|(_, source)| source).collect(),
        ));
        Some(dest)
    }
}

/// The declared compile-time parameters of the parameterized method call
/// node `node` is (`recv.method[params](args)`), as the check recorded them.
fn parameterized_method_decls(node: &CheckedExpr) -> Option<&[ParamDecl]> {
    node.op.callee()?.param_decls.as_deref()
}
