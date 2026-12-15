//! The per-instruction verifier.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::ArgConvention;
use mojito_types::types::TyKind;
use mojito_types::types::storage_ty;

pub(super) fn verify_instruction(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
    instruction: &MirInstr,
    context: &RegionContext<'_>,
    errors: &mut Vec<String>,
) {
    let prefix = format!("MIR function '{name}'");
    // Loan places are analytical origin paths and may name a nominal
    // collection element (`owner[index]`) even though executable collection
    // access retained its checked method call. Every other instruction place
    // is VM navigation and must name concrete indexed storage.
    let executable_place = !matches!(instruction, MirInstr::EstablishLoans { .. });
    for place in instruction_places(instruction) {
        verify_place(
            name,
            function,
            context.signature,
            declarations,
            place,
            executable_place,
            errors,
        );
    }
    // Register bounds and type completeness.
    let mut regs = Vec::new();
    instruction_result_regs(instruction, &mut regs);
    instruction_operand_regs(instruction, &mut regs);
    for register in &regs {
        if register.0 >= function.n_regs {
            errors.push(format!("{prefix}: invalid register r{}", register.0));
        } else if !function.reg_types.contains_key(&register.0) {
            errors.push(format!("{prefix}: untyped register r{}", register.0));
        }
    }
    // A slot an instruction declares, reads, or drops has the type its
    // declaring op gave it.
    if let MirInstr::UseVar { var, .. }
    | MirInstr::DeclareVar { var }
    | MirInstr::DropVar { var, .. } = instruction
        && (*var as usize) < function.n_vars
        && !function.var_tys.contains_key(var)
    {
        let slot = function
            .var_names
            .get(*var as usize)
            .map_or("", String::as_str);
        errors.push(format!("{prefix}: untyped variable slot ${var} ('{slot}')"));
    }
    let cx = InstrCx {
        name,
        prefix: &prefix,
        function,
        declarations,
        context,
    };
    match instruction {
        MirInstr::MakeSimd { .. }
        | MirInstr::SimdCast { .. }
        | MirInstr::SimdBitcast { .. }
        | MirInstr::SimdShuffle { .. } => verify_simd_instruction(&cx, instruction, errors),
        MirInstr::SimdSelect { .. }
        | MirInstr::SimdExtract { .. }
        | MirInstr::SimdInsert { .. }
        | MirInstr::SimdReduce { .. } => verify_simd_lane_instruction(&cx, instruction, errors),
        MirInstr::EstablishLoans { .. } | MirInstr::InvalidateInteriors { .. } => {
            verify_loan_instruction(&cx, instruction, errors);
        }
        MirInstr::LoadPlace { .. }
        | MirInstr::MakeRef { .. }
        | MirInstr::ReadRef { .. }
        | MirInstr::WriteRef { .. }
        | MirInstr::Store { .. }
        | MirInstr::StoreRef { .. } => verify_reference_instruction(&cx, instruction, errors),
        MirInstr::ScalarCast {
            dest,
            value,
            target,
        } => verify_scalar_cast(&cx, *dest, *value, *target, errors),
        MirInstr::BuiltinCast { dest, value } => verify_builtin_cast(&cx, *dest, *value, errors),
        MirInstr::PointerConvert { dest, value } => {
            verify_pointer_convert(&cx, *dest, *value, errors);
        }
        MirInstr::PointerBitcast { dest, value } => {
            verify_pointer_bitcast(&cx, *dest, *value, errors);
        }
        MirInstr::Select {
            dest,
            condition,
            on_true,
            on_false,
        } => verify_select(&cx, *dest, *condition, [*on_true, *on_false], errors),
        MirInstr::Pop {
            dest,
            op,
            operands,
            fastmath: _,
        } => verify_pop(&cx, *dest, *op, operands, errors),
        MirInstr::MakeRefPack { dest, elems } => verify_ref_pack_create(&cx, *dest, elems, errors),
        MirInstr::LoadIndirect { dest, pack } => verify_load_indirect(&cx, *dest, *pack, errors),
        MirInstr::ConcatRefPack { dest, packs } => {
            verify_ref_pack_concat(&cx, *dest, packs, errors);
        }
        MirInstr::StructConcat { dest, structs } => {
            verify_struct_concat(&cx, *dest, structs, errors);
        }
        MirInstr::StructExtract { dest, base, index } => {
            verify_struct_extract(&cx, *dest, *base, index, errors);
        }
        MirInstr::ArrayRepeat { .. }
        | MirInstr::ArrayGet { .. }
        | MirInstr::ArrayReplace { .. } => {
            verify_array_op(&cx, instruction, errors);
        }
        MirInstr::ArrayGep { dest, array, index } => {
            verify_array_gep(&cx, *dest, *array, *index, errors);
        }
        MirInstr::StackAllocation { .. }
        | MirInstr::GlobalConstant { .. }
        | MirInstr::StructGep { .. }
        | MirInstr::PopLoad { .. }
        | MirInstr::PopStore { .. }
        | MirInstr::VariantBitcast { .. }
        | MirInstr::VariantDiscrGep { .. } => verify_lowered_memory(&cx, instruction, errors),
        MirInstr::CallLlvmIntrinsic { .. } => verify_llvm_intrinsic(&cx, instruction, errors),
        MirInstr::ExternalCall { .. } => verify_external_call(&cx, instruction, errors),
        MirInstr::Atomic { .. } => verify_atomic(&cx, instruction, errors),
        MirInstr::MaterializeLiteral { .. }
        | MirInstr::ParamListAddress { .. }
        | MirInstr::StoreToMem { .. }
        | MirInstr::CopyValue { .. }
        | MirInstr::Rebind { .. }
        | MirInstr::DefVar { .. }
        | MirInstr::MakeStruct { .. }
        | MirInstr::MakeVariant { .. }
        | MirInstr::VariantCopy { .. }
        | MirInstr::MakeClosure { .. }
        | MirInstr::BinOp { .. } => verify_value_instruction(&cx, instruction, errors),
        MirInstr::Index { .. } | MirInstr::MultiIndex { .. } | MirInstr::MultiSet { .. } => {
            verify_subscript_instruction(&cx, instruction, errors);
        }
        MirInstr::PointerStorageTake { .. } | MirInstr::PointerStorageDestroy { .. } => {
            verify_storage_instruction(&cx, instruction, errors);
        }
        MirInstr::Call { .. } | MirInstr::CallIndirect { .. } => {
            verify_call_instruction(&cx, instruction, errors);
        }
        MirInstr::MethodCall {
            dest,
            result_adapter: Some(adapter),
            ..
        }
        | MirInstr::CallParam {
            dest,
            result_adapter: Some(adapter),
            ..
        } => {
            verify_call_instruction(&cx, instruction, errors);
            verify_lifecycle_symbol(
                &cx,
                "method result adapter",
                cx.reg_ty(*dest),
                Some("__copyinit__"),
                adapter.constructor.as_deref(),
                errors,
            );
        }
        MirInstr::MethodCall { .. } | MirInstr::CallParam { .. } => {
            verify_call_instruction(&cx, instruction, errors);
        }
        MirInstr::MoveValue {
            dest,
            value,
            constructor,
        } => verify_register_move(&cx, *dest, *value, constructor.as_deref(), errors),
        MirInstr::DropVar { var, destructor } => verify_lifecycle_symbol(
            &cx,
            "drop",
            function.var_tys.get(var),
            Some("__deinit__"),
            destructor.as_deref(),
            errors,
        ),
        MirInstr::Drop { reg, destructor } => {
            verify_lifecycle_symbol(
                &cx,
                "drop",
                function.reg_types.get(&reg.0),
                Some("__deinit__"),
                destructor.as_deref(),
                errors,
            );
            verify_called_member(&cx, "drop.reg", destructor.as_deref(), errors);
        }
        MirInstr::DropPlace { place, destructor } => verify_lifecycle_symbol(
            &cx,
            "drop",
            place.ty.as_ref(),
            Some("__deinit__"),
            destructor.as_deref(),
            errors,
        ),
        MirInstr::UseVar {
            var,
            mode,
            constructor,
            ..
        } => verify_lifecycle_symbol(
            &cx,
            "use",
            function.var_tys.get(var),
            crate::mir::use_constructor_member(*mode),
            constructor.as_deref(),
            errors,
        ),
        MirInstr::MakeTuple {
            elems,
            element_types: Some(element_types),
            ..
        } => verify_tuple_elements(&cx, elems, element_types, errors),
        // A parameter value constant is a closed vector, a struct or tuple
        // of such values, scalars, and strings, a string read at the
        // nominal `String`, a `UInt` read at `UInt` or its storage, or an
        // `index` read at `index`.
        MirInstr::Const {
            k: crate::mir::Const::Value(CtValue::UInt(_)),
            dest,
        } => {
            if let Some(ty) = cx.reg_ty(*dest)
                && !mojito_types::types::storage_value_ty(ty).is_uint()
            {
                errors.push(format!(
                    "{}: `UInt` value constant is read at `{ty}`",
                    cx.prefix
                ));
            }
        }
        MirInstr::Const {
            k: crate::mir::Const::Value(CtValue::Index(_)),
            dest,
        } => {
            if let Some(ty) = cx.reg_ty(*dest)
                && !matches!(ty.kind(), mojito_types::types::TyKind::Index)
            {
                errors.push(format!(
                    "{}: `index` value constant is read at `{ty}`",
                    cx.prefix
                ));
            }
        }
        MirInstr::Const {
            k: crate::mir::Const::Value(CtValue::Str(_)),
            dest,
        } => {
            if let Some(ty) = cx.reg_ty(*dest)
                && !mojito_types::types::is_nominal_string(ty)
            {
                errors.push(format!(
                    "{}: string parameter value constant is read at `{ty}`, not `String`",
                    cx.prefix
                ));
            }
        }
        MirInstr::Const {
            k: crate::mir::Const::Value(value @ (CtValue::MlirAttr(_) | CtValue::KgenTarget(_))),
            dest,
        } => {
            if let Some(ty) = cx.reg_ty(*dest)
                && !mojito_types::types::has_no_llvm_type(ty.kind())
            {
                errors.push(format!(
                    "{}: attribute constant `{value}` is read at `{ty}`, which has an LLVM type",
                    cx.prefix
                ));
            }
        }
        MirInstr::Const {
            k: crate::mir::Const::Value(CtValue::KgenString(_)),
            dest,
        } => {
            if let Some(ty) = cx.reg_ty(*dest)
                && !matches!(ty.kind(), TyKind::KgenString)
            {
                errors.push(format!(
                    "{}: KGEN string constant is read at `{ty}`, not `!kgen.string`",
                    cx.prefix
                ));
            }
        }
        MirInstr::Const {
            k: crate::mir::Const::Value(value @ CtValue::Generator(_)),
            dest,
        } => {
            if let Some(ty) = cx.reg_ty(*dest)
                && !matches!(ty.kind(), TyKind::Generator(_))
            {
                errors.push(format!(
                    "{}: generator constant `{value}` is read at `{ty}`, not a generator type",
                    cx.prefix
                ));
            }
        }
        MirInstr::Const {
            k: crate::mir::Const::Value(value),
            ..
        } if !value.is_materialized_constant() => errors.push(format!(
            "{}: parameter value constant `{value}` is not a closed vector, struct, or tuple",
            cx.prefix
        )),
        _ => {}
    }
    verify_effect_instruction(&cx, instruction, errors);
}

