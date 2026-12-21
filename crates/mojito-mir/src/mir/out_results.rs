//! An initializer's `out self` as its result.
//!
//! Upstream's `out` argument is the signature's result argument, never one
//! of its inputs (`Signatures.cpp`): a register-passable result of a
//! function that does not raise is returned as its value, the body holding
//! it in a local (`VarDeclKind::InitOutArg` for an initializer's), and any
//! other is a trailing `byref_result` input
//! ([`MirFunctionDeclaration::byref_result`]). An initializer's body binds
//! its `out self` in the slot after its parameters: the last parameter slot
//! when the result is passed in memory, the first local otherwise.

use crate::mir::{
    MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration, MirInstr, MirTerm, Reg,
    UseMode, instruction_regions_mut, renumber_slots,
};
use mojito_ast::ast::ArgConvention;
use mojito_checked::checked::ResultConvention;
use mojito_hir::hir::VarId;
use mojito_types::types::{Ty, TyKind};
use std::collections::HashMap;

/// The slot of the `out self` of `function`, the slot-form body lowered as
/// `name`.
///
/// It is the `byref_result` parameter when its declaration passes the
/// result in memory, else the first slot after the parameters, which every
/// exit returns. `None` for any function but an initializer, and for a
/// lowered body, which keeps no slot.
#[must_use]
pub fn out_self_slot(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> Option<VarId> {
    out_self_slot_of(name, function.n_params, &function.var_names, declarations)
}

/// [`out_self_slot`] of the body `name` whose first `params` slots of
/// those named `names` are its parameters, whichever reader lists them.
#[must_use]
pub fn out_self_slot_of(
    name: &str,
    params: usize,
    names: &[String],
    declarations: &MirDeclarations,
) -> Option<VarId> {
    if !mojito_symbol::symbol::is_initializer_symbol(name) {
        return None;
    }
    let slot = params.checked_sub(usize::from(declarations.signature(name).byref_result()))?;
    (names.get(slot).map(String::as_str) == Some("self"))
        .then(|| VarId::try_from(slot).ok())
        .flatten()
}

/// Whether `declaration`, of the function `name`, is an initializer's,
/// whose `out self` is its result: an initializer symbol
/// ([`mojito_symbol::symbol::is_initializer_symbol`]) declaring no
/// receiver.
#[must_use]
pub fn returns_out_self(name: &str, declaration: &MirFunctionDeclaration) -> bool {
    mojito_symbol::symbol::is_initializer_symbol(name) && !declaration.has_receiver
}

/// Make each initializer's `out self` its result in an artifact before
/// MIR text 1.289, which binds it as the receiver, slot 0.
///
/// The declaration then declares no receiver and returns the struct,
/// passed in memory as [`MirDeclarations::declares_register_passable`] and
/// its raising decide, and the body binds the result after its
/// parameters, forwarding it at each exit when it is returned as a value.
pub fn upgrade_initializer_results(
    functions: &mut [(String, MirFunction)],
    declarations: &mut MirDeclarations,
) {
    let bodies: HashMap<&str, usize> = functions
        .iter()
        .enumerate()
        .map(|(index, (name, _))| (name.as_str(), index))
        .collect();
    let mut upgraded = Vec::new();
    for index in 0..declarations.functions.len() {
        let declaration = &declarations.functions[index];
        if !(declaration.has_receiver
            && declaration.receiver_convention == Some(ArgConvention::Out))
        {
            continue;
        }
        let owner = mojito_symbol::symbol::split_method_symbol(&declaration.lowered_name)
            .map(|(owner, _)| owner);
        let byref_result = declaration.raises
            || !owner.is_some_and(|owner| declarations.declares_register_passable(owner));
        let body = bodies.get(declaration.lowered_name.as_str()).copied();
        let self_ty = body
            .and_then(|body| legacy_receiver_ty(&functions[body].1))
            .or_else(|| {
                let owner = declarations.structure(owner?)?;
                Some(Ty::from(TyKind::Struct(
                    mojito_types::symbol_ref::SymbolRef::new(&owner.name),
                    mojito_types::types::ParamDecl::self_arguments(&owner.param_decls),
                )))
            })
            .unwrap_or_else(Ty::self_type);
        let declaration = &mut declarations.functions[index];
        declaration.has_receiver = false;
        declaration.receiver_convention = None;
        declaration.receiver_ref = None;
        declaration.ret_ty = self_ty.clone();
        declaration.result_convention = ResultConvention::slot_if(byref_result);
        upgraded.extend(body.map(|body| (body, self_ty, byref_result)));
    }
    for (body, self_ty, byref_result) in upgraded {
        upgrade_body(&mut functions[body].1, &self_ty, byref_result);
    }
}

/// The type of the `out self` receiver `function` binds first, an older
/// artifact's: its slot's, or its entry register's pointee.
fn legacy_receiver_ty(function: &MirFunction) -> Option<Ty> {
    if function.entry_regs.is_empty() {
        return function.var_tys.get(&0).cloned();
    }
    let entry = function.entry_regs.first()?;
    function
        .reg_types
        .get(&entry.0)
        .map(|ty| crate::mir::entry_parameter_ty(ty).clone())
}

/// Move `function`'s leading `out self` after its parameters: the last
/// parameter when `byref_result`, else a local every exit returns.
fn upgrade_body(function: &mut MirFunction, self_ty: &Ty, byref_result: bool) {
    let Some(last) = function.n_params.checked_sub(1) else {
        return;
    };
    if function.entry_regs.is_empty() {
        let last = last as VarId;
        renumber_slots(function, &|var| match var {
            0 => last,
            var if var <= last => var - 1,
            var => var,
        });
        let parameters = function.n_params.min(function.var_names.len());
        function.var_names[..parameters].rotate_left(1);
        let renumber = |var: VarId| match var {
            0 => last,
            var if var <= last => var - 1,
            var => var,
        };
        function.var_tys = std::mem::take(&mut function.var_tys)
            .into_iter()
            .map(|(var, ty)| (renumber(var), ty))
            .collect();
        function.ref_bindings = std::mem::take(&mut function.ref_bindings)
            .into_iter()
            .map(renumber)
            .collect();
        if !byref_result {
            function.n_params = last as usize;
            let mut n_regs = function.n_regs;
            return_exits(
                &mut function.body,
                &mut |dest| MirInstr::UseVar {
                    dest,
                    var: last,
                    mode: UseMode::Forward,
                    constructor: None,
                },
                &mut n_regs,
                &mut function.reg_types,
                self_ty,
            );
            function.n_regs = n_regs;
        }
        return;
    }
    let receiver = function.entry_regs.remove(0);
    if byref_result {
        function.entry_regs.push(receiver);
        return;
    }
    function.n_params = last;
    function.body.instrs.insert(
        0,
        MirInstr::StackAllocation {
            dest: receiver,
            name: Some("self".to_string()),
        }
        .into(),
    );
    let mut n_regs = function.n_regs;
    return_exits(
        &mut function.body,
        &mut |dest| MirInstr::PopLoad {
            dest,
            pointer: receiver,
        },
        &mut n_regs,
        &mut function.reg_types,
        self_ty,
    );
    function.n_regs = n_regs;
}

/// Make each exit of `block` that returns nothing return the value `read`
/// defines into a fresh register typed `self_ty`. The exits are the
/// block's own and those of the region ops in it, never a `try` part's.
fn return_exits(
    block: &mut MirBlock,
    read: &mut dyn FnMut(Reg) -> MirInstr,
    n_regs: &mut u32,
    reg_types: &mut HashMap<u32, Ty>,
    self_ty: &Ty,
) {
    for instruction in &mut block.instrs {
        if !matches!(&**instruction, MirInstr::Try { .. }) {
            for region in instruction_regions_mut(instruction) {
                return_exits(region, read, n_regs, reg_types, self_ty);
            }
        }
    }
    if matches!(block.term, MirTerm::Return(None)) {
        let dest = Reg(*n_regs);
        *n_regs += 1;
        reg_types.insert(dest.0, self_ty.clone());
        block.instrs.push(read(dest).into());
        block.term = MirTerm::Return(Some(dest));
    }
}
