//! The concrete verification mode: what elaborated MIR may no longer carry.
//!
//! Parametric MIR names type and value parameters and leaves a generic call
//! to be dispatched on the erased value; elaborated MIR is one instance per
//! body, so every type is closed and every call names its target. These
//! rules reject the parametric residue; the structural rules are shared.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use crate::mir::BodySignature;
use crate::mir::text::instruction_mnemonic;
use crate::mir::visit::{
    ParamArgSite, ParamDeclSite, TySite, TypeVisitor, walk_instruction, walk_place,
};
use crate::mir::{Const, MirParamArg, MirPlace, UseMode, VarId};
use mojito_checked::checked::ComptimeSequence;
use mojito_types::mlir::storage_bits;
use mojito_types::param_expr::ParamRef;
use mojito_types::types::TyKind;

/// The concreteness findings for one function body.
///
/// A `SIMD` of a dtype no lane exists for ([`laneless_simd_lane`]) is the
/// one finding reported, alone.
///
/// A finding is a symbolic type in its signature, slots, registers, places,
/// or instructions, a compile-time parameter an instruction still declares,
/// a compile-time argument slot a call still carries, a reference slot read
/// as its handle, or compile-time control flow: a `comptime if`, a `comptime
/// for`, or a terminator of their regions. Runtime structured control flow
/// is concrete, as upstream's elaborator emits `hlcf`: the VM runs it as it
/// stands, and Pliron lowers it to LLVM blocks as `LowerControlFlow` does.
/// With the program's `declarations`, an LLVM intrinsic call's signature is
/// checked too, on the result type LLVM translation sees
/// ([`MirDeclarations::translated_type`]); the elaborator, which checks it
/// as it closes the call, passes none. `signature` is the function's.
pub fn concrete_function_findings(
    name: &str,
    function: &MirFunction,
    signature: Signature,
    declarations: Option<&MirDeclarations>,
) -> Vec<String> {
    if let Some(dtype) = laneless_simd_lane(function, signature) {
        return vec![format!(
            "MIR function '{name}' holds {}, which are not supported yet",
            mojito_types::types::laneless_simd_message(dtype)
        )];
    }
    let mut errors = Vec::new();
    let head = format!("MIR function '{name}'");
    for ty in signature.param_tys(function) {
        require_concrete_value(&head, "parameter type", &ty, &mut errors);
    }
    if signature.declaration().is_some() {
        require_concrete_value(&head, "return type", &signature.ret_ty(), &mut errors);
    }
    if let Some(ty) = signature.error_ty() {
        require_concrete_value(&head, "error type", ty, &mut errors);
    }
    let mut slots: Vec<_> = function.var_tys.iter().collect();
    slots.sort_by_key(|(slot, _)| **slot);
    for (slot, ty) in slots {
        require_concrete_value(&head, &format!("variable slot {slot}"), ty, &mut errors);
    }
    let mut registers: Vec<_> = function.reg_types.iter().collect();
    registers.sort_by_key(|(register, _)| **register);
    for (register, ty) in registers {
        require_concrete_value(&head, &format!("register r{register}"), ty, &mut errors);
    }
    concrete_block(name, function, declarations, &function.body, &mut errors);
    errors
}

/// The first laneless dtype a `SIMD` value of `function` names.
///
/// A dtype is laneless when [`Dtype::has_lane`] refuses it. The values are
/// the signature's, `signature` being the function's, and those of the
/// registers an instruction of the body defines: a register table entry no
/// instruction defines is the residue of a pruned `comptime if` branch,
/// which holds no value.
///
/// [`Dtype::has_lane`]: mojito_ast::ast::Dtype::has_lane
pub fn laneless_simd_lane(
    function: &MirFunction,
    signature: Signature,
) -> Option<mojito_ast::ast::Dtype> {
    let mut defined = Vec::new();
    crate::mir::defined_registers(&function.body, &mut defined);
    defined.sort_unstable_by_key(|register| register.0);
    signature
        .param_tys(function)
        .into_iter()
        .chain(signature.declaration().map(|_| signature.ret_ty()))
        .chain(signature.error_ty().cloned())
        .chain(
            defined
                .iter()
                .filter_map(|register| function.reg_types.get(&register.0))
                .cloned(),
        )
        .find_map(|ty| mojito_types::types::laneless_simd_dtype(&ty))
}

/// What LLVM translation rejects in a folded function body.
///
/// The pin's verifier rejects it once upstream's pipeline has folded the
/// instance: an LLVM intrinsic call whose `immarg` index
/// ([`LlvmIntrinsic::index_is_immediate`]) no `const` defines ("immarg
/// operand has non-immediate parameter"), or whose index
/// [`LlvmIntrinsic::index_error`] refuses. Only a body the post-elaboration
/// pipeline has folded answers it: before `sroa`, `mem-2-reg`, and `sccp`
/// the index is still a pack element.
///
/// It also rejects what has no LLVM type ([`has_no_llvm_type`]) yet
/// survived the pipeline, as upstream's KGEN-to-LLVM lowering does: a
/// signature that mentions one ("failed to convert func signature"), a
/// call whose result does ("failed to convert call result type"), and any
/// other value of one.
///
/// [`has_no_llvm_type`]: mojito_types::types::has_no_llvm_type
/// [`LlvmIntrinsic::index_is_immediate`]: mojito_types::llvm_intrinsic::LlvmIntrinsic::index_is_immediate
/// [`LlvmIntrinsic::index_error`]: mojito_types::llvm_intrinsic::LlvmIntrinsic::index_error
pub fn llvm_translation_findings(function: &MirFunction, signature: Signature) -> Vec<String> {
    let mut constants = HashMap::new();
    integer_constants(&function.body, &mut constants);
    let mut errors = Vec::new();
    untranslatable_values(function, signature, &mut errors);
    translation_blocks(function, &function.body, &constants, &mut errors);
    errors
}