/// The slots of a builtin vector instruction's `register`, which upstream's
/// `pop` vector ops verify as a `!pop.simd` value: a `SIMD` struct or any
/// other type is a finding.
fn storage_slots(
    cx: &InstrCx<'_>,
    register: Reg,
    mnemonic: &str,
    role: &str,
    errors: &mut Vec<String>,
) -> Option<(
    mojito_types::types::SimdDtype,
    mojito_types::types::SimdWidth,
)> {
    let ty = cx.reg_ty(register)?;
    let slots = mojito_types::types::kgen_simd_slots(ty.kind());
    if slots.is_none() {
        errors.push(non_storage_finding(cx.prefix, mnemonic, role, ty));
    }
    slots
}

/// A builtin vector instruction's `role` register of the type `ty`, which
/// is not `!kgen.simd` storage.
fn non_storage_finding(prefix: &str, mnemonic: &str, role: &str, ty: &Ty) -> String {
    if ty.kind().as_simd().is_some() {
        format!("{prefix}: {mnemonic} {role} is the struct {ty}, not its !kgen.simd storage")
    } else {
        format!("{prefix}: {mnemonic} {role} has the non-SIMD type {ty}")
    }
}

/// A raising site in a nonraising function must sit under a handler; a
/// region op verifies each of its regions under that region's protection.
fn verify_effect_instruction(cx: &InstrCx<'_>, instruction: &MirInstr, errors: &mut Vec<String>) {
    let prefix = cx.prefix;
    verify_regions(cx, instruction, errors);
    // A call carrying a checked error contract raises unless handled.
    if instruction.call_error().is_some() && !cx.context.signature.raises() && !cx.context.protected
    {
        errors.push(format!(
            "{prefix}: unprotected raising call in nonraising function"
        ));
    }
}

/// A drop names the destructor its value's struct records, and a copy or
/// move the constructor it runs, the template member in a parametric body
/// and its instance in concrete MIR, and only a declared function: a pass
/// that makes a drop, a copy, or a move names it, as upstream's destructor
/// and copy/move insertion name the member at each site. `member` is the
/// lifecycle member the site runs, `None` for a use that runs none.
pub(super) fn verify_lifecycle_symbol(
    cx: &InstrCx<'_>,
    site: &str,
    ty: Option<&Ty>,
    member: Option<&str>,
    named: Option<&str>,
    errors: &mut Vec<String>,
) {
    let prefix = cx.prefix;
    let Some(member) = member else {
        if let Some(named) = named {
            errors.push(format!(
                "{prefix}: {site} runs no member but names `{named}`"
            ));
        }
        return;
    };
    if let Some(named) = named
        && cx.declarations.function(named).is_none()
    {
        errors.push(format!(
            "{prefix}: {site} names the undeclared {member} `{named}`"
        ));
    }
    let Some(ty) = ty else {
        return;
    };
    if let Some(recorded) = cx.declarations.struct_member(ty, member)
        && named != Some(recorded)
    {
        errors.push(format!(
            "{prefix}: {site} of `{ty}` names {}, not its {member} `{recorded}`",
            named.map_or_else(|| format!("no {member}"), |named| format!("`{named}`"))
        ));
    }
}

/// A `value.move`: its operand and result are one type, and it names the
/// `__moveinit__` its type records, if any.
fn verify_register_move(
    cx: &InstrCx<'_>,
    dest: Reg,
    value: Reg,
    constructor: Option<&str>,
    errors: &mut Vec<String>,
) {
    let prefix = cx.prefix;
    if let (Some(found), Some(expected)) = (cx.reg_ty(value), cx.reg_ty(dest))
        && !types_compatible(found, expected)
    {
        errors.push(format!(
            "{prefix}: moved value has type {found}, destination has type {expected}"
        ));
    }
    verify_lifecycle_symbol(
        cx,
        "move",
        cx.reg_ty(dest),
        Some("__moveinit__"),
        constructor,
        errors,
    );
    verify_called_member(cx, "value.move", constructor, errors);
}

/// A copy, move, or death in a lowered body names no member: drop
/// elaboration, and the elaborator in an instance, made each one naming
/// its member the call of it, as upstream's destructor and copy/move
/// insertion leave the call. What stays is a site whose member only an
/// instance decides, which names none until then. A body that is both
/// forms at once ([`MirFunction::is_lowered_only`]) may be drop
/// elaboration's input, whose sites name their member.
fn verify_called_member(
    cx: &InstrCx<'_>,
    mnemonic: &str,
    named: Option<&str>,
    errors: &mut Vec<String>,
) {
    if let Some(named) = named
        && cx.function.is_lowered_only()
    {
        errors.push(format!(
            "{}: {mnemonic} in a lowered body names `{named}`, which drop elaboration calls",
            cx.prefix
        ));
    }
}

fn verify_reference_instruction(
    cx: &InstrCx<'_>,
    instruction: &MirInstr,
    errors: &mut Vec<String>,
) {
    let prefix = cx.prefix;
    match instruction {
        MirInstr::MakeRef { dest, place } => {
            if let Some(destination) = cx.reg_ty(*dest) {
                let Some(capability) = reference_capability(destination) else {
                    errors.push(format!(
                        "{prefix}: MakeRef destination has non-reference-capability type {destination}"
                    ));
                    return;
                };
                if let Some((target, source_permission)) =
                    make_ref_target(place, cx.function, cx.context.signature)
                {
                    if !types_compatible(capability.target, target) {
                        errors.push(format!(
                            "{prefix}: MakeRef destination targets {}, incompatible with place storage {target}",
                            capability.target
                        ));
                    }
                    if source_permission
                        .is_some_and(|permission| !permission.satisfies(&capability.permission))
                    {
                        errors.push(format!(
                            "{prefix}: MakeRef destination recovers permission unavailable through its source capability"
                        ));
                    }
                }
            }
        }
        MirInstr::ReadRef { dest, reference } => {
            if let Some(source) = cx.reg_ty(*reference) {
                let Some(capability) = reference_capability(source) else {
                    errors.push(format!(
                        "{prefix}: ReadRef source has non-reference-capability type {source}"
                    ));
                    return;
                };
                if let Some(destination) = cx.reg_ty(*dest)
                    && !types_compatible(destination, capability.target)
                {
                    errors.push(format!(
                        "{prefix}: ReadRef result type {destination} is incompatible with referent {}",
                        capability.target
                    ));
                }
            }
        }
        MirInstr::WriteRef { reference, value } => {
            if let Some(source) = cx.reg_ty(*reference) {
                let Some(capability) = reference_capability(source) else {
                    errors.push(format!(
                        "{prefix}: WriteRef source has non-reference-capability type {source}"
                    ));
                    return;
                };
                if !capability.permission.allows_write() {
                    errors.push(format!(
                        "{prefix}: WriteRef source capability of type {source} is immutable"
                    ));
                }
                if let Some(value) = cx.reg_ty(*value)
                    && !types_compatible(value, capability.target)
                {
                    errors.push(format!(
                        "{prefix}: WriteRef value type {value} is incompatible with referent {}",
                        capability.target
                    ));
                }
            }
        }
        MirInstr::Store { place, src } => {
            if let (Some(expected), Some(found)) = (place.ty.as_ref(), cx.reg_ty(*src)) {
                let target = match expected.kind() {
                    TyKind::Ref(reference) => &reference.referent,
                    _ => expected,
                };
                // Storage of a reference type (a `List[ref T]` element) takes
                // a reference; any other store writes through to the referent.
                if !types_compatible(found, target) && !types_compatible(found, expected) {
                    errors.push(format!(
                        "{prefix}: store of {found} into storage of type {target}"
                    ));
                }
            }
        }
        MirInstr::StoreRef { place, reference } => {
            if let Some(storage) = place.ty.as_ref() {
                let TyKind::Ref(storage_reference) = storage.kind() else {
                    errors.push(format!(
                        "{prefix}: StoreRef into non-reference storage of type {storage}"
                    ));
                    return;
                };
                if let Some(source) = cx.reg_ty(*reference) {
                    let TyKind::Ref(source_reference) = source.kind() else {
                        errors.push(format!(
                            "{prefix}: StoreRef source has non-reference type {source}"
                        ));
                        return;
                    };
                    if !types_compatible(&source_reference.referent, &storage_reference.referent) {
                        errors.push(format!(
                            "{prefix}: StoreRef source referent {} is incompatible with storage referent {}",
                            source_reference.referent, storage_reference.referent
                        ));
                    }
                    let source_permission =
                        ReferencePermission::from_mutability(&source_reference.mutability);
                    let storage_permission =
                        ReferencePermission::from_mutability(&storage_reference.mutability);
                    if !source_permission.satisfies(&storage_permission) {
                        errors.push(format!(
                            "{prefix}: StoreRef source permission cannot initialize storage of type {storage}"
                        ));
                    }
                }
            }
        }
        _ => {}
    }
}

