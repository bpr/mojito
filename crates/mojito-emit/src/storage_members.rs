//! The members synthesized for a capturing closure's storage, emitted
//! beside its method, the closure's lifted body ([`crate::closures`]).
//!
//! Upstream's `ClosureEmitter::liftClosure` synthesizes the fieldwise
//! `__init__` the closure's declaration calls over its captures and, unless
//! the storage is trivially register-passable, its lifecycle members, each
//! framed as a struct's is ([`crate::synthesized`],
//! [`StorageReceiver::emit_members`]). Its `emitStorageCallWitness`
//! publishes the storage's `__call__`, an always-inline forward to the
//! method through which the storage conforms to its closure trait
//! ([`StorageReceiver::emit_call_witness`]).

use mojito_checked::ast_type::AstType;
use mojito_dialect::kgen::types::NoneType;
use mojito_dialect::types::import_ty_args;
use std::collections::{HashMap, HashSet};

use pliron::context::Context;
use pliron::op::Op;

use mojito_ast::ast::DeclaredParam;
use mojito_checked::checked::CheckedDef;
use mojito_common::slot::VarId;
use mojito_dialect::declaration::SlotParameter;
use mojito_dialect::hlcf::ReturnOp;
use mojito_dialect::place::{Place, UseMode, place_handle_ty};
use mojito_hir::hir::Cfg;
use mojito_types::types::ParamDecl;

use crate::closure_analysis::{CaptureSlots, ForwardedArgument, untracked_reference};
use crate::closure_storage::StorageReceiver;
use crate::closures::ClosureScope;
use crate::declare::body_parameter_ty;
use crate::emitter::{
    BodySource, EmitError, EmitInput, Emitted, Emitter, Frame, emit_frame, refused,
};
use crate::synthesized::{SynthesizedOwner, fieldwise_frame, lifecycle_frame};

/// The body of a storage's `__call__` witness: the method it calls and how
/// it hands each of its slots, its receiver first, to the method.
pub struct StorageCall {
    method: String,
    arguments: Vec<(AstType, ForwardedArgument)>,
}

impl StorageReceiver<'_> {
    /// The storage's fieldwise `__init__`, then its lifecycle members.
    pub fn emit_members(&self, ctx: &mut Context, input: &EmitInput<'_>) -> Vec<Emitted> {
        let storage = self.storage;
        let location = self.location.clone().without_syntax();
        let owner = SynthesizedOwner {
            name: &storage.declared.name,
            parameters: &storage.param_decls,
            location: &location,
        };
        let parameters = storage.initializer_parameters(self.captures);
        let mut functions = {
            let symbol = format!("{}.__init__", storage.declared.name);
            let frame = fieldwise_frame(ctx, input, &owner, &parameters);
            emit_frame(ctx, input, &symbol, frame)
        };
        for &member in storage.lifecycle_members() {
            let symbol = member.symbol(&storage.declared.name);
            let frame = lifecycle_frame(ctx, input, &owner, &storage.fields, member);
            functions.extend(emit_frame(ctx, input, &symbol, frame));
        }
        functions
    }

    /// The storage's `__call__`, which forwards the parameters of the closure
    /// `def` to the storage's method: the storage, `self`, then the caller's
    /// parameters, and the error slot the call raises into.
    pub fn emit_call_witness(
        &self,
        ctx: &mut Context,
        input: &EmitInput<'_>,
        def: &CheckedDef,
    ) -> Vec<Emitted> {
        let name = format!("{}.__call__", self.storage.declared.name);
        match self.call_witness(ctx, input, (name.clone(), def)) {
            Ok(frame) => frame.emit(ctx, input),
            Err(error) => vec![(name, Err(error))],
        }
    }

    /// The frame of the storage's `__call__`, `name`
    /// ([`Self::emit_call_witness`]).
    fn call_witness(
        &self,
        ctx: &Context,
        input: &EmitInput<'_>,
        (name, def): (String, &CheckedDef),
    ) -> Result<Frame, EmitError> {
        let storage = self.storage;
        let Some(method) = input.declarations.function(&storage.method) else {
            return Err(refused(&name, "call.undeclared"));
        };
        let mut names = vec!["self".to_string()];
        let mut arguments = vec![(storage.ty, storage.forwarded_receiver())];
        let parameters = def
            .params
            .iter()
            .enumerate()
            .filter(|(_, parameter)| !parameter.is_named_result());
        for (index, (position, parameter)) in parameters.enumerate() {
            let Some(ty) = def.signature.param(position).copied() else {
                return Err(refused(&name, "frame.unchecked"));
            };
            let collectors = input.declarations.collector_decls();
            let forwarded = storage.forwarded_argument(index, parameter.convention);
            names.push(parameter.name.clone());
            let ty = body_parameter_ty(ctx, parameter, ty, collectors);
            let ty = ty.map_err(|message| EmitError::Failed {
                body: name.clone(),
                message,
            })?;
            arguments.push((ty, forwarded));
        }
        let error = def
            .signature
            .effect
            .as_ref()
            .and_then(|effect| effect.error);
        Ok(Frame {
            name,
            cfg: Cfg::build_checked_fn(ctx, input.checked, &names, &[]),
            params: arguments.iter().map(|(ty, _)| *ty).collect(),
            scope: ClosureScope::default(),
            error: method
                .raises
                .then(|| error.unwrap_or_else(|| AstType::error(ctx))),
            reference_params: HashSet::new(),
            read_params: HashSet::new(),
            handle_binders: HashMap::new(),
            named_result: None,
            captures: CaptureSlots::default(),
            returns_reference: method.returns_reference,
            source: BodySource::StorageCall(StorageCall {
                method: storage.method.clone(),
                arguments,
            }),
        })
    }
}