/// The program-wide concreteness findings: every function body, and every
/// declaration the bodies are checked against. A declaration's availability
/// clauses and conformance conditions are decided when it is instantiated,
/// and an instance has no enclosing binders, so none survives. A `call`
/// names a function the program defines, as upstream's `kgen.call` names a
/// `kgen.func` symbol. A struct's member table names only lifecycle members
/// the program defines, and its witness tables, which name template members,
/// are gone.
pub(super) fn verify_concrete_program(program: &MirProgram, errors: &mut Vec<String>) {
    for (name, function) in &program.functions {
        errors.extend(concrete_function_findings(
            name,
            function,
            program.declarations.signature(name),
            Some(&program.declarations),
        ));
    }
    for declaration in &program.declarations.functions {
        let head = format!("MIR function '{}' declaration", declaration.lowered_name);
        require_no_parameters(&head, &declaration.param_decls, errors);
        if !declaration.availability.is_empty() {
            errors.push(format!("{head} still carries an availability clause"));
        }
        if let Some(enclosing) = &declaration.enclosing {
            errors.push(format!(
                "{head} is still nested in `{enclosing}`, whose binders it may name"
            ));
        }
        let types = declaration
            .param_types
            .iter()
            .chain(declaration.variadic.iter())
            .chain(declaration.kw_variadic.iter())
            .chain(std::iter::once(&declaration.ret_ty))
            .chain(declaration.error_ty.iter());
        for ty in types {
            require_concrete(&head, "signature", ty, errors);
        }
    }
    let defined: std::collections::HashSet<&str> = program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    for (name, function) in &program.functions {
        for instruction in crate::mir::nested_instructions(&function.body) {
            if let MirInstr::Call { func, .. } = instruction
                && !defined.contains(func.0.as_str())
            {
                errors.push(format!(
                    "MIR function '{name}' calls `{}`, which no program function is",
                    func.0
                ));
            }
        }
    }
    for declaration in &program.declarations.structs {
        let head = format!("MIR struct '{}' declaration", declaration.name);
        require_no_parameters(&head, &declaration.param_decls, errors);
        for (field, ty) in &declaration.fields {
            require_concrete(&head, &format!("field `{field}`"), ty, errors);
        }
        if !declaration.witness_tables.is_empty() {
            errors.push(format!(
                "{head} still carries witness tables, which elaborated MIR carries none of"
            ));
        }
        for (position, entry) in declaration.members.iter().enumerate() {
            let lifecycle = crate::mir::LIFECYCLE_MEMBERS.contains(&entry.member.as_str());
            if crate::mir::table_member(&entry.member).is_none()
                && !program
                    .declarations
                    .reached_from_type(&declaration.name, &entry.member)
            {
                errors.push(format!(
                    "{head} names `{}` as its member `{}`, which no backend reaches from its type",
                    entry.symbol, entry.member
                ));
            } else if lifecycle
                && declaration.members[..position]
                    .iter()
                    .any(|known| known.member == entry.member)
            {
                errors.push(format!(
                    "{head} names `{}` as a second `{}`",
                    entry.symbol, entry.member
                ));
            } else if !defined.contains(entry.symbol.as_str()) {
                errors.push(format!(
                    "{head} names `{}` as its `{}`, which the program does not define",
                    entry.symbol, entry.member
                ));
            }
        }
        errors.extend(
            declaration
                .conformances
                .iter()
                .chain(&declaration.declared)
                .filter(|row| {
                    row.conditions.iter().any(|condition| {
                        !matches!(condition, mojito_types::types::GenericConstraint::Bool(_))
                    })
                })
                .map(|row| {
                    format!(
                        "{head} still carries a condition on its `{}` conformance",
                        row.trait_name
                    )
                }),
        );
    }
}

/// [`require_concrete`] for the type of a value — a parameter, a result, a
/// variable slot, or a register — which a generic callable is not: it is a
/// compile-time carrier with no runtime ABI, though a parametric function
/// type closed over its own binders is a concrete type argument
/// (`OptionalReg[G]`, a `Pointer[G]` element, an instruction's operand).
fn require_concrete_value(head: &str, role: &str, ty: &Ty, errors: &mut Vec<String>) {
    if matches!(ty.kind(), TyKind::GenericFunc(_)) && !ty.is_runtime_function() {
        errors.push(format!(
            "{head} {role} keeps symbolic type `{ty}` in elaborated MIR"
        ));
        return;
    }
    require_concrete(head, role, ty, errors);
}

/// Report `ty` where it is a type only parametric MIR may name — one an
/// instantiation has yet to resolve
/// ([`mojito_types::types::is_elaborated_symbolic`]) — or a
/// compile-time-only one.
fn require_concrete(head: &str, role: &str, ty: &Ty, errors: &mut Vec<String>) {
    if mojito_types::types::is_elaborated_symbolic(ty) {
        errors.push(format!(
            "{head} {role} keeps symbolic type `{ty}` in elaborated MIR"
        ));
    }
    // A raw parameter list is compile-time data: no run-time value holds one.
    if mojito_types::types::mentions(ty, &|ty| matches!(ty.kind(), TyKind::ParamList(_))) {
        errors.push(format!(
            "{head} {role} holds the compile-time-only raw parameter list type `{ty}`"
        ));
    }
    // A trait or a type is a compile-time value: no run-time value holds
    // one. A generator is not in that list: upstream's `!kgen.generator` is
    // a trivial register type whose value holds nothing. Nor is an
    // attribute or a KGEN string: elaborated MIR may hold one, and LLVM
    // translation decides.
    if mojito_types::types::mentions(ty, &mojito_types::types::is_metatype) {
        errors.push(format!(
            "{head} {role} holds the compile-time-only metatype `{ty}`"
        ));
    }
}

fn require_no_parameters(head: &str, parameters: &[ParamDecl], errors: &mut Vec<String>) {
    if let Some(parameter) = parameters.first() {
        errors.push(format!(
            "{head} keeps compile-time parameter `{}` in elaborated MIR",
            parameter.name()
        ));
    }
}

fn concrete_block(
    name: &str,
    function: &MirFunction,
    declarations: Option<&MirDeclarations>,
    block: &MirBlock,
    errors: &mut Vec<String>,
) {
    let head = format!("MIR function '{name}'");
    for instruction in &block.instrs {
        let regions = crate::mir::instruction_regions(instruction);
        if !regions.is_empty() {
            match &**instruction {
                MirInstr::ComptimeIf { values, .. } => errors.push(format!(
                    "{head} keeps a compile-time branch on `{values:?}` in elaborated MIR"
                )),
                MirInstr::ComptimeFor { binder, .. } => errors.push(format!(
                    "{head} keeps a compile-time loop over `{binder}` in elaborated MIR"
                )),
                _ => require_core(&head, function, declarations, instruction, errors),
            }
            for region in regions {
                concrete_block(name, function, declarations, region, errors);
            }
            continue;
        }
        concrete_instruction(&head, function, declarations, instruction, errors);
        reference_read(&head, function, instruction, errors);
        bitcast_width(&head, function, instruction, errors);
        concrete_llvm_intrinsic(&head, function, declarations, instruction, errors);
        concrete_atomic(&head, instruction, errors);
        concrete_external_call(&head, function, instruction, errors);
    }
    if matches!(
        block.term,
        MirTerm::ComptimeYield(_) | MirTerm::ComptimeBreak(_) | MirTerm::ComptimeContinue(_)
    ) {
        errors.push(format!(
            "{head} keeps the region terminator `{}` in elaborated MIR",
            crate::mir::text::terminator_mnemonic(&block.term)
        ));
    }
}