fn verify_value_instruction(cx: &InstrCx<'_>, instruction: &MirInstr, errors: &mut Vec<String>) {
    let prefix = cx.prefix;
    match instruction {
        MirInstr::MaterializeLiteral { value, target, .. } => {
            // Upstream's `#pop.int_literal_convert` and
            // `float_literal_convert` are typed at the `!pop.simd` storage;
            // a `SIMD` value is a `struct.create` over the conversion.
            let Some(target) = &mojito_types::types::storage_simd(target) else {
                errors.push(format!(
                    "{prefix}: literal materialization targets {target}, not a `!kgen.simd` storage"
                ));
                return;
            };
            let scalar_target = target.is_int()
                || target.is_uint()
                || target.is_float64()
                || mojito_types::types::is_scalar_simd(target);
            // A vector of any other width, known or symbolic, splats the
            // converted lane across the storage.
            let vector_lane = target
                .as_simd()
                .filter(|(_, width)| width.known() != Some(1))
                .map(|(dtype, _)| dtype);
            if !scalar_target && vector_lane.is_none() {
                errors.push(format!(
                    "{prefix}: literal materialization has non-SIMD target {target}"
                ));
            }
            // A target whose lane dtype is still a parameter expression takes
            // either literal; the instance's dtype decides the value.
            let symbolic_lane = target
                .as_simd()
                .is_some_and(|(dtype, _)| dtype.is_symbolic());
            if let Some(found) = cx.reg_ty(*value) {
                let valid_source = match found.kind() {
                    // An integer literal converts at any lane, a `bool` one
                    // to whether it is nonzero, as the pin's
                    // `#pop.int_literal_convert` does.
                    kind if kind.is_int_literal() && (scalar_target || vector_lane.is_some()) => {
                        true
                    }
                    kind if kind.is_float_literal() && scalar_target => {
                        target.is_float64()
                            || symbolic_lane
                            || mojito_types::types::scalar_simd_dtype(target)
                                .is_some_and(mojito_ast::ast::Dtype::is_float)
                    }
                    kind if kind.is_numeric_literal() => vector_lane
                        .as_ref()
                        .is_some_and(|lane| mojito_types::types::splats_to(kind, lane)),
                    _ => false,
                };
                // The pin's literal conversion is a constrained `__init__`
                // call, judged only in the instance that reaches it.
                if !valid_source && !cx.context.judged_per_instance() {
                    errors.push(format!("{prefix}: cannot materialize {found} as {target}"));
                }
            }
        }
        // Upstream's literal operators are `IntLiteral`/`FloatLiteral`
        // dunders over two literals; a literal beside any other operand
        // converts first (`literal.materialize`).
        MirInstr::BinOp { op, a, b, .. } => {
            if let (Some(left), Some(right)) = (cx.reg_ty(*a), cx.reg_ty(*b))
                && left.is_numeric_literal() != right.is_numeric_literal()
                && !contains_type_param(left)
                && !contains_type_param(right)
            {
                errors.push(format!(
                    "{prefix}: operator {op:?} takes a numeric literal beside {}; the literal \
                     converts first",
                    if left.is_numeric_literal() {
                        right
                    } else {
                        left
                    }
                ));
            }
        }
        MirInstr::StoreToMem { dest, src } => match cx.reg_ty(*dest).map(Ty::kind) {
            None => {}
            Some(TyKind::Ref(reference)) => {
                if let Some(stored) = cx.reg_ty(*src)
                    && *stored != reference.referent
                {
                    errors.push(format!(
                        "{prefix}: store_to_mem of a {stored} yields a reference to {}",
                        reference.referent
                    ));
                }
            }
            Some(_) => errors.push(format!("{prefix}: store_to_mem must yield a reference")),
        },
        MirInstr::ParamListAddress { dest, values } => {
            if !cx.reg_ty(*dest).is_none_or(|ty| {
                ty.pointer_lit_ref().is_some_and(|reference| {
                    matches!(
                        reference.origin.uncast(),
                        mojito_types::origin::Origin::Static
                    ) && reference.mutability == mojito_types::origin::Mutability::Immutable
                })
            }) {
                errors.push(format!(
                    "{prefix}: a parameter list's address must be a static pointer"
                ));
            }
            if !matches!(
                values,
                crate::mir::Const::Param(_)
                    | crate::mir::Const::Value(mojito_types::ct::CtValue::Tuple(_))
            ) {
                errors.push(format!(
                    "{prefix}: a parameter list's address names no parameter list"
                ));
            }
        }
        MirInstr::CopyValue {
            dest,
            value,
            constructor,
        } => {
            // `mem-2-reg` reads a reference pack's slot through a discharged
            // `rebind` to the `!kgen.struct` of pointers it lowers to
            // (`get_as_kgen_pack`) as a copy at that type.
            if let (Some(found), Some(expected)) = (cx.reg_ty(*value), cx.reg_ty(*dest))
                && !types_compatible(found, expected)
                && mojito_types::types::ref_pack_pointers(found).as_ref() != Some(expected)
            {
                errors.push(format!(
                    "{prefix}: copied value has type {found}, destination has type {expected}"
                ));
            }
            verify_lifecycle_symbol(
                cx,
                "copy",
                cx.reg_ty(*dest),
                Some("__copyinit__"),
                constructor.as_deref(),
                errors,
            );
            verify_called_member(cx, "value.copy", constructor.as_deref(), errors);
        }
        MirInstr::DefVar {
            var,
            src,
            binding_ty: Some(expected),
            ..
        } => {
            if let Some(found) = cx.reg_ty(*src)
                && !types_compatible(found, expected)
                && (cx.function.binds_reference(*var) || !same_address(found, expected))
            {
                errors.push(format!(
                    "{prefix}: binding of {found} to a slot of type {expected}"
                ));
            }
        }
        MirInstr::MakeStruct { dest, fields } => verify_struct_creation(cx, *dest, fields, errors),
        MirInstr::MakeVariant {
            alternatives,
            index,
            value,
            constructor,
            ..
        } => {
            verify_lifecycle_symbol(
                cx,
                "variant payload move",
                crate::mir::variant_payload_ty(alternatives, index),
                Some("__moveinit__"),
                constructor.as_deref(),
                errors,
            );
            if let Some(index) = index.known() {
                if index >= alternatives.len() {
                    errors.push(format!(
                        "{prefix}: variant construction index {index} out of {} alternatives",
                        alternatives.len()
                    ));
                } else if let Some(found) = cx.reg_ty(*value)
                    && !types_compatible(found, &alternatives[index])
                {
                    errors.push(format!(
                        "{prefix}: variant payload {found} does not fit alternative {}",
                        alternatives[index]
                    ));
                }
            }
        }
        MirInstr::VariantCopy {
            dest,
            variant,
            index,
            constructor,
        } => {
            let Some(storage) = cx.reg_ty(*variant) else {
                return;
            };
            let TyKind::Variant(alternatives) = storage.kind() else {
                errors.push(format!(
                    "{prefix}: variant payload copy of {storage}, which is no variant storage"
                ));
                return;
            };
            if let Some(found) = cx.reg_ty(*dest)
                && !types_compatible(found, storage)
            {
                errors.push(format!(
                    "{prefix}: variant payload copy of {storage} into {found}"
                ));
            }
            if let Some(index) = index.known()
                && index >= alternatives.len()
            {
                errors.push(format!(
                    "{prefix}: variant payload copy index {index} out of {} alternatives",
                    alternatives.len()
                ));
            }
            verify_lifecycle_symbol(
                cx,
                "variant payload copy",
                crate::mir::variant_payload_ty(alternatives, index),
                Some("__copyinit__"),
                constructor.as_deref(),
                errors,
            );
        }
        MirInstr::MakeClosure {
            dest,
            function: target,
            captures,
            captured,
            arguments,
        } => {
            let captures = captures.len() + captured.len();
            match declared(cx.declarations, target) {
                None => errors.push(format!(
                    "{prefix}: closure refers to undeclared lifted function '{target}'"
                )),
                Some(declaration) => {
                    if !arguments.is_empty() && declaration.param_decls.is_empty() {
                        errors.push(format!(
                            "{prefix}: closure binds compile-time arguments of '{target}', which declares no parameters"
                        ));
                    }
                    let parameters =
                        declaration.param_types.len() + usize::from(declaration.has_receiver);
                    if captures > parameters {
                        errors.push(format!(
                            "{prefix}: closure has {captures} captures for '{target}' with only \
                             {parameters} parameters"
                        ));
                    }
                    if !(0..captures).all(|index| capture_binds(declaration, index)) {
                        errors.push(format!(
                            "{prefix}: closure environment for '{target}' binds neither a leading reference parameter nor a leading `read` one"
                        ));
                    }
                }
            }
            if let Some(found) = cx.reg_ty(*dest)
                && !matches!(found.kind(), TyKind::Func(_) | TyKind::GenericFunc(_))
            {
                errors.push(format!(
                    "{prefix}: closure result has non-callable type {found}"
                ));
            }
        }
        _ => {}
    }
}

/// A consuming pointer load: `pointer.take` or `pointer.destroy`, which
/// `lower-lit` lowers to a load, a destroy to its destructor's call or the
/// call of `Deinitable.__deinit__`'s witness, so a lowered body holds
/// neither ([`MirFunction::is_lowered_only`]).
fn verify_storage_instruction(cx: &InstrCx<'_>, instruction: &MirInstr, errors: &mut Vec<String>) {
    let prefix = cx.prefix;
    if cx.function.is_lowered_only() {
        errors.push(format!(
            "{prefix}: `{}` in a lowered body, which `lower-lit` lowers",
            crate::mir::text::instruction_mnemonic(instruction)
        ));
    }
    match instruction {
        MirInstr::PointerStorageTake {
            dest,
            pointer,
            index,
            element,
        }
        | MirInstr::PointerStorageDestroy {
            dest,
            pointer,
            index,
            element,
            ..
        } => {
            if let MirInstr::PointerStorageDestroy { destructor, .. } = instruction {
                verify_lifecycle_symbol(
                    cx,
                    "storage destroy",
                    Some(element),
                    Some("__deinit__"),
                    destructor.as_deref(),
                    errors,
                );
                verify_called_member(cx, "pointer.destroy", destructor.as_deref(), errors);
            }
            match cx.reg_ty(*pointer).map(Ty::kind) {
                Some(pointer_ty)
                    if let Some(reference) = pointer_ty.pointer_lit_ref()
                        && reference.mutability.known() != Some(false)
                        && types_compatible(&reference.referent, element) => {}
                // An assignment through a handle destroys its pointee
                // through the reference itself, an address as a pointer is.
                Some(TyKind::Ref(reference))
                    if matches!(instruction, MirInstr::PointerStorageDestroy { .. })
                        && !matches!(
                            reference.mutability,
                            mojito_types::origin::Mutability::Immutable
                        )
                        && types_compatible(&reference.referent, element) => {}
                Some(found) => errors.push(format!(
                    "{prefix}: consuming pointer load expects a mutable Pointer[{element}], got {found}"
                )),
                None => {}
            }
            if let Some(found) = cx.reg_ty(*index)
                && (found.is_int_literal() || !types_compatible(found, &Ty::int()))
            {
                errors.push(format!(
                    "{prefix}: consuming pointer load's index has type {found}, expected Int"
                ));
            }
            let none = Ty::none();
            let expected = if matches!(instruction, MirInstr::PointerStorageTake { .. }) {
                element
            } else {
                &none
            };
            if let Some(found) = cx.reg_ty(*dest)
                && !types_compatible(found, expected)
            {
                errors.push(format!(
                    "{prefix}: consuming pointer load's result has type {found}, expected {expected}"
                ));
            }
        }
        _ => {}
    }
}