impl Emitter<'_> {
    /// Build `call`: each slot handed to the method, at its slot of the
    /// method's layout, a `*args` collector as the spread pack, the call at
    /// the method's own compile-time parameters, a raising one's error
    /// region, and the return of its result, a reference result as the
    /// reference the call produces. No op has a location.
    pub fn storage_call(&mut self, ctx: &mut Context, call: &StorageCall) -> Result<(), EmitError> {
        let Some(method) = self.declarations.function(&call.method) else {
            return self.refuse("call.undeclared");
        };
        let mut operands = Vec::with_capacity(call.arguments.len());
        for (slot, (ty, forwarded)) in call.arguments.iter().enumerate() {
            let slot = slot as VarId;
            let ty = ty.0;
            let place = Place::root(slot, Some(ty));
            operands.push(match forwarded {
                ForwardedArgument::Owned => self.take_slot(ctx, slot, ty, UseMode::Forward)?,
                ForwardedArgument::Address(mutability) => {
                    let handle = place_handle_ty(ctx, &place, false, Some(mutability.clone()))
                        .unwrap_or_else(|| AstType::error(ctx).0);
                    self.lend_place(ctx, &place, handle)?
                }
                ForwardedArgument::Value => self.take_place(ctx, &place, ty, UseMode::Copy)?,
            });
        }
        let spread = (0..operands.len())
            .find(|slot| method.slot_parameter(*slot) == SlotParameter::Variadic);
        let arguments: Vec<_> = method
            .argument_binders()
            .map(ParamDecl::own_argument)
            .collect();
        let arguments = import_ty_args(ctx, &arguments).map_err(|error| self.failed(&error))?;
        let callee = self.applied_symbol(ctx, &call.method, arguments)?;
        let Some(called) = self.callee(ctx, &call.method)? else {
            return self.refuse("call.undeclared");
        };
        let returned = AstType(called.results.returned);
        let ty = if called.results.returns_reference {
            untracked_reference(ctx, returned, false)
        } else {
            returned
        };
        let value = self.forwarding_call(ctx, callee, operands, (spread, ty.0))?;
        let returned = (!returned.isa::<NoneType>(ctx)).then_some(value);
        let exit = ReturnOp::new(ctx, returned).get_operation();
        self.terminate(ctx, exit);
        Ok(())
    }
}