/// Refuse an op with no core row ([`crate::mir::core::instruction_row`]):
/// no backend implements it. With the
/// program's `declarations`, a copy naming no constructor is refused too
/// where its copy runs code ([`crate::mir::core::copy_typing_violation`]).
fn require_core(
    head: &str,
    function: &MirFunction,
    declarations: Option<&MirDeclarations>,
    instruction: &MirInstr,
    errors: &mut Vec<String>,
) {
    if let Some(violation) = declarations.and_then(|declarations| {
        crate::mir::core::copy_typing_violation(instruction, function, declarations)
    }) {
        errors.push(format!(
            "{head} keeps a `{}` of {violation} in elaborated MIR",
            instruction_mnemonic(instruction)
        ));
    }
    if crate::mir::core::instruction_row(instruction).is_none() {
        errors.push(format!(
            "{head} keeps `{}`, which is no core op, in elaborated MIR",
            instruction_mnemonic(instruction)
        ));
    }
    if let Some(violation) =
        crate::mir::core::lane_typing_violation(instruction, &function.reg_types)
    {
        errors.push(format!(
            "{head} keeps a `{}` over {violation} in elaborated MIR",
            instruction_mnemonic(instruction)
        ));
    }
}

fn require_known_alternative(
    head: &str,
    index: &mojito_types::types::VariantIndex,
    errors: &mut Vec<String>,
) {
    if index.is_symbolic() {
        errors.push(format!(
            "{head} keeps the symbolic Variant alternative `{index}` in elaborated MIR"
        ));
    }
}

/// The op rules of elaborated MIR, then every site of the instruction
/// through [`ConcreteCx`].
fn concrete_instruction(
    head: &str,
    function: &MirFunction,
    declarations: Option<&MirDeclarations>,
    instruction: &MirInstr,
    errors: &mut Vec<String>,
) {
    if let Some(flag) = instruction.fastmath()
        && !matches!(flag, Const::Value(CtValue::MlirAttr(attribute))
            if mojito_types::mlir::is_fastmath_attribute(attribute))
    {
        errors.push(format!(
            "{head} keeps the fast-math flag `{flag:?}`, no closed `#pop.fmf<flag>` attribute, \
             in elaborated MIR"
        ));
    }
    match instruction {
        MirInstr::Rebind { .. } => {
            errors.push(format!("{head} keeps a value rebind in elaborated MIR"));
        }
        MirInstr::ComptimeAssert { value, .. } => {
            errors.push(format!(
                "{head} keeps a compile-time assertion of `{value:?}` in elaborated MIR"
            ));
        }
        // The elaborator expands a concatenation once its operands' lengths
        // are bound, as upstream's `LowerCallingConventions` expands
        // `kgen.struct.concat`.
        MirInstr::ConcatRefPack { .. } | MirInstr::StructConcat { .. } => {
            errors.push(format!(
                "{head} keeps the concatenation `{}` in elaborated MIR",
                instruction_mnemonic(instruction)
            ));
        }
        MirInstr::KeepAlive { .. }
        | MirInstr::EstablishLoans { .. }
        | MirInstr::InvalidateInteriors { .. }
        | MirInstr::MarkInitialized { .. }
        | MirInstr::MarkDestroyed { .. } => {
            errors.push(format!(
                "{head} keeps the lifetime marker `{}` in elaborated MIR",
                instruction_mnemonic(instruction)
            ));
        }
        // The elaborator writes every drop as the destructor calls of its
        // value's parts, upstream's destructor calls, and erases one that
        // runs no code.
        MirInstr::DropVar { destructor, .. }
        | MirInstr::Drop { destructor, .. }
        | MirInstr::DropPlace { destructor, .. } => errors.push(format!(
            "{head} keeps the drop `{}`{} in elaborated MIR",
            instruction_mnemonic(instruction),
            destructor
                .as_ref()
                .map_or_else(String::new, |destructor| format!(" naming `{destructor}`"))
        )),
        // Upstream has no method-call op: its method call is a `kgen.call`
        // of the method, the receiver its operand 0.
        MirInstr::MethodCall {
            method, resolved, ..
        } => errors.push(format!(
            "{head} keeps the method call `{method}`{}, which elaboration names as the call of its method",
            resolved
                .as_ref()
                .map_or_else(String::new, |resolved| format!(" of `{resolved}`"))
        )),
        // An instance's witnesses fold: upstream's elaborator makes each
        // `kgen.call_param` of a `#kgen.get_witness` the `kgen.call` of the
        // member the conformance records.
        MirInstr::CallParam { callee, .. } => errors.push(format!(
            "{head} keeps the witness call of `{}` through `{}` at `{}`, which elaboration names as the call of its member",
            callee.method(),
            callee.trait_name,
            callee.ty
        )),
        // Upstream's subscript is the `kgen.call` of its accessor, the
        // receiver its operand 0.
        MirInstr::Index { call: Some(_), .. }
        | MirInstr::MultiIndex { .. }
        | MirInstr::MultiSet { .. } => errors.push(format!(
            "{head} keeps the subscript `{}`{}, which elaboration names as the call of its accessor",
            instruction_mnemonic(instruction),
            crate::mir::instruction_subscript_call(instruction)
                .map_or_else(String::new, |call| format!(" of `{}`", call.target))
        )),
        MirInstr::MakeSimd { dtype, width, .. }
        | MirInstr::SimdCast { dtype, width, .. }
        | MirInstr::SimdBitcast { dtype, width, .. }
            if dtype.is_symbolic() || width.is_symbolic() =>
        {
            errors.push(format!(
                "{head} keeps the symbolic vector slots `SIMD[{dtype}, {width}]` in elaborated MIR"
            ));
        }
        _ => require_core(head, function, declarations, instruction, errors),
    }
    let mut cx = ConcreteCx {
        head,
        errors,
        family: Family::Other,
        slots_reported: false,
    };
    let Ok(()) = cx.visit_instruction(instruction);
}

/// A reference slot is read by a whole-root `LoadPlace`, which yields its
/// referent, as lowering types it and both backends execute it. An instance
/// keeps the generic register types, so a load typed as the handle, or a
/// `UseVar` copy of the handle, is a type re-derived from the slot rather
/// than substituted. A referent that is itself a reference loads a handle
/// legitimately; a borrow addresses the slot, so it is not a read. A move
/// transfers the handle, so its register is typed as a reference to the
/// slot's referent: a move into a register typed as the referent would hand
/// the handle to consumers that read it as the value.
fn reference_read(
    head: &str,
    function: &MirFunction,
    instruction: &MirInstr,
    errors: &mut Vec<String>,
) {
    let referent_of = |slot: &VarId| {
        function
            .var_tys
            .get(slot)
            .filter(|_| function.binds_reference(*slot))
            .and_then(reference_record)
            .map(|reference| reference.referent.clone())
    };
    match instruction {
        MirInstr::LoadPlace { dest, place }
            if place.proj.is_empty()
                && referent_of(&place.root)
                    .is_some_and(|referent| !matches!(referent.kind(), TyKind::Ref(_)))
                && function
                    .reg_types
                    .get(&dest.0)
                    .is_some_and(|ty| matches!(ty.kind(), TyKind::Ref(_))) =>
        {
            errors.push(format!(
                "{head} loads the handle of reference slot ${} instead of its referent",
                place.root
            ));
        }
        MirInstr::UseVar {
            var,
            mode: UseMode::Copy,
            ..
        } if referent_of(var).is_some() => errors.push(format!(
            "{head} copies reference slot ${var} by `UseVar`; a reference binding is read by `LoadPlace`"
        )),
        MirInstr::UseVar {
            dest,
            var,
            mode: UseMode::Move,
            ..
        } => {
            let Some(referent) = referent_of(var) else {
                return;
            };
            let Some(dest_ty) = function.reg_types.get(&dest.0) else {
                return;
            };
            let holds_handle = matches!(
                dest_ty.kind(),
                TyKind::Ref(reference) if reference.referent == referent
            );
            if !holds_handle {
                errors.push(format!(
                    "{head} moves reference slot ${var} into register %{} typed `{dest_ty}`; a \
                     moved reference handle keeps its reference type",
                    dest.0
                ));
            }
        }
        _ => {}
    }
}