fn verify_simd_instruction(cx: &InstrCx<'_>, instruction: &MirInstr, errors: &mut Vec<String>) {
    let prefix = cx.prefix;
    let valid_simd_width = |width: usize| width >= 1 && width.is_power_of_two();
    match instruction {
        // Widths are validated during checked elaboration; this is the
        // phase-boundary backstop for assembled artifacts. A width that is
        // still a parameter expression is checked once an instance closes
        // it; `verify/scope.rs` checks its binders and kind here.
        MirInstr::MakeSimd {
            dest, dtype, width, ..
        }
        | MirInstr::SimdCast {
            dest, dtype, width, ..
        }
        | MirInstr::SimdBitcast {
            dest, dtype, width, ..
        } => {
            if let Some(width) = width.known()
                && !usize::try_from(width).is_ok_and(valid_simd_width)
            {
                errors.push(format!(
                    "{prefix}: SIMD width {width} is not a positive power of two"
                ));
            }
            let mnemonic = crate::mir::text::instruction_mnemonic(instruction);
            if let Some((found_dtype, found_width)) =
                storage_slots(cx, *dest, mnemonic, "result", errors)
                && let (Some(found_dtype), Some(expected_dtype)) =
                    (found_dtype.known(), dtype.known())
                && let (Some(found_width), Some(expected_width)) =
                    (found_width.known(), width.known())
                && (found_dtype, found_width) != (expected_dtype, expected_width)
            {
                errors.push(format!(
                    "{prefix}: {mnemonic} defines {}, not {}",
                    cx.reg_ty(*dest)
                        .map_or_else(String::new, ToString::to_string),
                    mojito_types::types::kgen_simd_ty(expected_dtype, expected_width)
                ));
            }
            match instruction {
                MirInstr::SimdCast { value, .. } | MirInstr::SimdBitcast { value, .. } => {
                    storage_slots(cx, *value, mnemonic, "operand", errors);
                }
                // An element is a lane scalar of the result's dtype, the
                // `!pop.scalar<dtype>` upstream's `pop.simd.splat` takes (a
                // mask's a `Bool`): a literal reaches it through
                // `literal.materialize`, another dtype through `simd.cast`.
                MirInstr::MakeSimd { elems, dtype, .. } => {
                    for element in elems {
                        let Some(ty) = cx.reg_ty(*element) else {
                            continue;
                        };
                        if ty.is_numeric_literal() {
                            errors.push(format!(
                                "{prefix}: {mnemonic} element r{} is the literal {ty}, \
                                 which no conversion materialized",
                                element.0
                            ));
                            continue;
                        }
                        let Some(lane) = mojito_types::types::lane_scalar_slots(ty.kind()) else {
                            errors.push(non_storage_finding(prefix, mnemonic, "element", ty));
                            continue;
                        };
                        let closed = |found: &mojito_types::types::SimdDtype| {
                            found.known().zip(dtype.known())
                        };
                        if lane.1.known().is_some_and(|width| width != 1)
                            || closed(&lane.0).is_some_and(|(found, expected)| found != expected)
                        {
                            errors.push(format!(
                                "{prefix}: {mnemonic} element r{} is {ty}, not a lane of {}",
                                element.0,
                                dtype
                                    .known()
                                    .map_or("its dtype", mojito_ast::ast::Dtype::name)
                            ));
                        }
                    }
                }
                _ => {}
            }
        }
        // A template's mask is checked by the instance that closes it.
        MirInstr::SimdShuffle {
            dest,
            value,
            other,
            mask,
        } => {
            if let Some(mask) = mask.known() {
                if !valid_simd_width(mask.len()) {
                    errors.push(format!(
                        "{prefix}: SIMD shuffle mask length {} is not a positive power of two",
                        mask.len()
                    ));
                }
                if let Some((_, width)) = storage_slots(cx, *dest, "simd.shuffle", "result", errors)
                    && let Some(width) = width.known()
                    && width != mask.len() as i64
                {
                    errors.push(format!(
                        "{prefix}: SIMD shuffle result has {width} lanes, its mask {}",
                        mask.len()
                    ));
                }
                if let Some((_, width)) =
                    storage_slots(cx, *value, "simd.shuffle", "vector", errors)
                    && let Some(width) = width.known()
                {
                    let lanes = if other.is_some() { width * 2 } else { width };
                    if let Some(bad) = mask.iter().find(|lane| **lane as i64 >= lanes) {
                        errors.push(format!(
                            "{prefix}: SIMD shuffle lane {bad} is out of range for {lanes} source lanes"
                        ));
                    }
                }
            }
            if let Some(source) = cx.reg_ty(*value)
                && let Some(joined) = other.as_ref().and_then(|register| cx.reg_ty(*register))
                && joined != source
            {
                errors.push(format!(
                    "{prefix}: SIMD join operand {joined} does not match {source}"
                ));
            }
        }
        _ => {}
    }
}

/// The lane instructions, where their registers are typed: a `simd.select`
/// takes a `bool` mask and cases of its result type at the mask's width; a
/// `simd.extract` and a `simd.reduce` give one lane of the vector's dtype,
/// a `simd.insert` takes one (a `Bool` for `bool` lanes) and gives the
/// vector's type; and a lane index is an `Int`'s `!kgen.scalar<index>`
/// storage, as upstream's `pop.simd.extractelement` and
/// `pop.simd.insertelement` take it.
fn verify_simd_lane_instruction(
    cx: &InstrCx<'_>,
    instruction: &MirInstr,
    errors: &mut Vec<String>,
) {
    let prefix = cx.prefix;
    let mnemonic = crate::mir::text::instruction_mnemonic(instruction);
    let mut expect_vector =
        |register: Reg, role: &str| storage_slots(cx, register, mnemonic, role, errors);
    let lane_of = |dtype: &mojito_types::types::SimdDtype| {
        Some(Ty::from(TyKind::KgenSimd {
            dtype: dtype.clone(),
            width: mojito_types::types::SimdWidth::Known(1),
        }))
    };
    let mut mismatches = Vec::new();
    let mut expect_type = |register: Reg, expected: Option<Ty>, role: &str| {
        if let (Some(found), Some(expected)) = (cx.reg_ty(register), expected)
            && *found != expected
        {
            mismatches.push(format!(
                "{prefix}: {mnemonic} {role} has type {found}, expected {expected}"
            ));
        }
    };
    let index_storage = mojito_types::types::storage_ty(&Ty::int());
    let index_ok = |register: Reg| cx.reg_ty(register).is_none_or(|ty| *ty == index_storage);
    match *instruction {
        MirInstr::SimdSelect {
            dest,
            mask,
            on_true,
            on_false,
        } => {
            let mask_slots = expect_vector(mask, "mask");
            if let Some((dtype, _)) = &mask_slots
                && dtype
                    .known()
                    .is_some_and(|dtype| dtype != mojito_ast::ast::Dtype::Bool)
            {
                errors.push(format!(
                    "{prefix}: {mnemonic} mask has {dtype} lanes, not bool"
                ));
            }
            let result = cx.reg_ty(dest).cloned();
            if let (Some((_, mask_width)), Some(Some((_, width)))) = (
                &mask_slots,
                result
                    .as_ref()
                    .map(|ty| mojito_types::types::kgen_simd_slots(ty.kind())),
            ) && *mask_width != width
            {
                errors.push(format!(
                    "{prefix}: {mnemonic} mask of width {mask_width} selects a result of width {width}"
                ));
            }
            expect_type(on_true, result.clone(), "true case");
            expect_type(on_false, result, "false case");
        }
        MirInstr::SimdExtract { dest, value, index } => {
            let lane = expect_vector(value, "vector").and_then(|(dtype, _)| lane_of(&dtype));
            expect_type(dest, lane, "result");
            if !index_ok(index) {
                errors.push(format!(
                    "{prefix}: {mnemonic} index is not a !kgen.scalar<index>"
                ));
            }
        }
        MirInstr::SimdInsert {
            dest,
            value,
            element,
            index,
        } => {
            let lane = expect_vector(value, "vector").and_then(|(dtype, _)| lane_of(&dtype));
            expect_type(element, lane, "element");
            expect_type(dest, cx.reg_ty(value).cloned(), "result");
            if !index_ok(index) {
                errors.push(format!(
                    "{prefix}: {mnemonic} index is not a !kgen.scalar<index>"
                ));
            }
        }
        MirInstr::SimdReduce { dest, value, .. } => {
            let slots = expect_vector(value, "vector");
            if let Some((dtype, _)) = &slots
                && dtype.known().is_some_and(mojito_ast::ast::Dtype::is_float)
            {
                errors.push(format!("{prefix}: {mnemonic} reduces {dtype} lanes"));
            }
            expect_type(dest, slots.and_then(|(dtype, _)| lane_of(&dtype)), "result");
        }
        _ => {}
    }
    errors.extend(mismatches);
}

/// A `struct.create` builds a declared struct of as many fields as it
/// passes, each typed as declared. A generic struct's field types would
/// need substitution the verifier does not re-derive, as a field
/// projection's do. A closed `SIMD` is its declared instance once the
/// elaborator has run ([`MirDeclarations::struct_instance`]).
fn verify_struct_creation(cx: &InstrCx<'_>, dest: Reg, fields: &[Reg], errors: &mut Vec<String>) {
    let prefix = cx.prefix;
    if let Some(literal) = cx
        .reg_ty(dest)
        .filter(|ty| matches!(ty.kind(), TyKind::Tuple(_) | TyKind::LitRefPack { .. }))
    {
        verify_literal_struct_creation(cx, literal, fields, errors);
        return;
    }
    let declared = cx
        .reg_ty(dest)
        .and_then(|ty| cx.declarations.struct_instance(ty))
        .map(|(declaration, arguments)| (declaration, arguments.is_empty()));
    let Some((declaration, concrete)) = declared else {
        errors.push(format!(
            "{prefix}: struct creation's result is no declared struct"
        ));
        return;
    };
    if declaration.fields.len() != fields.len() {
        errors.push(format!(
            "{prefix}: struct creation passes {} fields to a struct of {}",
            fields.len(),
            declaration.fields.len()
        ));
        return;
    }
    if !concrete {
        return;
    }
    for ((field, expected), value) in declaration.fields.iter().zip(fields) {
        if let Some(found) = cx.reg_ty(*value)
            && !types_compatible(found, expected)
        {
            errors.push(format!(
                "{prefix}: struct creation's field {field} is {found}, declared {expected}"
            ));
        }
    }
}

/// Whether a closure's capture binds the leading parameter `index` of its
/// lifted body `declaration`: a reference parameter, or a `read` one. A
/// method's receiver binds no capture: a closure's storage reaches its
/// method as the receiver of a direct call, never as an environment.
fn capture_binds(declaration: &MirFunctionDeclaration, index: usize) -> bool {
    !declaration.has_receiver
        && (declaration.ref_params.get(index).copied().unwrap_or(false)
            || matches!(
                declaration.param_conventions.get(index),
                Some(None | Some(ArgConvention::Imm))
            ))
}

/// A `scalar.cast` reads a value its target `casts_from` and defines a
/// register of the target type.
/// A `pop` lane op takes its arity's operands, each of the destination's
/// SIMD type when both are typed.
fn verify_pop(
    cx: &InstrCx<'_>,
    dest: Reg,
    op: mojito_types::mlir::PopOp,
    operands: &[Reg],
    errors: &mut Vec<String>,
) {
    let prefix = cx.prefix;
    if operands.len() != op.arity() {
        errors.push(format!(
            "{prefix}: pop.{} takes {} operand(s), got {}",
            op.mnemonic(),
            op.arity(),
            operands.len()
        ));
    }
    let Some(result) = cx.reg_ty(dest) else {
        return;
    };
    if op.is_string_read() {
        let expected = if op == mojito_types::mlir::PopOp::StringSize {
            mojito_types::types::storage_ty(&Ty::int())
        } else {
            mojito_types::types::static_string_address_ty()
        };
        if *result != expected {
            errors.push(format!(
                "{prefix}: pop.{} defines a register of type {result}, not {expected}",
                op.mnemonic()
            ));
        }
        if let Some(found) = operands.first().and_then(|operand| cx.reg_ty(*operand))
            && !matches!(found.kind(), TyKind::KgenString)
        {
            errors.push(format!(
                "{prefix}: pop.{} reads an operand of type {found}, not {}",
                op.mnemonic(),
                mojito_types::types::KGEN_STRING_TYPE_SPELLING
            ));
        }
        return;
    }
    if op == mojito_types::mlir::PopOp::Offset {
        if !matches!(result.kind(), TyKind::KgenPointer { .. }) {
            errors.push(format!(
                "{prefix}: pop.offset defines a register of type {result}, not a `!kgen.pointer`"
            ));
        }
        let mut operand_tys = operands.iter().map(|operand| cx.reg_ty(*operand));
        if let Some(Some(found)) = operand_tys.next()
            && found != result
        {
            errors.push(format!(
                "{prefix}: pop.offset moves an operand of type {found}, not its result's {result}"
            ));
        }
        let index = storage_ty(&Ty::int());
        if let Some(Some(found)) = operand_tys.next()
            && *found != index
        {
            errors.push(format!(
                "{prefix}: pop.offset moves by an operand of type {found}, not {index}"
            ));
        }
        return;
    }
    if op == mojito_types::mlir::PopOp::PointerToIndex {
        let expected = storage_ty(&Ty::int());
        if *result != expected {
            errors.push(format!(
                "{prefix}: pop.{} defines a register of type {result}, not {expected}",
                op.mnemonic()
            ));
        }
        if let Some(found) = operands.first().and_then(|operand| cx.reg_ty(*operand))
            && !matches!(found.kind(), TyKind::KgenPointer { .. })
        {
            errors.push(format!(
                "{prefix}: pop.{} reads an operand of type {found}, not a `!kgen.pointer`",
                op.mnemonic()
            ));
        }
        return;
    }
    if op.is_dtype_code() {
        let (operand, expected) = if op == mojito_types::mlir::PopOp::DtypeToUi8 {
            (Ty::kgen_dtype(), Ty::ui8())
        } else {
            (Ty::ui8(), Ty::kgen_dtype())
        };
        if *result != expected {
            errors.push(format!(
                "{prefix}: pop.{} defines a register of type {result}, not {expected}",
                op.mnemonic()
            ));
        }
        if let Some(found) = operands.first().and_then(|reg| cx.reg_ty(*reg))
            && *found != operand
        {
            errors.push(format!(
                "{prefix}: pop.{} reads an operand of type {found}, not {operand}",
                op.mnemonic()
            ));
        }
        return;
    }
    if op.is_compare() {
        if *result != Ty::i1() {
            errors.push(format!(
                "{prefix}: pop.{} defines a register of type {result}, not i1",
                op.mnemonic()
            ));
        }
        for operand in operands {
            if let Some(found) = cx.reg_ty(*operand)
                && *found != Ty::index()
            {
                errors.push(format!(
                    "{prefix}: pop.{} compares an operand of type {found}, not index",
                    op.mnemonic()
                ));
            }
        }
        return;
    }
    // `index.divs` divides `index` values.
    if mojito_types::types::kgen_simd_slots(result.kind()).is_none() && *result != Ty::index() {
        let mnemonic = format!("pop.{}", op.mnemonic());
        errors.push(non_storage_finding(prefix, &mnemonic, "result", result));
    }
    for operand in operands {
        if let Some(found) = cx.reg_ty(*operand)
            && found != result
        {
            errors.push(format!(
                "{prefix}: pop.{} operand of type {found} where its result is {result}",
                op.mnemonic()
            ));
        }
    }
}

/// An LLVM intrinsic call's destination is never typed `None`: a call
/// with `_type=None` yields nothing, as upstream's op has no result then.
/// Its spread names one of its operands, and that operand is a
/// heterogeneous collector (a tuple once the pack is bound).
fn verify_llvm_intrinsic(cx: &InstrCx<'_>, instruction: &MirInstr, errors: &mut Vec<String>) {
    let prefix = cx.prefix;
    let MirInstr::CallLlvmIntrinsic {
        dest, args, spread, ..
    } = instruction
    else {
        return;
    };
    if let Some(found) = dest.and_then(|dest| cx.reg_ty(dest))
        && found.kind().is_none_or_none_type()
    {
        errors.push(format!(
            "{prefix}: llvm.intrinsic defines a {found} value; a call with `_type=None` yields nothing"
        ));
    }
    let Some(position) = spread else {
        return;
    };
    let position = *position;
    let Some(pack) = args.get(position) else {
        errors.push(format!(
            "{prefix}: llvm.intrinsic spreads operand {position} of {}",
            args.len()
        ));
        return;
    };
    if let Some(found) = cx.reg_ty(*pack)
        && !mojito_types::types::is_heterogeneous_collector(found)
        && !matches!(found.kind(), mojito_types::types::TyKind::Tuple(_))
    {
        errors.push(format!(
            "{prefix}: llvm.intrinsic spreads the non-pack {found}"
        ));
    }
}

/// An external call names a callee of the closed libc table, passes it
/// an argument count its C prototype takes, and defines a value exactly
/// when the prototype returns one: a `void` callee yields nothing, as
/// upstream's op with `_type=None` has no result.
fn verify_external_call(cx: &InstrCx<'_>, instruction: &MirInstr, errors: &mut Vec<String>) {
    let prefix = cx.prefix;
    let MirInstr::ExternalCall { dest, symbol, args } = instruction else {
        return;
    };
    let count = args.len();
    let Some(row) = mojito_types::ffi::callee(symbol) else {
        errors.push(format!(
            "{prefix}: external_call of '{symbol}', which is not in the libc table"
        ));
        return;
    };
    let (min, max) = row.arity();
    if count < min || count > max {
        errors.push(format!(
            "{prefix}: external_call of '{symbol}' passes {count} argument(s)"
        ));
    }
    match (row.ret, dest) {
        (mojito_types::ffi::CType::Void, Some(_)) => errors.push(format!(
            "{prefix}: external_call of the void '{symbol}' defines a value its op does not yield"
        )),
        (mojito_types::ffi::CType::Void, None) | (_, Some(_)) => {}
        (_, None) => errors.push(format!(
            "{prefix}: external_call of '{symbol}' yields no value its op defines"
        )),
    }
}

/// An atomic op addresses its element through a reference capability (a
/// writable one but for a load), and its value operands and result are
/// that element, a vector's storage counting as the vector: a cmpxchg's
/// result is the element beside the stored flag. A store and a fence
/// yield nothing, as upstream's ops have no result, and a fence
/// addresses nothing.
fn verify_atomic(cx: &InstrCx<'_>, instruction: &MirInstr, errors: &mut Vec<String>) {
    use mojito_types::mlir::AtomicOp;
    let MirInstr::Atomic {
        dest,
        op,
        reference,
        operands,
        ..
    } = instruction
    else {
        return;
    };
    let (dest, op, reference) = (*dest, *op, *reference);
    let prefix = cx.prefix;
    let name = op.name();
    if operands.len() != op.value_arity() {
        errors.push(format!(
            "{prefix}: atomic '{name}' takes {} value operand(s), got {}",
            op.value_arity(),
            operands.len()
        ));
    }
    let element = match (op, reference) {
        (AtomicOp::Fence, None) => None,
        (AtomicOp::Fence, Some(_)) => {
            errors.push(format!("{prefix}: atomic 'pop.fence' addresses nothing"));
            return;
        }
        (_, None) => {
            errors.push(format!("{prefix}: atomic '{name}' takes an address"));
            return;
        }
        (_, Some(reference)) => {
            let Some(source) = cx.reg_ty(reference) else {
                return;
            };
            let Some(capability) = reference_capability(source) else {
                errors.push(format!(
                    "{prefix}: atomic '{name}' address has non-reference-capability type {source}"
                ));
                return;
            };
            if op != AtomicOp::Load && !capability.permission.allows_write() {
                errors.push(format!(
                    "{prefix}: atomic '{name}' address of type {source} is immutable"
                ));
            }
            Some(capability.target.clone())
        }
    };
    let held = |ty: &Ty| {
        element
            .as_ref()
            .is_some_and(|element| super::atomic_holds(ty, element))
    };
    for operand in operands {
        if let Some(found) = cx.reg_ty(*operand)
            && !held(found)
        {
            errors.push(format!(
                "{prefix}: atomic '{name}' operand type {found} is not the addressed element"
            ));
        }
    }
    let dest = match (op, dest) {
        (AtomicOp::Store | AtomicOp::Fence, None) => return,
        (AtomicOp::Store | AtomicOp::Fence, Some(_)) => {
            errors.push(format!(
                "{prefix}: atomic '{name}' defines a value its op does not yield"
            ));
            return;
        }
        (_, None) => {
            errors.push(format!(
                "{prefix}: atomic '{name}' yields no value its op defines"
            ));
            return;
        }
        (_, Some(dest)) => dest,
    };
    let Some(result) = cx.reg_ty(dest) else {
        return;
    };
    let fits = match (op, result.kind()) {
        (AtomicOp::Store | AtomicOp::Fence, _) => false,
        (AtomicOp::Cmpxchg { .. }, mojito_types::types::TyKind::Tuple(elements)) => {
            matches!(elements.as_slice(), [value, _] if held(value))
        }
        (AtomicOp::Cmpxchg { .. }, _) => false,
        (AtomicOp::Load | AtomicOp::Rmw(_), _) => held(result),
    };
    if !fits {
        errors.push(format!(
            "{prefix}: atomic '{name}' result type {result} does not fit the op"
        ));
    }
}

fn verify_scalar_cast(
    cx: &InstrCx<'_>,
    dest: Reg,
    value: Reg,
    target: mojito_types::ct::ScalarConversion,
    errors: &mut Vec<String>,
) {
    let prefix = cx.prefix;
    if let Some(found) = cx.reg_ty(value)
        && !target.casts_from(found)
        && !matches!(
            mojito_types::types::kgen_simd_slots(found.kind()),
            Some((_, mojito_types::types::SimdWidth::Known(1)))
        )
    {
        errors.push(format!(
            "{prefix}: scalar cast to {} of the non-scalar {found}",
            target.name()
        ));
    }
    if let Some(found) = cx.reg_ty(dest)
        && *found != target.ty()
    {
        errors.push(format!(
            "{prefix}: scalar cast to {} defines a register of type {found}",
            target.name()
        ));
    }
}

/// A `builtin.cast` retypes an `index` as its `Int` storage or back, so
/// exactly one side is an `index` and the other an `Int`.
/// `select`'s condition is a one-lane `bool` vector, and both cases are
/// held as the destination is (`types::held_alike`).
fn verify_select(
    cx: &InstrCx<'_>,
    dest: Reg,
    condition: Reg,
    cases: [Reg; 2],
    errors: &mut Vec<String>,
) {
    let prefix = cx.prefix;
    if let Some(found) = cx.reg_ty(condition)
        && storage_ty(found) != mojito_types::types::kgen_simd_ty(mojito_ast::ast::Dtype::Bool, 1)
    {
        errors.push(format!(
            "{prefix}: select condition has type {found}, not a one-lane bool vector"
        ));
    }
    let Some(result) = cx.reg_ty(dest) else {
        return;
    };
    for (role, case) in ["true", "false"].into_iter().zip(cases) {
        if let Some(found) = cx.reg_ty(case)
            && !mojito_types::types::held_alike(found, result)
        {
            errors.push(format!(
                "{prefix}: select {role} case has type {found}, expected {result}"
            ));
        }
    }
}

/// Upstream's `kgen.struct.create` verifier over a literal struct: one
/// operand per element, each of that element's type. A `!lit.ref.pack`'s
/// element is a reference to its element type, as at its
/// `lit.ref.pack.create` ([`verify_ref_pack_create`]); a template's
/// struct over a pack still open is judged by the instance that closes it.
fn verify_literal_struct_creation(
    cx: &InstrCx<'_>,
    literal: &Ty,
    fields: &[Reg],
    errors: &mut Vec<String>,
) {
    let prefix = cx.prefix;
    let Some(elements) = mojito_types::types::literal_struct_elements(literal) else {
        return;
    };
    if let TyKind::LitRefPack {
        elements: referents,
        ..
    } = literal.kind()
    {
        if mojito_types::types::pack_spread(referents).is_none() {
            check_pack_references("struct.create", cx, referents, fields, errors);
        }
        return;
    }
    if mojito_types::types::pack_spread(&elements).is_some() {
        return;
    }
    if elements.len() != fields.len() {
        errors.push(format!(
            "{prefix}: struct.create passes {} operands for {} elements",
            fields.len(),
            elements.len()
        ));
        return;
    }
    for (index, (operand, element)) in fields.iter().zip(&elements).enumerate() {
        if let Some(found) = cx.reg_ty(*operand)
            && !types_compatible(found, element)
        {
            errors.push(format!(
                "{prefix}: struct.create operand {index} has type {found}, not {element}"
            ));
        }
    }
}