/// `pop.bitcast`'s verifier over a closed `simd.bitcast`: the bits are
/// kept. It runs on elaborated MIR, after the instance's compile-time
/// assertions (`bitcast`'s own among them) are judged, as the pin verifies
/// the op after instantiation.
fn bitcast_width(
    head: &str,
    function: &MirFunction,
    instruction: &MirInstr,
    errors: &mut Vec<String>,
) {
    let MirInstr::SimdBitcast {
        value,
        dtype,
        width,
        ..
    } = instruction
    else {
        return;
    };
    let source = function
        .reg_types
        .get(&value.0)
        .and_then(|ty| mojito_types::types::kgen_simd_slots(ty.kind()));
    if let (Some(dtype), Some(width), Some((source_dtype, source_width))) =
        (dtype.known(), width.known(), source)
        && let (Some(source_dtype), Some(source_width)) =
            (source_dtype.known(), source_width.known())
        && storage_bits(source_dtype, source_width) != storage_bits(dtype, width)
    {
        errors.push(format!(
            "{head}: 'pop.bitcast' op input type `SIMD[{}, {source_width}]` and result type \
             `SIMD[{}, {width}]` are cast incompatible",
            source_dtype.name(),
            dtype.name()
        ));
    }
}

/// An atomic op as elaborated MIR carries it: its orderings closed
/// `#pop.atomic_ordering<…>` attributes the op takes
/// ([`mojito_types::mlir::AtomicOp::ordering_error`]) and its scope a
/// closed `!kgen.string`.
fn concrete_atomic(head: &str, instruction: &MirInstr, errors: &mut Vec<String>) {
    use mojito_types::ct::CtValue;
    use mojito_types::mlir::AtomicOrdering;
    let MirInstr::Atomic {
        op,
        ordering,
        failure_ordering,
        syncscope,
        ..
    } = instruction
    else {
        return;
    };
    let closed = |constant: &Const| match constant {
        Const::Value(CtValue::MlirAttr(attribute)) => AtomicOrdering::parse(attribute),
        _ => None,
    };
    let Some(success) = closed(ordering) else {
        errors.push(format!(
            "{head} keeps the ordering `{ordering:?}` of '{}' in elaborated MIR",
            op.name()
        ));
        return;
    };
    let failure = failure_ordering.as_ref().map(closed);
    if let (Some(constant), Some(None)) = (failure_ordering, failure) {
        errors.push(format!(
            "{head} keeps the failure ordering `{constant:?}` of '{}' in elaborated MIR",
            op.name()
        ));
        return;
    }
    let failure = failure.flatten();
    if let Some(scope) = syncscope
        && !matches!(scope, Const::Value(CtValue::KgenString(_)))
    {
        errors.push(format!(
            "{head} keeps the scope `{scope:?}` of '{}' in elaborated MIR",
            op.name()
        ));
    }
    if let Some(reason) = op.ordering_error(success, failure, syncscope.is_some()) {
        errors.push(format!("{head}: {reason}"));
    }
}

/// An external call as elaborated MIR carries it: each operand's type one
/// its C parameter takes and the destination's, when it has one, one its
/// C result returns, as the check typed the call.
fn concrete_external_call(
    head: &str,
    function: &MirFunction,
    instruction: &MirInstr,
    errors: &mut Vec<String>,
) {
    use mojito_types::ffi;
    let MirInstr::ExternalCall { dest, symbol, args } = instruction else {
        return;
    };
    let Some(row) = ffi::callee(symbol) else {
        return;
    };
    for (index, arg) in args.iter().enumerate() {
        if let (Some(kind), Some(ty)) = (row.param(index), function.reg_types.get(&arg.0))
            && !ffi::accepts_arg(kind, ty)
        {
            errors.push(format!(
                "{head}: external_call of '{symbol}' passes {ty} as argument {}, \
                 where it takes {}",
                index + 1,
                kind.describe()
            ));
        }
    }
    if let Some(ty) = dest.and_then(|dest| function.reg_types.get(&dest.0))
        && !ffi::accepts_ret(row.ret, ty)
    {
        errors.push(format!(
            "{head}: external_call of '{symbol}' returns {}, not {ty}",
            row.ret.describe()
        ));
    }
}

/// An LLVM intrinsic call as elaborated MIR carries it: its name and
/// side-effect flag closed, the name in the table, no pack spread, and,
/// given the program's `declarations`, its register types a signature the
/// intrinsic takes (a void one when it yields nothing), as LLVM
/// translation checks a reached call.
fn concrete_llvm_intrinsic(
    head: &str,
    function: &MirFunction,
    declarations: Option<&MirDeclarations>,
    instruction: &MirInstr,
    errors: &mut Vec<String>,
) {
    let MirInstr::CallLlvmIntrinsic {
        dest,
        intrinsic,
        has_side_effect,
        args,
        spread,
    } = instruction
    else {
        return;
    };
    if spread.is_some() {
        errors.push(format!(
            "{head} keeps an LLVM intrinsic call's pack spread in elaborated MIR"
        ));
    }
    if !matches!(
        has_side_effect,
        Const::Value(mojito_types::ct::CtValue::Bool(_))
    ) {
        errors.push(format!(
            "{head} keeps the side-effect flag `{has_side_effect:?}` of an LLVM intrinsic call in \
             elaborated MIR"
        ));
    }
    let Some(called) = intrinsic.llvm_intrinsic() else {
        errors.push(format!(
            "{head} calls `{intrinsic:?}`, which is no LLVM intrinsic Mojito computes"
        ));
        return;
    };
    let ty = |reg: &Reg| function.reg_types.get(&reg.0).cloned();
    if let Some(declarations) = declarations
        && let Some(result) = dest.as_ref().map_or_else(|| Some(Ty::none()), ty)
        && let Some(operands) = args.iter().map(ty).collect::<Option<Vec<_>>>()
        && let Some(reason) =
            called.signature_error(&declarations.translated_intrinsic_type(&result), &operands)
    {
        errors.push(format!("{head}: {reason}"));
    }
}