/// Upstream's `kgen.struct.extract` verifier: the operand is a literal
/// struct, a closed index is below its element count, and the result is
/// that element's type (a reference to it, for a `!lit.ref.pack`). A
/// template's open index or pack is checked by the instance that closes
/// it.
fn verify_struct_extract(
    cx: &InstrCx<'_>,
    dest: Reg,
    base: Reg,
    index: &crate::mir::Const,
    errors: &mut Vec<String>,
) {
    let prefix = cx.prefix;
    let Some(operand) = cx.reg_ty(base) else {
        return;
    };
    let Some(elements) = mojito_types::types::literal_struct_elements(operand) else {
        errors.push(format!(
            "{prefix}: struct.extract operand {operand} is not a literal struct"
        ));
        return;
    };
    let open = match operand.kind() {
        TyKind::LitRefPack { elements, .. } => mojito_types::types::pack_spread(elements).is_some(),
        _ => mojito_types::types::pack_spread(&elements).is_some(),
    };
    let Some(at) = index.index_attribute().filter(|_| !open) else {
        return;
    };
    let Some(element) = usize::try_from(at).ok().and_then(|at| elements.get(at)) else {
        errors.push(format!(
            "{prefix}: struct.extract index {at} is out of bounds of {} elements",
            elements.len()
        ));
        return;
    };
    let compatible = |found: &Ty| match (found.kind(), element.kind()) {
        (TyKind::Ref(found), TyKind::Ref(expected)) => {
            types_compatible(&found.referent, &expected.referent)
        }
        _ => types_compatible(found, element),
    };
    if let Some(found) = cx.reg_ty(dest)
        && !compatible(found)
    {
        errors.push(format!(
            "{prefix}: struct.extract result has type {found}, not element {at}'s {element}"
        ));
    }
}

/// Upstream's `lit.ref.pack.create` verifier: the result is a reference
/// pack with one operand per element, each a reference to that element.
fn verify_ref_pack_create(cx: &InstrCx<'_>, dest: Reg, elems: &[Reg], errors: &mut Vec<String>) {
    let prefix = cx.prefix;
    let Some(TyKind::LitRefPack { elements, .. }) = cx.reg_ty(dest).map(Ty::kind) else {
        errors.push(format!(
            "{prefix}: lit.ref.pack.create result is not a reference pack"
        ));
        return;
    };
    if mojito_types::types::pack_spread(elements).is_some() {
        return;
    }
    check_pack_references("lit.ref.pack.create", cx, elements, elems, errors);
}

/// The operands `op` builds a reference pack of `elements` from: one per
/// element, each a reference to that element.
fn check_pack_references(
    op: &str,
    cx: &InstrCx<'_>,
    elements: &[Ty],
    elems: &[Reg],
    errors: &mut Vec<String>,
) {
    let prefix = cx.prefix;
    if elements.len() != elems.len() {
        errors.push(format!(
            "{prefix}: {op} passes {} operands for {} elements",
            elems.len(),
            elements.len()
        ));
        return;
    }
    for (index, (operand, element)) in elems.iter().zip(elements).enumerate() {
        match cx.reg_ty(*operand).map(Ty::kind) {
            Some(TyKind::Ref(reference)) if types_compatible(&reference.referent, element) => {}
            Some(found) => errors.push(format!(
                "{prefix}: {op} operand {index} has type {found}, not a reference to {element}"
            )),
            None => errors.push(format!("{prefix}: {op} operand {index} has no type")),
        }
    }
}

/// Upstream's `lit.ref.pack.concat` verifier: at least one operand, each a
/// reference pack of the result's mutability, and the result's elements
/// the operands' in order. A list still open (an unpacked pack's) is
/// judged by the instance that closes it.
fn verify_ref_pack_concat(cx: &InstrCx<'_>, dest: Reg, packs: &[Reg], errors: &mut Vec<String>) {
    let prefix = cx.prefix;
    let Some(TyKind::LitRefPack {
        elements,
        mutability,
        ..
    }) = cx.reg_ty(dest).map(Ty::kind)
    else {
        errors.push(format!(
            "{prefix}: lit.ref.pack.concat result is not a reference pack"
        ));
        return;
    };
    if packs.is_empty() {
        errors.push(format!("{prefix}: lit.ref.pack.concat has no operand"));
        return;
    }
    let mut concatenated = Vec::new();
    for (index, pack) in packs.iter().enumerate() {
        match cx.reg_ty(*pack).map(Ty::kind) {
            Some(TyKind::LitRefPack {
                elements: operand,
                mutability: own,
                ..
            }) if own == mutability => concatenated.extend(operand.iter().cloned()),
            Some(found) => errors.push(format!(
                "{prefix}: lit.ref.pack.concat operand {index} has type {found}, not a reference \
                 pack of the result's mutability"
            )),
            None => errors.push(format!(
                "{prefix}: lit.ref.pack.concat operand {index} has no type"
            )),
        }
    }
    check_concatenated_elements("lit.ref.pack.concat", cx, elements, &concatenated, errors);
}

/// Upstream's `kgen.struct.concat` verifier: every operand and the result
/// are literal structs, the result's elements the operands' in order.
fn verify_struct_concat(cx: &InstrCx<'_>, dest: Reg, structs: &[Reg], errors: &mut Vec<String>) {
    let prefix = cx.prefix;
    let Some(elements) = cx
        .reg_ty(dest)
        .and_then(mojito_types::types::literal_struct_elements)
    else {
        errors.push(format!(
            "{prefix}: kgen.struct.concat result is not a literal struct"
        ));
        return;
    };
    let mut concatenated = Vec::new();
    for (index, operand) in structs.iter().enumerate() {
        match cx
            .reg_ty(*operand)
            .map(|ty| (ty, mojito_types::types::literal_struct_elements(ty)))
        {
            Some((_, Some(operand))) => concatenated.extend(operand),
            Some((found, None)) => errors.push(format!(
                "{prefix}: kgen.struct.concat operand {index} has type {found}, not a literal \
                 struct"
            )),
            None => errors.push(format!(
                "{prefix}: kgen.struct.concat operand {index} has no type"
            )),
        }
    }
    check_concatenated_elements("kgen.struct.concat", cx, &elements, &concatenated, errors);
}

/// A closed concatenation's result elements are its operands' in order.
fn check_concatenated_elements(
    op: &str,
    cx: &InstrCx<'_>,
    elements: &[Ty],
    concatenated: &[Ty],
    errors: &mut Vec<String>,
) {
    // A spread stands for a list still open, whether as an element or as
    // the pointee of a lowered reference pack's element pointer.
    let open = |list: &[Ty]| {
        list.iter().any(|element| {
            let element = match element.kind() {
                TyKind::KgenPointer { element, .. } => element,
                TyKind::Ref(reference) => &reference.referent,
                _ => element,
            };
            mojito_types::types::pack_spread(std::slice::from_ref(element)).is_some()
                || mojito_types::types::list_spread(element).is_some()
        })
    };
    if open(elements) || open(concatenated) {
        return;
    }
    let compatible = |found: &Ty, expected: &Ty| match (found.kind(), expected.kind()) {
        (TyKind::Ref(found), TyKind::Ref(expected)) => {
            types_compatible(&found.referent, &expected.referent)
        }
        _ => types_compatible(found, expected),
    };
    if elements.len() != concatenated.len()
        || !elements
            .iter()
            .zip(concatenated)
            .all(|(element, operand)| compatible(element, operand))
    {
        errors.push(format!(
            "{}: {op} result's {} elements are not its operands' {}",
            cx.prefix,
            elements.len(),
            concatenated.len()
        ));
    }
}

/// Upstream's `kgen.struct.load_indirect` verifier: the operand is a
/// reference pack and the result the literal struct of its elements.
fn verify_load_indirect(cx: &InstrCx<'_>, dest: Reg, pack: Reg, errors: &mut Vec<String>) {
    let prefix = cx.prefix;
    let Some(operand) = cx.reg_ty(pack) else {
        return;
    };
    // A template's struct over a list of pointers still open is judged by
    // the instance that closes it.
    if let TyKind::Tuple(elements) = operand.kind()
        && let [spread] = elements.as_slice()
        && mojito_types::types::list_spread(spread).is_some()
    {
        if cx
            .reg_ty(dest)
            .is_some_and(|found| !matches!(found.kind(), TyKind::Tuple(_)))
        {
            errors.push(format!(
                "{prefix}: kgen.struct.load_indirect result is not a literal struct"
            ));
        }
        return;
    }
    let Some(pointees) = mojito_types::types::pointer_struct_pointees(operand) else {
        errors.push(format!(
            "{prefix}: kgen.struct.load_indirect operand {operand} is not a `!kgen.struct` of \
             `!kgen.pointer`s"
        ));
        return;
    };
    let loaded: Ty = TyKind::Tuple(pointees).into();
    if let Some(found) = cx.reg_ty(dest)
        && !types_compatible(found, &loaded)
    {
        errors.push(format!(
            "{prefix}: kgen.struct.load_indirect result has type {found}, not {loaded}"
        ));
    }
}

/// Upstream's `pop.array` verifiers: the value is the array's element
/// type, `array.replace` keeps its array's type, and a closed index is below
/// a known size. A template's open index or size is checked by the
/// instance that closes it.
fn verify_array_op(cx: &InstrCx<'_>, instruction: &MirInstr, errors: &mut Vec<String>) {
    let prefix = cx.prefix;
    let (op, array, value, index) = match instruction {
        MirInstr::ArrayRepeat { dest, value } => ("repeat", *dest, *value, None),
        MirInstr::ArrayGet { dest, array, index } => ("get", *array, *dest, Some(index)),
        MirInstr::ArrayReplace {
            dest,
            array,
            value,
            index,
        } => {
            if let (Some(result), Some(operand)) = (cx.reg_ty(*dest), cx.reg_ty(*array))
                && !types_compatible(result, operand)
            {
                errors.push(format!(
                    "{prefix}: array.replace result {result} is not its array's type {operand}"
                ));
            }
            ("replace", *array, *value, Some(index))
        }
        _ => return,
    };
    let Some(TyKind::PopArray { size, element }) = cx.reg_ty(array).map(Ty::kind) else {
        errors.push(format!("{prefix}: array.{op} over a non-array register"));
        return;
    };
    if let Some(found) = cx.reg_ty(value)
        && !types_compatible(found, element)
    {
        errors.push(format!(
            "{prefix}: array.{op} value has type {found}, not the element type {element}"
        ));
    }
    if let (Some(index), Some(size)) = (
        index.and_then(crate::mir::Const::index_attribute),
        size.known(),
    ) && u64::try_from(index).map_or(true, |index| index >= size)
    {
        errors.push(format!(
            "{prefix}: array.{op} index {index} is out of bounds of {size} elements"
        ));
    }
}

/// Upstream's `pop.array.gep` verifier: the operand is a `!kgen.pointer`
/// to a `!pop.array`, the index an `index`, and the result a
/// `!kgen.pointer` to the array's element type.
fn verify_array_gep(cx: &InstrCx<'_>, dest: Reg, array: Reg, index: Reg, errors: &mut Vec<String>) {
    let prefix = cx.prefix;
    let element = cx.reg_ty(array).and_then(|pointer| match pointer.kind() {
        TyKind::KgenPointer { element: array, .. } => match array.kind() {
            TyKind::PopArray { element, .. } => Some(element.clone()),
            _ => None,
        },
        _ => None,
    });
    let Some(element) = element else {
        errors.push(format!(
            "{prefix}: array.gep over a register that is no `!kgen.pointer` to a `!pop.array`"
        ));
        return;
    };
    let expected = mojito_types::types::storage_ty(&Ty::int());
    if let Some(found) = cx.reg_ty(index)
        && *found != expected
    {
        errors.push(format!(
            "{prefix}: array.gep index has type {found}, not {expected}"
        ));
    }
    if let Some(result) = cx.reg_ty(dest)
        && !matches!(result.kind(), TyKind::KgenPointer { element: found, .. }
            if types_compatible(found, &element))
    {
        errors.push(format!(
            "{prefix}: array.gep result {result} is not a `!kgen.pointer` to its element type \
             {element}"
        ));
    }
}

/// Upstream's verifiers of the lowered memory ops: each address operand
/// is a `!kgen.pointer` (a `pop.load` or `pop.store` also takes a
/// `!lit.ref`, whose origin erases at the waist, as `ref.read` and
/// `ref.write` merged into them), and a result or stored value is typed as
/// the element it addresses, or one `LowerLIT` makes the same type
/// (`lit_lowered_type`). `pop.stack_allocation`'s result is a
/// `!kgen.pointer`; `kgen.struct.gep` indexes a field of the struct its
/// operand addresses, and `pop.variant.bitcast` an alternative of the
/// `Variant`; `pop.variant.discr_gep` addresses the tag, at the variant
/// layout's `u32` width.
pub(super) fn verify_lowered_memory(
    cx: &InstrCx<'_>,
    instruction: &MirInstr,
    errors: &mut Vec<String>,
) {
    let prefix = cx.prefix;
    let op = crate::mir::text::instruction_mnemonic(instruction);
    let accessed = matches!(
        instruction,
        MirInstr::PopLoad { .. } | MirInstr::PopStore { .. }
    );
    // A load or store reads through a `!lit.ref` too, and through a
    // `Pointer`, which upstream flattens to its one `!kgen.pointer` field
    // (`SingletonTypeHelper`).
    let pointee = |reg: Reg| match cx.reg_ty(reg).map(Ty::kind) {
        Some(TyKind::KgenPointer { element, .. }) => Some(element),
        Some(address) if accessed => address.address_parts().map(|(element, _)| element),
        _ => None,
    };
    let mut check_address = |reg: Reg, what: &str| {
        let found = pointee(reg);
        if found.is_none() && cx.reg_ty(reg).is_some() {
            errors.push(format!(
                "{prefix}: {op} {what} %r{} is no `!kgen.pointer`",
                reg.0
            ));
        }
        found
    };
    let (dest, expected) = match instruction {
        MirInstr::StackAllocation { dest, .. } | MirInstr::GlobalConstant { dest, .. } => {
            check_address(*dest, "result");
            return;
        }
        MirInstr::PopLoad { dest, pointer } => {
            let Some(element) = check_address(*pointer, "operand") else {
                return;
            };
            if let Some(found) = cx.reg_ty(*dest)
                && !super::accessible_as(found, element)
            {
                errors.push(format!(
                    "{prefix}: pop.load result has type {found}, not the element type {element}"
                ));
            }
            return;
        }
        MirInstr::PopStore { value, pointer } => {
            let Some(element) = check_address(*pointer, "operand") else {
                return;
            };
            if let Some(found) = cx.reg_ty(*value)
                && !super::accessible_as(found, element)
            {
                errors.push(format!(
                    "{prefix}: pop.store value has type {found}, not the element type {element}"
                ));
            }
            return;
        }
        MirInstr::StructGep {
            dest,
            container,
            index,
        } => {
            let Some(container) = check_address(*container, "operand") else {
                return;
            };
            let Some(index) = index.known() else {
                return;
            };
            if mojito_types::types::is_symbolic(container) {
                return;
            }
            let Some(fields) = cx.declarations.struct_gep_fields(container) else {
                errors.push(format!(
                    "{prefix}: kgen.struct.gep over a pointer to {container}, which is no struct"
                ));
                return;
            };
            let Some(field) = fields.get(index) else {
                errors.push(format!(
                    "{prefix}: kgen.struct.gep index {index} is out of bounds of {} fields",
                    fields.len()
                ));
                return;
            };
            (*dest, field.clone())
        }
        MirInstr::VariantBitcast {
            dest,
            variant,
            index,
        } => {
            let Some(variant) = check_address(*variant, "operand") else {
                return;
            };
            let TyKind::Variant(alternatives) = variant.kind() else {
                errors.push(format!(
                    "{prefix}: pop.variant.bitcast over a pointer to {variant}, which is no Variant"
                ));
                return;
            };
            let Some(at) = index.known() else {
                return;
            };
            let Some(payload) = alternatives.get(at) else {
                errors.push(format!(
                    "{prefix}: pop.variant.bitcast index {at} is out of bounds of {} alternatives",
                    alternatives.len()
                ));
                return;
            };
            (*dest, payload.clone())
        }
        MirInstr::VariantDiscrGep { dest, variant } => {
            let Some(variant) = check_address(*variant, "operand") else {
                return;
            };
            if !matches!(variant.kind(), TyKind::Variant(_)) {
                errors.push(format!(
                    "{prefix}: pop.variant.discr_gep over a pointer to {variant}, which is no Variant"
                ));
                return;
            }
            (*dest, variant_discriminant_ty())
        }
        _ => return,
    };
    if let Some(result) = cx.reg_ty(dest)
        && !matches!(result.kind(), TyKind::KgenPointer { element: found, .. }
            if super::accessible_as(found, &expected))
    {
        errors.push(format!(
            "{prefix}: {op} result {result} is not a `!kgen.pointer` to {expected}"
        ));
    }
}

/// The `!kgen.scalar` a `pop.variant.discr_gep` addresses: the variant
/// layout's `u32` tag.
fn variant_discriminant_ty() -> Ty {
    mojito_types::types::kgen_simd_ty(mojito_ast::ast::Dtype::UInt32, 1)
}

/// A `pointer.convert` retypes an address among a `Pointer`, a
/// `!kgen.pointer`, and a `!lit.ref` of one element; origins erase at the
/// waist, as they do for a `Pointer`.
pub(super) fn verify_pointer_convert(
    cx: &InstrCx<'_>,
    dest: Reg,
    value: Reg,
    errors: &mut Vec<String>,
) {
    let (Some(to), Some(from)) = (cx.reg_ty(dest), cx.reg_ty(value)) else {
        return;
    };
    let element = |ty: &Ty| match ty.kind() {
        TyKind::KgenPointer { element, .. }
        | TyKind::Ref(mojito_types::origin::RefTy {
            referent: element, ..
        }) => Some(element.clone()),
        pointer => pointer.pointer_layout().map(|(element, _)| element.clone()),
    };
    let (Some(to_element), Some(from_element)) = (element(to), element(from)) else {
        errors.push(format!(
            "{}: pointer conversion from {from} to {to} is not among `Pointer`, \
             `!kgen.pointer`, and `!lit.ref`",
            cx.prefix
        ));
        return;
    };
    if !super::types::types_compatible(&from_element, &to_element) {
        errors.push(format!(
            "{}: pointer conversion from {from} to {to} changes the element type",
            cx.prefix
        ));
    }
    if let (Some(to_space), Some(from_space)) = (
        to.kind()
            .pointer_address_space()
            .and_then(|space| space.known()),
        from.kind()
            .pointer_address_space()
            .and_then(|space| space.known()),
    ) && to_space != from_space
    {
        errors.push(format!(
            "{}: pointer conversion from {from} to {to} changes the address space",
            cx.prefix
        ));
    }
}

/// `pop.pointer.bitcast` retypes a `Pointer`'s pointee or address space
/// and keeps its origin, as `unsafe_bitcast` declares its result
/// `Pointer[U, Self.origin]`, or retypes one `!kgen.pointer` to another,
/// as upstream's op does.
pub(super) fn verify_pointer_bitcast(
    cx: &InstrCx<'_>,
    dest: Reg,
    value: Reg,
    errors: &mut Vec<String>,
) {
    let (Some(to), Some(from)) = (cx.reg_ty(dest), cx.reg_ty(value)) else {
        return;
    };
    if matches!(
        (to.kind(), from.kind()),
        (TyKind::KgenPointer { .. }, TyKind::KgenPointer { .. })
    ) {
        return;
    }
    let (Some(to_reference), Some(from_reference)) = (to.pointer_lit_ref(), from.pointer_lit_ref())
    else {
        errors.push(format!(
            "{}: pointer bitcast from {from} to {to} is not between two `Pointer`s",
            cx.prefix
        ));
        return;
    };
    if to_reference.mutability.known() != from_reference.mutability.known() {
        errors.push(format!(
            "{}: pointer bitcast from {from} to {to} changes the origin's mutability",
            cx.prefix
        ));
    }
}

fn verify_builtin_cast(cx: &InstrCx<'_>, dest: Reg, value: Reg, errors: &mut Vec<String>) {
    let (Some(to), Some(from)) = (cx.reg_ty(dest), cx.reg_ty(value)) else {
        return;
    };
    let (to, from) = (&storage_ty(to), &storage_ty(from));
    let pairs = [
        (Ty::index(), storage_ty(&Ty::int())),
        (
            Ty::i1(),
            mojito_types::types::kgen_simd_ty(mojito_ast::ast::Dtype::Bool, 1),
        ),
        (
            Ty::ui8(),
            mojito_types::types::kgen_simd_ty(mojito_ast::ast::Dtype::UInt8, 1),
        ),
    ];
    if !pairs.iter().any(|(builtin, storage)| {
        (from == builtin && to == storage) || (from == storage && to == builtin)
    }) {
        errors.push(format!(
            "{}: builtin cast from {from} to {to} is not between `index` and `Int`, \
             `i1` and `Scalar[DType.bool]`, or `ui8` and `Scalar[DType.uint8]`",
            cx.prefix
        ));
    }
}

/// Each element of a `tuple.make` reaches its element type converted, as
/// upstream's `Tuple.__init__(var *args: *Ts)` binds each at its `Ts`.
fn verify_tuple_elements(
    cx: &InstrCx<'_>,
    elems: &[Reg],
    element_types: &[Ty],
    errors: &mut Vec<String>,
) {
    for (element, expected) in elems.iter().zip(element_types) {
        if let Some(found) = cx.reg_ty(*element)
            && !types_compatible(found, expected)
        {
            errors.push(format!(
                "{}: tuple element %r{} has type {found}, declared {expected}",
                cx.prefix, element.0
            ));
        }
    }
}