/// [`llvm_translation_findings`] over `blocks` and the regions they hold.
fn untranslatable_values(function: &MirFunction, signature: Signature, errors: &mut Vec<String>) {
    if signature
        .param_tys(function)
        .iter()
        .chain(signature.declaration().map(|_| signature.ret_ty()).as_ref())
        .any(is_untranslatable)
    {
        errors.push("failed to convert func signature".to_string());
    }
    let mut call_results = HashMap::new();
    for instruction in crate::mir::nested_instructions(&function.body) {
        match instruction {
            MirInstr::Call { dest, func, .. } => {
                call_results.insert(dest.0, format!("'{}'", func.0));
            }
            MirInstr::CallIndirect { dest, .. } => {
                call_results.insert(dest.0, "indirect call".to_string());
            }
            _ => {}
        }
    }
    let mut defined = Vec::new();
    crate::mir::defined_registers(&function.body, &mut defined);
    for reg in defined {
        let Some(ty) = function
            .reg_types
            .get(&reg.0)
            .filter(|ty| is_untranslatable(ty))
        else {
            continue;
        };
        errors.push(match call_results.get(&reg.0) {
            Some(callee) => format!("{callee}: failed to convert call result type"),
            None => format!(
                "failed to legalize operation defining %r{} of type `{ty}`",
                reg.0
            ),
        });
    }
    for (var, ty) in &function.var_tys {
        if is_untranslatable(ty) {
            errors.push(format!("failed to legalize slot {var} of type `{ty}`"));
        }
    }
}

fn translation_blocks(
    function: &MirFunction,
    block: &MirBlock,
    constants: &HashMap<u32, i128>,
    errors: &mut Vec<String>,
) {
    for instruction in &block.instrs {
        for region in crate::mir::instruction_regions(instruction) {
            translation_blocks(function, region, constants, errors);
        }
        if let MirInstr::SourceLoc { dest, .. } = &**instruction {
            errors.push(format!(
                "r{}: a `kgen.source_loc` the driver did not resolve",
                dest.0
            ));
            continue;
        }
        let MirInstr::CallLlvmIntrinsic {
            dest,
            intrinsic,
            args,
            ..
        } = &**instruction
        else {
            continue;
        };
        let ty = |reg: &Reg| function.reg_types.get(&reg.0).cloned();
        let operands: Vec<_> = args
            .iter()
            .map(|reg| (ty(reg), constants.get(&reg.0).copied()))
            .collect();
        errors.extend(llvm_index_finding(
            intrinsic,
            dest.as_ref().and_then(ty).as_ref(),
            &operands,
        ));
    }
}

/// Record in `constants` the integer each `const` of one integer lane in
/// `blocks` and the regions they hold defines, by register number.
fn integer_constants(block: &MirBlock, constants: &mut HashMap<u32, i128>) {
    for instruction in &block.instrs {
        for region in crate::mir::instruction_regions(instruction) {
            integer_constants(region, constants);
        }
        let MirInstr::Const { dest, k } = &**instruction else {
            continue;
        };
        constants.extend(integer_constant(k).map(|value| (dest.0, value)));
    }
}

/// The instruction a site sits in, as far as the role of its finding
/// depends on it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    Indirect,
    Method,
    Subscript,
    /// A `const` or a parameter list address.
    Constant,
    /// An array element read or replacement, or a literal struct's element
    /// read, at a constant index.
    ArrayIndex,
    SourceLoc,
    Other,
}

impl Family {
    const fn of(instruction: &MirInstr) -> Self {
        match instruction {
            MirInstr::CallIndirect { .. } => Self::Indirect,
            MirInstr::MethodCall { .. } | MirInstr::CallParam { .. } => Self::Method,
            MirInstr::Index { .. } | MirInstr::MultiIndex { .. } | MirInstr::MultiSet { .. } => {
                Self::Subscript
            }
            MirInstr::Const { .. } | MirInstr::GlobalConstant { .. } => Self::Constant,
            MirInstr::ArrayGet { .. }
            | MirInstr::ArrayReplace { .. }
            | MirInstr::StructExtract { .. } => Self::ArrayIndex,
            MirInstr::SourceLoc { .. } => Self::SourceLoc,
            _ => Self::Other,
        }
    }

    /// The role a finding spells for a type at `site` of this instruction.
    fn ty_role(self, site: TySite) -> String {
        match (site, self) {
            (TySite::Slot(slot), _) => format!("variable slot {slot}"),
            (TySite::Register(register), _) => format!("register r{register}"),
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
    const fn argument_role(self) -> &'static str {
        match self {
            Self::Indirect => "callable argument",
            _ => "instantiated argument",
        }
    }
}

/// The sites of one instruction, each held to what elaborated MIR may
/// carry there.
struct ConcreteCx<'a> {
    head: &'a str,
    errors: &'a mut Vec<String>,
    family: Family,
    /// Whether the instruction's compile-time argument slots are reported.
    slots_reported: bool,
}

impl TypeVisitor for ConcreteCx<'_> {
    type Error = std::convert::Infallible;

    fn visit_instruction(&mut self, instruction: &MirInstr) -> Result<(), Self::Error> {
        self.family = Family::of(instruction);
        self.slots_reported = false;
        if let MirInstr::MakeClosure {
            function,
            arguments,
            ..
        } = instruction
            && !arguments.is_empty()
        {
            self.errors.push(format!(
                "{} keeps the unelaborated closure instance of `{function}` in elaborated MIR",
                self.head
            ));
        }
        walk_instruction(self, instruction)
    }

    /// A place's sites, and its rebind step, which no instance keeps.
    fn visit_place(&mut self, place: &MirPlace) -> Result<(), Self::Error> {
        walk_place(self, place)?;
        for _ in place
            .proj
            .iter()
            .filter(|step| matches!(step, Proj::Rebind))
        {
            self.errors.push(format!(
                "{} keeps a rebound place in elaborated MIR",
                self.head
            ));
        }
        Ok(())
    }

    /// Every type but a SIMD instruction's slots, which their op's own rule
    /// rejects.
    fn visit_ty(&mut self, ty: &Ty, site: TySite) -> Result<(), Self::Error> {
        if !matches!(site, TySite::VectorSlots) {
            require_concrete(self.head, &self.family.ty_role(site), ty, self.errors);
        }
        Ok(())
    }

    fn visit_ty_arg(&mut self, arg: &TyArg) -> Result<(), Self::Error> {
        let role = self.family.argument_role();
        match arg {
            TyArg::Ty(ty) => require_concrete(self.head, role, ty, self.errors),
            arg if arg.is_elaborated_symbolic() => {
                self.errors.push(format!(
                    "{} {role} keeps the symbolic parameter value `{arg}` in elaborated MIR",
                    self.head
                ));
            }
            TyArg::Val(_) | TyArg::Origin(..) => {}
        }
        Ok(())
    }

    fn visit_variant_alternatives(&mut self, alternatives: &[Ty]) -> Result<(), Self::Error> {
        for ty in alternatives {
            require_concrete(self.head, "variant alternative", ty, self.errors);
        }
        Ok(())
    }

    fn visit_variant_index(
        &mut self,
        index: &mojito_types::types::VariantIndex,
    ) -> Result<(), Self::Error> {
        require_known_alternative(self.head, index, self.errors);
        Ok(())
    }

    fn visit_field_index(
        &mut self,
        index: &mojito_types::types::FieldIndex,
    ) -> Result<(), Self::Error> {
        if index.is_symbolic() {
            self.errors.push(format!(
                "{} keeps the symbolic field index `{index}` in elaborated MIR",
                self.head
            ));
        }
        Ok(())
    }

    fn visit_field_step(&mut self, step: &Proj, _: Option<&Ty>) -> Result<(), Self::Error> {
        if let Proj::FieldAt(index) = step {
            self.errors.push(format!(
                "{} keeps the symbolic field step `{index}` in elaborated MIR",
                self.head
            ));
        }
        Ok(())
    }

    fn visit_lane_mask(&mut self, mask: &mojito_types::types::LaneMask) -> Result<(), Self::Error> {
        if mask.is_symbolic() {
            self.errors.push(format!(
                "{} keeps the symbolic lane mask `{mask}` in elaborated MIR",
                self.head
            ));
        }
        Ok(())
    }

    /// A concrete call has no parameter list: its compile-time arguments
    /// are attributes its instantiated arguments carry, and none has a
    /// run-time register.
    fn visit_param_arg(&mut self, _: &MirParamArg, _: ParamArgSite) -> Result<(), Self::Error> {
        if !self.slots_reported {
            self.slots_reported = true;
            self.errors.push(format!(
                "{} keeps compile-time argument slots in elaborated MIR",
                self.head
            ));
        }
        Ok(())
    }

    fn visit_param_decls(
        &mut self,
        decls: &[ParamDecl],
        _: ParamDeclSite,
    ) -> Result<(), Self::Error> {
        require_no_parameters(self.head, decls, self.errors);
        Ok(())
    }

    /// A parameter constant an instance has not folded. A fast-math flag,
    /// an LLVM intrinsic's operands, and the compile-time ops are judged by
    /// their op's own rule.
    fn visit_constant(&mut self, constant: &Const) -> Result<(), Self::Error> {
        let head = self.head;
        match (self.family, constant) {
            (Family::Constant, Const::Param(value)) => self.errors.push(format!(
                "{head} keeps the parameter constant `{value}` in elaborated MIR"
            )),
            (Family::Constant, Const::FunctionInstance { function, .. }) => {
                self.errors.push(format!(
                    "{head} keeps the unelaborated instance of `{function}` in elaborated MIR"
                ));
            }
            (_, Const::Value(CtValue::Tuple(items)))
                if items.iter().any(
                    |item| matches!(item, CtValue::FuncSymbol(function) if !function.is_bare()),
                ) =>
            {
                self.errors.push(format!(
                    "{head} keeps an unelaborated specialization in a callable pack in elaborated MIR"
                ));
            }
            (Family::ArrayIndex, Const::Param(index)) => self.errors.push(format!(
                "{head} keeps the parameter array index `{index}` in elaborated MIR"
            )),
            (Family::SourceLoc, Const::Param(count)) => self.errors.push(format!(
                "{head} keeps the parameter inline count `{count}` in elaborated MIR"
            )),
            _ => {}
        }
        Ok(())
    }

    /// A constructed type parameter and a `comptime for` binder: their ops
    /// are rejected whole.
    fn visit_param_ref(&mut self, _: &ParamRef) -> Result<(), Self::Error> {
        Ok(())
    }

    fn visit_sequence(&mut self, _: &ComptimeSequence) -> Result<(), Self::Error> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::{MirFunctionDeclaration, MirPlace, MirTerm, Reg};
    use mojito_types::origin::{Mutability, Origin, RefTy};
    use mojito_types::symbol_ref::SymbolRef;

    fn ref_int() -> Ty {
        TyKind::Ref(RefTy {
            referent: Ty::int(),
            origin: Origin::Untracked { mutable: true },
            mutability: Mutability::Mutable,
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        })
        .into()
    }

    fn function_with(instruction: MirInstr, dest_ty: Ty) -> MirFunction {
        MirFunction {
            body: MirBlock {
                instrs: vec![instruction.into()],
                term: MirTerm::TryYield(Vec::new()),
            },
            n_regs: 1,
            n_vars: 1,
            var_names: vec!["r".to_string()],
            n_params: 0,
            ref_bindings: std::collections::BTreeSet::from([0]),
            var_tys: HashMap::from([(0, ref_int())]),
            error_slot: None,
            entry_regs: Vec::new(),
            spans: crate::mir::SpanTable(HashMap::new()),
            reg_types: HashMap::from([(0, dest_ty)]),
            removed_params: Vec::new(),
            callee_removed_params: Vec::new(),
            callee_removed_args: Vec::new(),
            removed_args: Vec::new(),
            fresh_splices: Vec::new(),
        }
    }

    fn load(dest_ty: Ty) -> Vec<String> {
        let instruction = MirInstr::LoadPlace {
            dest: Reg(0),
            place: MirPlace::root(0, Some(ref_int())),
        };
        concrete_function_findings(
            "f",
            &function_with(instruction, dest_ty),
            Signature::undeclared(),
            None,
        )
    }

    fn use_var(mode: UseMode) -> Vec<String> {
        let instruction = MirInstr::UseVar {
            dest: Reg(0),
            var: 0,
            mode,
            constructor: None,
        };
        concrete_function_findings(
            "f",
            &function_with(instruction, ref_int()),
            Signature::undeclared(),
            None,
        )
    }

    #[test]
    fn whole_root_load_of_reference_slot_reads_referent() {
        assert!(load(Ty::int()).is_empty());
        let findings = load(ref_int());
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("loads the handle of reference slot $0"));
    }

    #[test]
    fn lifetime_markers_are_refused_in_elaborated_mir() {
        let markers = [
            MirInstr::KeepAlive { var: 0 },
            MirInstr::EstablishLoans {
                reference: 0,
                loans: Vec::new(),
                marker: Reg(0),
                dest_interior: None,
            },
            MirInstr::InvalidateInteriors {
                base: crate::mir::MirInteriorOrigin {
                    root: 0,
                    path: Vec::new(),
                },
                except: None,
                include_base_generation: false,
                marker: Reg(0),
            },
            MirInstr::MarkInitialized {
                place: crate::mir::MirPlace::root(0, None),
            },
            MirInstr::MarkDestroyed {
                place: crate::mir::MirPlace::root(0, None),
            },
        ];
        for (marker, mnemonic) in markers.into_iter().zip([
            "lifetime.keep_alive",
            "loans.establish",
            "interiors.invalidate",
            "ownership.mark_initialized",
            "ownership.mark_destroyed",
        ]) {
            let findings = concrete_function_findings(
                "f",
                &function_with(marker, Ty::none()),
                Signature::undeclared(),
                None,
            );
            assert_eq!(findings.len(), 1, "{findings:?}");
            assert!(findings[0].contains(&format!("keeps the lifetime marker `{mnemonic}`")));
        }
    }

    #[test]
    fn a_drop_named_or_not_is_refused_in_elaborated_mir() {
        let named = Some(SymbolRef::new("S.__deinit__"));
        for drop in [
            MirInstr::DropVar {
                var: 0,
                destructor: None,
            },
            MirInstr::Drop {
                reg: Reg(0),
                destructor: named,
            },
            MirInstr::DropPlace {
                place: MirPlace::root(0, Some(ref_int())),
                destructor: None,
            },
        ] {
            let findings = concrete_function_findings(
                "f",
                &function_with(drop, Ty::int()),
                Signature::undeclared(),
                None,
            );
            assert!(
                findings
                    .iter()
                    .any(|finding| finding.contains("keeps the drop")),
                "{findings:?}"
            );
        }
    }

    #[test]
    fn reference_slot_is_never_copied_by_use_var() {
        let findings = use_var(UseMode::Copy);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("copies reference slot $0 by `UseVar`"));
        assert!(use_var(UseMode::Move).is_empty());
    }

    #[test]
    fn moved_reference_slot_keeps_its_reference_type() {
        let instruction = MirInstr::UseVar {
            dest: Reg(0),
            var: 0,
            mode: UseMode::Move,
            constructor: None,
        };
        let findings = concrete_function_findings(
            "f",
            &function_with(instruction, Ty::int()),
            Signature::undeclared(),
            None,
        );
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("moves reference slot $0 into register %0"));
    }

    #[test]
    fn runtime_structure_is_concrete() {
        let arm = |term| MirBlock {
            instrs: Vec::new(),
            term,
        };
        let function = function_with(
            MirInstr::If {
                results: Vec::new(),
                cond: Reg(0),
                then: Box::new(arm(MirTerm::Yield(Vec::new()))),
                elifs: Vec::new(),
                else_args: Vec::new(),
                orelse: Box::new(arm(MirTerm::Yield(Vec::new()))),
            },
            Ty::bool(),
        );
        assert!(
            concrete_function_findings("f", &function, Signature::undeclared(), None).is_empty()
        );
    }

    fn attribute_constant(dest_ty: Ty) -> MirFunction {
        let instruction = MirInstr::Const {
            dest: Reg(0),
            k: Const::Value(CtValue::MlirAttr("#pop.fmf<fast>".to_string())),
        };
        function_with(instruction, dest_ty)
    }

    #[test]
    fn attribute_valued_function_is_concrete_but_not_translatable() {
        let function = attribute_constant(TyKind::KgenDeferred.into());
        let declaration =
            MirFunctionDeclaration::positional("attr", [], TyKind::KgenDeferred.into());
        let signature = Signature::of(Some(&declaration));
        let findings = concrete_function_findings("attr", &function, signature, None);
        assert!(findings.is_empty(), "{findings:?}");
        let findings = llvm_translation_findings(&function, signature);
        assert!(
            findings.contains(&"failed to convert func signature".to_string()),
            "{findings:?}"
        );
    }

    #[test]
    fn surviving_attribute_value_is_not_translatable() {
        let findings = llvm_translation_findings(
            &attribute_constant(TyKind::KgenDeferred.into()),
            Signature::undeclared(),
        );
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("failed to legalize operation defining %r0"));
    }

    #[test]
    fn attribute_constant_is_read_at_an_attribute_type() {
        let declarations = MirDeclarations::default();
        let findings =
            super::super::verify_function_in("f", &attribute_constant(Ty::int()), &declarations);
        assert!(
            findings
                .iter()
                .any(|finding| finding
                    .contains("attribute constant `#pop.fmf<fast>` is read at `Int`")),
            "{findings:?}"
        );
        let findings = super::super::verify_function_in(
            "f",
            &attribute_constant(TyKind::KgenDeferred.into()),
            &declarations,
        );
        assert!(
            !findings
                .iter()
                .any(|finding| finding.contains("attribute constant")),
            "{findings:?}"
        );
    }

    /// A type naming the binder `T` of `g`, which no declaration of `f`
    /// encloses.
    fn foreign_param() -> Ty {
        TyKind::Param {
            binder: ParamRef {
                id: mojito_types::param_expr::ParamId::new("g", 0),
                name: "T".into(),
            },
            bounds: Vec::new(),
            callable_bound: None,
            trait_param: None,
        }
        .into()
    }

    fn reference_to(referent: Ty) -> RefTy {
        RefTy {
            referent,
            origin: Origin::Untracked { mutable: false },
            mutability: Mutability::Immutable,
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        }
    }

    /// A method call returning a reference to `referent`, with `slots` for
    /// its bracket arguments and `decls` for its contract.
    fn method_call(referent: Ty, slots: Vec<MirParamArg>, decls: Vec<ParamDecl>) -> MirInstr {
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
    fn subscript(parameter: Ty, referent: Ty) -> MirInstr {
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

    fn concrete_findings_of(instruction: MirInstr) -> Vec<String> {
        concrete_function_findings(
            "f",
            &function_with(instruction, Ty::none()),
            Signature::undeclared(),
            None,
        )
    }

    /// Whether a finding of `role` keeps `T`, alone or as a reference's
    /// referent (`ref[…] T`).
    fn keeps_symbolic(found: &[String], role: &str) -> bool {
        found.iter().any(|finding| {
            finding.contains(&format!("{role} keeps symbolic type `"))
                && (finding.contains("`T`") || finding.contains(" T`"))
        })
    }

    /// A method call's and a subscript's reference result, and a
    /// subscript's parameter type, are closed in an instance.
    #[test]
    fn concrete_rejects_symbolic_call_results_and_parameters() {
        let found = concrete_findings_of(method_call(foreign_param(), Vec::new(), Vec::new()));
        assert!(keeps_symbolic(&found, "reference result"), "{found:?}");
        let found = concrete_findings_of(subscript(foreign_param(), Ty::int()));
        assert!(keeps_symbolic(&found, "subscript parameter"), "{found:?}");
        let found = concrete_findings_of(subscript(Ty::int(), foreign_param()));
        assert!(keeps_symbolic(&found, "subscript contract"), "{found:?}");
    }

    /// An atomic op's ordering is a closed attribute the op takes.
    #[test]
    fn concrete_atomic_orderings_are_closed_and_taken() {
        use mojito_types::ct::CtValue;
        let load = |ordering: &str| MirInstr::Atomic {
            dest: Some(Reg(0)),
            op: mojito_types::mlir::AtomicOp::Load,
            reference: Some(Reg(1)),
            operands: Vec::new(),
            ordering: Const::Value(CtValue::MlirAttr(format!(
                "#pop.atomic_ordering<{ordering}>"
            ))),
            failure_ordering: None,
            syncscope: Some(Const::Value(CtValue::KgenString(String::new()))),
        };
        let atomic = |found: &[String]| {
            found
                .iter()
                .filter(|finding| finding.contains("ordering"))
                .count()
        };
        assert_eq!(atomic(&concrete_findings_of(load("acquire"))), 0);
        let found = concrete_findings_of(load("release"));
        assert!(
            found
                .iter()
                .any(|finding| finding.contains("invalid atomic ordering 'release'")),
            "{found:?}"
        );
        let found = concrete_findings_of(load("weak"));
        assert!(
            found
                .iter()
                .any(|finding| finding.contains("keeps the ordering")),
            "{found:?}"
        );
    }

    /// An instance holds no method call: elaboration names each as the
    /// `call` of its method, the receiver its operand 0, as upstream's
    /// method call is a `kgen.call`.
    #[test]
    fn concrete_rejects_a_method_call() {
        let unresolved = |call: &mut MirInstr| {
            if let MirInstr::MethodCall { resolved, .. } = call {
                *resolved = None;
            }
        };
        let mut call = method_call(Ty::int(), Vec::new(), Vec::new());
        let refused = |found: &[String]| {
            found.iter().any(|finding| {
                finding.contains("keeps the method call `get`")
                    && finding.contains("which elaboration names as the call of its method")
            })
        };
        let resolved = concrete_findings_of(call.clone());
        assert!(refused(&resolved), "{resolved:?}");
        unresolved(&mut call);
        let found = concrete_findings_of(call);
        assert!(refused(&found), "{found:?}");
    }

    /// The findings of a body building the literal struct `literal` from
    /// `fields` and reading its element `index` into a register of type
    /// `element`, each operand typed by `field_types`, that mention
    /// `struct.create` or `struct.extract`.
    fn literal_struct_findings(
        literal: Ty,
        field_types: &[Ty],
        index: i64,
        element: Ty,
    ) -> Vec<String> {
        let fields: Vec<Reg> = (2..).map(Reg).take(field_types.len()).collect();
        let mut function = function_with(
            MirInstr::MakeStruct {
                dest: Reg(0),
                fields: fields.clone(),
            },
            literal,
        );
        function.body.instrs.push(
            MirInstr::StructExtract {
                dest: Reg(1),
                base: Reg(0),
                index: crate::mir::Const::Int(index),
            }
            .into(),
        );
        function.reg_types.insert(1, element);
        for (field, ty) in fields.iter().zip(field_types) {
            function.reg_types.insert(field.0, ty.clone());
        }
        function.n_regs = 2 + u32::try_from(field_types.len()).expect("few fields");
        crate::mir::verify::verify_function_in("f", &function, &MirDeclarations::default())
            .into_iter()
            .filter(|finding| {
                finding.contains("struct.create") || finding.contains("struct.extract")
            })
            .collect()
    }

    /// `struct.create` builds a literal struct and `struct.extract` reads
    /// its element at a closed index, upstream's `kgen.struct.create` and
    /// `kgen.struct.extract`: a `!lit.ref.pack` is the struct of its
    /// element references.
    #[test]
    fn literal_struct_ops_type_their_elements() {
        let pack: Ty = TyKind::LitRefPack {
            elements: vec![Ty::int(), Ty::bool()],
            origin: Origin::Untracked { mutable: true },
            mutability: Mutability::Mutable,
        }
        .into();
        let ref_bool: Ty = TyKind::Ref(RefTy {
            referent: Ty::bool(),
            origin: Origin::Untracked { mutable: true },
            mutability: Mutability::Mutable,
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        })
        .into();
        let references = [ref_int(), ref_bool.clone()];
        let found = literal_struct_findings(pack.clone(), &references, 1, ref_bool.clone());
        assert!(found.is_empty(), "{found:?}");
        let found = literal_struct_findings(pack.clone(), &references, 2, ref_bool.clone());
        assert!(
            found
                .iter()
                .any(|finding| finding.contains("struct.extract index 2 is out of bounds")),
            "{found:?}"
        );
        let found = literal_struct_findings(pack.clone(), &references, 0, ref_bool);
        assert!(
            found
                .iter()
                .any(|finding| finding.contains("struct.extract result has type")),
            "{found:?}"
        );
        let found = literal_struct_findings(pack, &[Ty::int(), Ty::bool()], 0, ref_int());
        assert!(
            found
                .iter()
                .any(|finding| finding
                    .contains("struct.create operand 0 has type Int, not a reference")),
            "{found:?}"
        );
        let tuple: Ty = TyKind::Tuple(vec![Ty::int(), Ty::bool()]).into();
        let found = literal_struct_findings(tuple.clone(), &[Ty::int(), Ty::bool()], 1, Ty::bool());
        assert!(found.is_empty(), "{found:?}");
        let found = literal_struct_findings(tuple, &[Ty::int()], 0, Ty::int());
        assert!(
            found
                .iter()
                .any(|finding| finding.contains("struct.create passes 1 operands for 2 elements")),
            "{found:?}"
        );
        let found = literal_struct_findings(Ty::int(), &[], 0, Ty::int());
        assert!(
            found
                .iter()
                .any(|finding| finding
                    .contains("struct.extract operand Int is not a literal struct")),
            "{found:?}"
        );
    }

    /// An instance holds no subscript: elaboration names each as the
    /// `call` of the accessor, the receiver its operand 0, as upstream's
    /// subscript is a `kgen.call`, and a literal struct's element read is
    /// `struct.extract`, so a storage read naming no accessor is no op of
    /// the core.
    #[test]
    fn concrete_rejects_a_subscript_call() {
        let refused = |found: &[String]| {
            found.iter().any(|finding| {
                finding.contains("keeps the subscript `index.get` of `S.__getitem__`")
                    && finding.contains("which elaboration names as the call of its accessor")
            })
        };
        let found = concrete_findings_of(subscript(Ty::int(), Ty::int()));
        assert!(refused(&found), "{found:?}");
        let storage = MirInstr::Index {
            dest: Reg(1),
            base: Reg(0),
            index: Reg(0),
            call: None,
            intrinsic: Some(crate::mir::MirIntrinsicSubscript::TupleStorage),
        };
        let found = concrete_findings_of(storage);
        assert!(
            found
                .iter()
                .any(|finding| finding.contains("keeps `index.get`, which is no core op")),
            "{found:?}"
        );
    }

    /// An instance holds no register move: the elaborator calls each one's
    /// `__moveinit__` or reads it as its operand.
    #[test]
    fn concrete_rejects_a_register_move() {
        let found = concrete_findings_of(MirInstr::MoveValue {
            dest: Reg(1),
            value: Reg(0),
            constructor: None,
        });
        assert!(
            found
                .iter()
                .any(|finding| finding.contains("keeps `value.move`, which is no core op")),
            "{found:?}"
        );
    }

    /// An instantiated value argument is closed in an instance.
    #[test]
    fn concrete_rejects_a_symbolic_instantiated_value() {
        let n = mojito_types::param_expr::ParamContext::detached().decl_ref(
            mojito_types::param_expr::ParamId::new("g", 0),
            "n",
            mojito_types::param_expr::MetaTy::int(),
        );
        let mut call = method_call(Ty::int(), Vec::new(), Vec::new());
        if let MirInstr::MethodCall {
            instantiated_args, ..
        } = &mut call
        {
            instantiated_args.push(TyArg::expr(n));
        }
        let found = concrete_findings_of(call);
        assert!(
            found.iter().any(|finding| finding
                .contains("instantiated argument keeps the symbolic parameter value")),
            "{found:?}"
        );
    }
}