/// Whether `found` and `expected` are one address typed two ways: a
/// `Pointer` or a reference and a reference to the same element in the
/// same address space, which `lit.ref.to_pointer` retypes without changing
/// it (a pack element's address bound to a `!lit.ref` parameter slot).
/// A `ref` binding's slot is never such a target: a binding keeps its
/// declared mutability, which this retyping would erase.
/// The elements compare with their origins erased ([`erase_origins`]): an
/// inlined instance's slot spells its element as the instance does, while
/// the caller's register keeps the origins its own types name.
///
/// [`erase_origins`]: mojito_types::types::erase_origins
fn same_address(found: &Ty, expected: &Ty) -> bool {
    let address = |ty: &Ty| match ty.kind() {
        TyKind::Ref(reference) => Some((
            reference.referent.clone(),
            reference.address_space.clone(),
            true,
        )),
        pointer => Some((
            pointer
                .pointer_layout()
                .map(|(element, _)| element)?
                .clone(),
            pointer.pointer_address_space()?,
            false,
        )),
    };
    match (address(found), address(expected)) {
        (Some((element, space, found_lit)), Some((expected_element, expected_space, lit))) => {
            (found_lit || lit)
                && space == expected_space
                && (element == expected_element
                    || mojito_types::types::erase_origins(&element)
                        == mojito_types::types::erase_origins(&expected_element))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use crate::mir::{MirBlock, MirDeclarations, MirFunction, MirInstr, MirProgram, MirTerm, Reg};
    use mojito_types::types::{AddressSpaceSlot, Ty, TyKind, VariantIndex};
    use std::collections::HashMap;

    fn pointer(element: Ty) -> Ty {
        Ty::kgen_pointer(element, AddressSpaceSlot::GENERIC)
    }

    /// The findings naming `instruction`'s op, its registers typed by
    /// `reg_types` in order.
    fn findings(instruction: MirInstr, reg_types: Vec<Ty>) -> Vec<String> {
        let op = crate::mir::text::instruction_mnemonic(&instruction);
        let function = MirFunction {
            body: MirBlock {
                instrs: vec![instruction.into()],
                term: MirTerm::Return(None),
            },
            n_regs: reg_types.len() as u32,
            reg_types: reg_types
                .into_iter()
                .enumerate()
                .map(|(index, ty)| (index as u32, ty))
                .collect::<HashMap<_, _>>(),
            ..MirFunction::default()
        };
        let program = MirProgram {
            functions: vec![("f".into(), function)],
            declarations: MirDeclarations::default(),
            invariant_errors: Vec::new(),
        };
        super::super::verify(&program)
            .into_iter()
            .filter(|finding| finding.contains(op))
            .collect()
    }

    fn pair() -> Ty {
        TyKind::Tuple(vec![Ty::int(), Ty::bool()]).into()
    }

    fn variant() -> Ty {
        TyKind::Variant(vec![Ty::int(), Ty::bool()]).into()
    }

    /// The atomic `op` through `%r0`, a mutable reference to an `Int`,
    /// over `operands`, into `dest`.
    fn atomic(op: mojito_types::mlir::AtomicOp, operands: Vec<Reg>, dest: Option<Reg>) -> MirInstr {
        use mojito_types::ct::CtValue;
        MirInstr::Atomic {
            dest,
            op,
            reference: (op != mojito_types::mlir::AtomicOp::Fence).then_some(Reg(0)),
            operands,
            ordering: crate::mir::Const::Value(CtValue::MlirAttr(
                "#pop.atomic_ordering<seq_cst>".into(),
            )),
            failure_ordering: None,
            syncscope: None,
        }
    }

    fn int_reference() -> Ty {
        use mojito_types::origin::{Mutability, Origin, RefTy};
        Ty::lit_ref(RefTy {
            referent: Ty::int(),
            origin: Origin::Untracked { mutable: true },
            mutability: Mutability::Mutable,
            address_space: AddressSpaceSlot::GENERIC,
        })
    }

    /// An atomic store and a fence yield nothing, as upstream's ops have
    /// no result, and a load yields its value.
    #[test]
    fn only_an_atomic_that_yields_a_value_defines_one() {
        use mojito_types::mlir::AtomicOp;
        let types = || vec![int_reference(), Ty::int(), Ty::none_type()];
        let store = |dest| atomic(AtomicOp::Store, vec![Reg(1)], dest);
        assert!(findings(store(None), types()).is_empty());
        let found = findings(store(Some(Reg(2))), types());
        assert!(
            found
                .iter()
                .any(|f| f.contains("defines a value its op does not yield")),
            "{found:?}"
        );
        let found = findings(atomic(AtomicOp::Fence, Vec::new(), Some(Reg(2))), types());
        assert!(
            found
                .iter()
                .any(|f| f.contains("defines a value its op does not yield")),
            "{found:?}"
        );
        assert!(findings(atomic(AtomicOp::Load, Vec::new(), Some(Reg(1))), types()).is_empty());
        let found = findings(atomic(AtomicOp::Load, Vec::new(), None), types());
        assert!(
            found
                .iter()
                .any(|f| f.contains("yields no value its op defines")),
            "{found:?}"
        );
    }

    /// An external call defines a value exactly when its C callee returns
    /// one: a `void` callee yields nothing.
    #[test]
    fn only_an_external_call_of_a_value_returning_callee_defines_one() {
        let call = |symbol: &str, dest| MirInstr::ExternalCall {
            dest,
            symbol: symbol.into(),
            args: vec![Reg(0)],
        };
        let types = || vec![pointer(Ty::int()), Ty::none_type(), Ty::int()];
        assert!(findings(call("mjrt_free", None), types()).is_empty());
        let found = findings(call("mjrt_free", Some(Reg(1))), types());
        assert!(
            found
                .iter()
                .any(|f| f.contains("defines a value its op does not yield")),
            "{found:?}"
        );
        let found = findings(call("strlen", None), types());
        assert!(
            found
                .iter()
                .any(|f| f.contains("yields no value its op defines")),
            "{found:?}"
        );
    }

    /// An LLVM intrinsic call with `_type=None` has no destination, so
    /// none is typed `None`.
    #[test]
    fn an_llvm_intrinsic_call_defines_no_none_value() {
        use mojito_types::ct::CtValue;
        let call = |dest| MirInstr::CallLlvmIntrinsic {
            dest,
            intrinsic: crate::mir::Const::Value(CtValue::KgenString("llvm.donothing".into())),
            has_side_effect: crate::mir::Const::Value(CtValue::Bool(true)),
            args: Vec::new(),
            spread: None,
        };
        assert!(findings(call(None), vec![Ty::none()]).is_empty());
        let found = findings(call(Some(Reg(0))), vec![Ty::none()]);
        assert!(
            found.iter().any(|f| f.contains("yields nothing")),
            "{found:?}"
        );
    }

    #[test]
    fn a_stack_allocation_is_a_kgen_pointer() {
        let allocation = || MirInstr::StackAllocation {
            dest: Reg(0),
            name: Some("x".into()),
        };
        assert!(findings(allocation(), vec![pointer(Ty::int())]).is_empty());
        assert_eq!(findings(allocation(), vec![Ty::int()]).len(), 1);
    }

    #[test]
    fn a_lifetime_marker_names_each_allocation_once() {
        let marked = |values: Vec<u32>| {
            let function = MirFunction {
                body: MirBlock {
                    instrs: vec![
                        MirInstr::StackAllocation {
                            dest: Reg(0),
                            name: Some("x".into()),
                        }
                        .into(),
                        MirInstr::StackAllocLifetimeStart {
                            values: values.iter().copied().map(Reg).collect(),
                        }
                        .into(),
                        MirInstr::StackAllocLifetimeEnd {
                            values: values.into_iter().map(Reg).collect(),
                        }
                        .into(),
                    ],
                    term: MirTerm::Return(None),
                },
                n_regs: 2,
                reg_types: HashMap::from([(0, pointer(Ty::int())), (1, pointer(Ty::int()))]),
                ..MirFunction::default()
            };
            let program = MirProgram {
                functions: vec![("f".into(), function)],
                declarations: MirDeclarations::default(),
                invariant_errors: Vec::new(),
            };
            super::super::verify(&program)
                .into_iter()
                .filter(|finding| finding.contains("pop.stack_alloc.lifetime"))
                .collect::<Vec<_>>()
        };
        assert!(marked(vec![0]).is_empty());
        let unallocated = marked(vec![1]);
        assert_eq!(unallocated.len(), 2, "{unallocated:?}");
        assert!(unallocated[0].contains("%r1 is no pop.stack_allocation"));
        let repeated = marked(vec![0, 0]);
        assert_eq!(repeated.len(), 2, "{repeated:?}");
        assert!(repeated[0].contains("names %r0 twice"));
    }

    #[test]
    fn a_load_and_a_store_are_typed_at_the_pointee() {
        let load = || MirInstr::PopLoad {
            dest: Reg(1),
            pointer: Reg(0),
        };
        let store = || MirInstr::PopStore {
            value: Reg(1),
            pointer: Reg(0),
        };
        for op in [load, store] {
            assert!(findings(op(), vec![pointer(Ty::int()), Ty::int()]).is_empty());
            assert_eq!(
                findings(op(), vec![pointer(Ty::int()), Ty::bool()]).len(),
                1
            );
            assert_eq!(findings(op(), vec![Ty::int(), Ty::int()]).len(), 1);
        }
    }

    #[test]
    fn a_struct_gep_addresses_its_field() {
        let gep = |index| MirInstr::StructGep {
            dest: Reg(1),
            container: Reg(0),
            index: mojito_types::types::FieldIndex::Known(index),
        };
        assert!(findings(gep(1), vec![pointer(pair()), pointer(Ty::bool())]).is_empty());
        assert_eq!(
            findings(gep(1), vec![pointer(pair()), pointer(Ty::int())]).len(),
            1
        );
        assert_eq!(
            findings(gep(2), vec![pointer(pair()), pointer(Ty::int())]).len(),
            1
        );
        assert_eq!(
            findings(gep(0), vec![pointer(Ty::none()), pointer(Ty::int())]).len(),
            1
        );
    }

    #[test]
    fn a_variant_gep_addresses_its_payload_or_its_tag() {
        let bitcast = |index| MirInstr::VariantBitcast {
            dest: Reg(1),
            variant: Reg(0),
            index: VariantIndex::Known(index),
        };
        assert!(findings(bitcast(1), vec![pointer(variant()), pointer(Ty::bool())]).is_empty());
        assert_eq!(
            findings(bitcast(0), vec![pointer(variant()), pointer(Ty::bool())]).len(),
            1
        );
        assert_eq!(
            findings(bitcast(2), vec![pointer(variant()), pointer(Ty::bool())]).len(),
            1
        );
        let discr = || MirInstr::VariantDiscrGep {
            dest: Reg(1),
            variant: Reg(0),
        };
        let tag = pointer(super::variant_discriminant_ty());
        assert!(findings(discr(), vec![pointer(variant()), tag.clone()]).is_empty());
        assert_eq!(findings(discr(), vec![pointer(pair()), tag]).len(), 1);
        assert_eq!(
            findings(discr(), vec![pointer(variant()), pointer(Ty::int())]).len(),
            1
        );
    }

    #[test]
    fn a_pointer_to_an_erased_pointee_is_accessed_as_any_pointer_in_its_space() {
        use mojito_types::origin::{Mutability, Origin};
        let pointer_to = |element: Ty, space: AddressSpaceSlot| {
            Ty::pointer(
                element,
                Origin::Untracked { mutable: false },
                &Mutability::Immutable,
                space,
            )
        };
        let erased = pointer_to(Ty::none(), AddressSpaceSlot::GENERIC);
        let kept = pointer_to(Ty::int(), AddressSpaceSlot::GENERIC);
        assert!(super::super::accessible_as(&kept, &erased));
        assert!(super::super::accessible_as(&erased, &kept));
        assert!(!super::super::accessible_as(&Ty::int(), &erased));
        let elsewhere = pointer_to(Ty::int(), AddressSpaceSlot::Known(1));
        assert!(!super::super::accessible_as(&elsewhere, &erased));
    }
}
