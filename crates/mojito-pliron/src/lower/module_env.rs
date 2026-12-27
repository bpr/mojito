//! Module-wide pieces of the lowering: compiled-signature and contract-ABI
//! construction, the callable-value thunks, the synthesized `main` exe
//! wrapper, the target-attribute stamp, and the string and static-image
//! globals.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use crate::kgen_to_llvm::type_converter::TypeConverter;
use mojito_ast::call::LayoutSlot;
use mojito_ast::lang_items::LangItem;
use mojito_dialect::call_contract::owned_convention;
use mojito_dialect::display::known_space;
use mojito_dialect::kgen::param::value::{PayloadValue, constant_of};
use mojito_dialect::kgen::types::{
    FuncType as KgenFuncType, GeneratorType, NeverType, NoneType, PointerType as KgenPointerType,
};
use mojito_dialect::lit::signature::PayloadRefArg;
use mojito_dialect::lit::types::StructType as LitStructType;
use mojito_dialect::mangling::instance_symbol;
use mojito_dialect::types::PayloadTyArg;
use mojito_types::param_expr::ParamError;
use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::printable::Printable;
use pliron_llvm::attributes::{AggregateAttr, SymbolAddrAttr};
use pliron_llvm::types::{StructLayout, StructType};

/// The `invoke` thunk named `name` adapting compiled `target` to the
/// uniform indirect-call ABI, its body emitted, not yet in a module.
/// `captures` counts the leading capture parameters (none for a bare
/// function value). The thunk takes `[outcome*|sret*], env*, params...`,
/// rebuilds the target's leading capture arguments from the record, one
/// captured place's address per pointer slot, and forwards everything
/// else unchanged, out-pointer included, so a raising target's tagged
/// outcome flows through untouched.
pub fn thunk_function(
    ctx: &mut Context,
    name: Identifier,
    target: &FnSignature,
    captures: usize,
) -> FuncOp {
    let ptr_ty: TypeHandle = PointerType::get(ctx, 0).into();
    let receiver = ThunkReceiver::of(target, captures);
    let has_out =
        target.sret.is_some() || target.outcome.is_some() || receiver == ThunkReceiver::OutPointer;
    let mut param_handles: Vec<TypeHandle> = Vec::new();
    if has_out {
        param_handles.push(ptr_ty);
    }
    param_handles.push(ptr_ty);
    let forwarded = target.params.len() - usize::from(receiver != ThunkReceiver::Forwarded);
    for (index, param) in target
        .params
        .iter()
        .enumerate()
        .take(forwarded)
        .skip(captures)
    {
        let by_reference = target.ref_params.get(index).copied().unwrap_or(false);
        match param {
            _ if by_reference => param_handles.push(ptr_ty),
            LowerTy::Scalar(scalar) => param_handles.push(scalar.handle(ctx)),
            LowerTy::Aggregate { .. } => param_handles.push(ptr_ty),
            LowerTy::ZeroSized => {}
        }
    }
    let result = match receiver {
        ThunkReceiver::Scalar(scalar) => scalar.handle(ctx),
        _ => target.func_ty.deref(ctx).result_type(),
    };
    let thunk_ty = FuncType::get(ctx, result, param_handles, false);
    let func = FuncOp::new(ctx, name, thunk_ty);
    emit_thunk_body(ctx, func, target, (captures, receiver), has_out);
    func
}

/// The native signature of the function `name`, whose operands bind as
/// `operands` and whose call gives back `results`, none for a body no
/// declaration types: the one classification every function takes
/// (`docs/notes/dialect-lowering.md`, decision 4). Its slots are
/// typed by `slot_tys` and bound as `bindings` says
/// ([`mojito_dialect::call_bindings::parameter_bindings_of`]), and
/// `converter` gives each type's representation. A slot its entry types
/// by nothing is refused.
pub fn native_signature(
    ctx: &Context,
    name: &str,
    (operands, results): (&CalleeSignature, Option<CalleeResults>),
    (slot_tys, bindings): (&[Option<TypeHandle>], Vec<ParameterBinding>),
    converter: &TypeConverter,
) -> Result<FnSignature, PlironError> {
    let refuse = |construct: String| PlironError {
        function: Some(name.to_string()),
        kind: PlironErrorKind::Unsupported { construct },
        location: None,
    };
    let layout = converter.layout();
    let none: TypeHandle = NoneType::get(ctx).into();
    let ret_ty = results.map_or(none, |results| results.returned);
    let can_raise = results.is_some_and(|results| results.can_raise(ctx));
    let returns_reference = results.is_some_and(|results| results.returns_reference);
    let (result, returns_value, ret, sret, outcome) = if returns_reference {
        if can_raise {
            let outcome = reference_outcome(ctx, layout, ret_ty)
                .map_err(|error| refuse(format!("raising reference return ({error})")))?;
            (
                VoidType::get(ctx).to_handle(),
                false,
                RetKind::Void,
                None,
                Some(outcome),
            )
        } else {
            // A reference returns as one pointer to caller-owned referent
            // storage; the checked return type names the referent.
            (
                PointerType::get(ctx, 0).into(),
                true,
                RetKind::Ptr,
                None,
                None,
            )
        }
    } else if can_raise {
        // A raising function returns `void` through a prepended outcome
        // out-pointer; its ok payload (any kind) lives inline in the outcome.
        // A `raises -> Never` function's ok arm is never taken: it has the
        // `raises -> None` outcome.
        let ret_ty = if isa::<NeverType>(ctx, ret_ty) {
            none
        } else {
            ret_ty
        };
        let ok = converter.lower_ty(ctx, name, ret_ty)?;
        let composed = layout.outcome_layout(ctx, ret_ty).map_err(|error| {
            refuse(format!(
                "raising return of `{}` ({error})",
                source(ctx, ret_ty)
            ))
        })?;
        let outcome = OutcomeAbi {
            layout: composed.layout,
            ok_offset: composed.offsets[1],
            err_offset: composed.offsets[2],
            ok,
            ok_is_reference: false,
        };
        (
            VoidType::get(ctx).to_handle(),
            false,
            RetKind::Void,
            None,
            Some(outcome),
        )
    } else {
        match converter.lower_ty(ctx, name, ret_ty)? {
            LowerTy::ZeroSized => (
                VoidType::get(ctx).to_handle(),
                false,
                RetKind::Void,
                None,
                None,
            ),
            LowerTy::Scalar(scalar) => (scalar.handle(ctx), true, scalar.ret_kind(), None, None),
            LowerTy::Aggregate { layout, .. } => (
                VoidType::get(ctx).to_handle(),
                false,
                RetKind::Void,
                Some(layout),
                None,
            ),
        }
    };
    let param_types = slot_tys
        .iter()
        .enumerate()
        .map(|(slot, ty)| {
            ty.ok_or_else(|| {
                refuse(format!(
                    "parameter {slot}, which its entry types by nothing"
                ))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut params = Vec::with_capacity(param_types.len());
    let mut param_handles = Vec::with_capacity(param_types.len() + 1);
    if sret.is_some() || outcome.is_some() {
        param_handles.push(PointerType::get(ctx, 0).into());
    }
    // An owned parameter `lower-arg-conventions` keeps in memory passes as
    // the pointer to its caller's temporary, as a `mut` one passes its
    // caller's storage.
    let convention = |slot: usize| operands.slot(slot).and_then(|(_, input)| input.convention);
    let mut ref_params: Vec<bool> = (0..param_types.len())
        .map(|slot| {
            ArgConvention::is_reference(convention(slot))
                || (convention(slot) == Some(ArgConvention::Var)
                    && bindings.get(slot) == Some(&ParameterBinding::Address))
        })
        .collect();
    // A `byref_result` held as a scalar is the caller's result storage, as
    // an aggregate one is: its writes reach the caller.
    let result_slot = operands.result.map(|_| operands.slot_count() - 1);
    for (index, ty) in param_types.iter().enumerate() {
        let lowered = converter.lower_ty(ctx, name, *ty)?;
        if result_slot == Some(index)
            && matches!(lowered, LowerTy::Scalar(_))
            && let Some(result) = ref_params.get_mut(index)
        {
            *result = true;
        }
        let by_reference = ref_params.get(index).copied().unwrap_or(false);
        match &lowered {
            // A `mut`/`ref` parameter passes as a pointer to the caller's
            // storage regardless of kind; the callee slot aliases it.
            _ if by_reference => param_handles.push(PointerType::get(ctx, 0).into()),
            LowerTy::Scalar(scalar) => param_handles.push(scalar.handle(ctx)),
            LowerTy::Aggregate { .. } => param_handles.push(PointerType::get(ctx, 0).into()),
            // A by-value zero-sized parameter (a `NoneType` overload marker
            // like `__list_literal__`, an empty register-passable struct)
            // carries no runtime data: it keeps its signature entry but no
            // physical argument.
            LowerTy::ZeroSized => {}
        }
        params.push(lowered);
    }
    let func_ty = FuncType::get(ctx, result, param_handles, false);
    Ok(FnSignature {
        mangled: mangle::mangle(name),
        func_ty,
        returns_value,
        params,
        ret,
        sret,
        outcome,
        // A `deinit` parameter consumes its argument as a `var` one does:
        // the callee ends the value, so the register passed to it
        // transfers.
        owned_params: (0..param_types.len())
            .map(|slot| owned_convention(convention(slot)))
            .collect(),
        ref_params,
        bindings,
        deinit_receiver: convention(0) == Some(ArgConvention::Deinit),
        byref_result: result_slot.is_some(),
        result_form: if returns_reference {
            ResultForm::Reference
        } else {
            ResultForm::Value
        },
    })
}

/// The native ABI of a call through a callable value whose contract is
/// `contract`, a `!kgen.func`, in the function `name`, by the
/// rules [`native_signature`] applies to a compiled callee: a raising
/// contract returns through a prepended outcome out-pointer, an aggregate
/// return through prepended sret storage, never both, and the
/// environment pointer leads the parameters. Both lowerings call through
/// a callable value by it (`docs/notes/dialect-lowering.md`, decision 4).
/// A contract shape the `invoke` thunk cannot bind is refused.
pub fn contract_abi(
    ctx: &Context,
    name: &str,
    contract: TypeHandle,
    converter: &TypeConverter,
) -> Result<ContractAbi, PlironError> {
    let refuse = |construct: String| PlironError {
        function: Some(name.to_string()),
        kind: PlironErrorKind::Unsupported { construct },
        location: None,
    };
    let func = dyn_cast::<KgenFuncType>(ctx, contract);
    let signature = func.as_ref().and_then(|func| {
        Some((
            CalleeSignature::of_value(ctx, func)?,
            CalleeResults::of_value(ctx, func)?,
            &func.metadata.origins,
        ))
    });
    let Some((operands, results, origins)) = signature else {
        let generic = dyn_cast::<GeneratorType>(ctx, contract)
            .is_some_and(|generator| isa::<KgenFuncType>(ctx, generator.body));
        return Err(refuse(if generic {
            "generic callable value invocation".to_string()
        } else {
            format!("indirect call through `{}`", source(ctx, contract))
        }));
    };
    if let Some(space) = origins
        .ref_args
        .iter()
        .chain([&origins.ref_result])
        .filter_map(|contract| match contract {
            PayloadRefArg::Ref(contract) => Some(&contract.address_space),
            PayloadRefArg::Plain => None,
        })
        .find(|space| known_space(ctx, space) != Some(0))
    {
        return Err(refuse(format!(
            "a `ref` in {} in an indirect-call contract, whose native ABI records \
                 no address space (R2432)",
            source(ctx, space)
        )));
    }
    let layout = converter.layout();
    let ret = results.returned;
    // A `raises Never` contract has the nonraising ABI, as a function
    // whose error type elaborates to `Never` does.
    let raises = results.can_raise(ctx);
    let returns_reference = results.returns_reference;
    let (result, returns_value, sret, outcome) = if returns_reference && raises {
        let outcome = reference_outcome(ctx, layout, ret)
            .map_err(|error| refuse(format!("raising reference return ({error})")))?;
        (VoidType::get(ctx).to_handle(), false, None, Some(outcome))
    } else if returns_reference {
        (PointerType::get(ctx, 0).into(), true, None, None)
    } else if raises {
        let ok = converter.lower_ty(ctx, name, ret)?;
        let composed = layout.outcome_layout(ctx, ret).map_err(|error| {
            refuse(format!(
                "raising indirect return of `{}` ({error})",
                source(ctx, ret)
            ))
        })?;
        let outcome = OutcomeAbi {
            layout: composed.layout,
            ok_offset: composed.offsets[1],
            err_offset: composed.offsets[2],
            ok,
            ok_is_reference: false,
        };
        (VoidType::get(ctx).to_handle(), false, None, Some(outcome))
    } else {
        match converter.lower_ty(ctx, name, ret)? {
            LowerTy::ZeroSized => (VoidType::get(ctx).to_handle(), false, None, None),
            LowerTy::Scalar(scalar) => (scalar.handle(ctx), true, None, None),
            LowerTy::Aggregate { layout, .. } => {
                (VoidType::get(ctx).to_handle(), false, Some(layout), None)
            }
        }
    };
    let ptr_ty: TypeHandle = PointerType::get(ctx, 0).into();
    let mut param_handles: Vec<TypeHandle> = Vec::new();
    if sret.is_some() || outcome.is_some() {
        param_handles.push(ptr_ty);
    }
    // The environment pointer rides every indirect call (null for a
    // bare function value); the thunk unpacks it.
    param_handles.push(ptr_ty);
    let call_layout = operands.layout;
    let mut lowered_params = Vec::with_capacity(call_layout.len());
    let mut owned_params = Vec::with_capacity(call_layout.len());
    let mut by_reference = Vec::with_capacity(call_layout.len());
    let unnamed = |error: ParamError| refuse(error.to_string());
    // The operands in the order a call passes them: the regular parameters,
    // each collector at its slot.
    for slot in (0..call_layout.len()).filter_map(|index| call_layout.slot(index)) {
        let (ty, convention, addressed) = match slot {
            LayoutSlot::Regular(index) => {
                let input = operands.parameters[index];
                (
                    input.ty,
                    input.convention,
                    input.reference || input.convention == Some(ArgConvention::Out),
                )
            }
            LayoutSlot::Variadic => {
                let Some(element) = operands.collector else {
                    continue;
                };
                let owned = element.convention == Some(ArgConvention::Var);
                let mutable = owned || element.convention == Some(ArgConvention::Mut);
                let flag = |value: bool| {
                    constant_of(ctx, PayloadValue::Bool(value))
                        .map(PayloadTyArg::Val)
                        .map_err(unnamed)
                };
                let arguments = vec![flag(mutable)?, PayloadTyArg::Ty(element.ty), flag(owned)?];
                let ty = collector_instance(ctx, LangItem::VariadicList, arguments);
                (ty, element.convention, false)
            }
            LayoutSlot::KwVariadic => {
                let Some(element) = operands.keyword_collector else {
                    continue;
                };
                let arguments = vec![PayloadTyArg::Ty(element.ty)];
                let ty = collector_instance(ctx, LangItem::StringDict, arguments);
                (ty, element.convention, false)
            }
        };
        let lowered = converter.lower_ty(ctx, name, ty)?;
        // An owned parameter `lower-arg-conventions` keeps in memory
        // passes the pointer to the caller's temporary.
        let in_memory = || {
            converter
                .type_decl_info()
                .owned_in_memory(ctx, ty)
                .map_err(|error| refuse(error.disp(ctx).to_string()))
        };
        let by_ref = addressed || convention == Some(ArgConvention::Var) && in_memory()?;
        match &lowered {
            _ if by_ref => param_handles.push(ptr_ty),
            LowerTy::Scalar(scalar) => param_handles.push(scalar.handle(ctx)),
            LowerTy::Aggregate { .. } => param_handles.push(ptr_ty),
            LowerTy::ZeroSized => {}
        }
        lowered_params.push(lowered);
        owned_params.push(owned_convention(convention));
        by_reference.push(by_ref);
    }
    let func_ty = FuncType::get(ctx, result, param_handles, false);
    Ok(ContractAbi {
        func_ty,
        returns_value,
        returns_reference,
        params: lowered_params,
        sret,
        outcome,
        owned_params,
        ref_params: by_reference,
    })
}

/// Synthesize the executable's C `main`: reference the linked runtime's
/// version entry point (`mjrt_version`, keeping the inspectable
/// `mjrt_abi_version` data symbol in every produced binary), call each
/// (void, zero-arg) callee in order, then return `0: i32`. Callees are
/// already-mangled native symbols.
#[allow(
    clippy::unnecessary_wraps,
    reason = "TODO: drop the Result once callers stop using ?"
)]
pub fn synthesize_exe_wrapper(
    ctx: &mut Context,
    module: ModuleOp,
    callees: &[(String, Option<(Layout, u64)>)],
    unhandled_error_declared: bool,
) -> Result<(), PlironError> {
    let void = VoidType::get(ctx).to_handle();
    let i32_ty: TypeHandle = IntegerType::get(ctx, 32, Signedness::Signless).into();
    let i32_int = IntegerType::get(ctx, 32, Signedness::Signless);
    let i64_int = IntegerType::get(ctx, 64, Signedness::Signless);
    let i64_ty: TypeHandle = i64_int.into();
    let i8_ty: TypeHandle = IntegerType::get(ctx, 8, Signedness::Signless).into();
    let ptr_ty: TypeHandle = PointerType::get(ctx, 0).into();
    let version_ty = FuncType::get(ctx, i32_ty, vec![], false);
    let version = FuncOp::new(
        ctx,
        "mjrt_version".try_into().expect("valid identifier"),
        version_ty,
    );
    module.append_operation(ctx, version.get_operation(), 0);
    // A raising entry propagates its error out to the wrapper, which reports
    // it as the unhandled-error trap (stderr text and exit 69 unchanged from
    // an in-callee report).
    let unhandled_ty = FuncType::get(ctx, void, vec![ptr_ty, i64_ty], false);
    if callees.iter().any(|(_, outcome)| outcome.is_some()) && !unhandled_error_declared {
        let unhandled = FuncOp::new(
            ctx,
            "mjrt_unhandled_error".try_into().expect("valid identifier"),
            unhandled_ty,
        );
        module.append_operation(ctx, unhandled.get_operation(), 0);
    }
    let wrapper_ty = FuncType::get(ctx, i32_ty, vec![], false);
    let wrapper = FuncOp::new(
        ctx,
        "main".try_into().expect("valid identifier"),
        wrapper_ty,
    );
    module.append_operation(ctx, wrapper.get_operation(), 0);
    let entry = wrapper.get_or_create_entry_block(ctx);
    let region = wrapper
        .get_operation()
        .deref(ctx)
        .regions()
        .next()
        .expect("llvm.func has a body region");
    let mut current = entry;

    let version_call = CallOp::new(
        ctx,
        CallOpCallable::Direct("mjrt_version".try_into().expect("valid identifier")),
        version_ty,
        vec![],
    );
    version_call.get_operation().insert_at_back(current, ctx);
    for (callee, outcome) in callees {
        let identifier: Identifier = callee
            .as_str()
            .try_into()
            .expect("mangled names are identifier-safe");
        let Some((layout, err_offset)) = outcome else {
            let callee_ty = FuncType::get(ctx, void, vec![], false);
            let call = CallOp::new(ctx, CallOpCallable::Direct(identifier), callee_ty, vec![]);
            call.get_operation().insert_at_back(current, ctx);
            continue;
        };
        let count_attr = IntegerAttr::new(i64_int, APInt::from_u64(layout.size.max(1), bw(64)));
        let count = ConstantOp::new(ctx, Box::new(count_attr));
        count.get_operation().insert_at_back(current, ctx);
        let storage = AllocaOp::new(ctx, i8_ty, count.get_result(ctx), 0);
        storage.set_alignment(ctx, layout.align as u32);
        storage.get_operation().insert_at_back(current, ctx);
        let callee_ty = FuncType::get(ctx, void, vec![ptr_ty], false);
        let call = CallOp::new(
            ctx,
            CallOpCallable::Direct(identifier),
            callee_ty,
            vec![storage.get_result(ctx)],
        );
        call.get_operation().insert_at_back(current, ctx);
        let tag = LoadOp::new(ctx, storage.get_result(ctx), i32_ty);
        tag.get_operation().insert_at_back(current, ctx);
        let err_attr = IntegerAttr::new(
            i32_int,
            APInt::from_u64(u64::from(mojito_native::native::rt_abi::MJ_TAG_ERR), bw(32)),
        );
        let err_tag = ConstantOp::new(ctx, Box::new(err_attr));
        err_tag.get_operation().insert_at_back(current, ctx);
        let is_err = ICmpOp::new(
            ctx,
            ICmpPredicateAttr::EQ,
            tag.get_result(ctx),
            err_tag.get_result(ctx),
        );
        is_err.get_operation().insert_at_back(current, ctx);
        let err_block = BasicBlock::new(ctx, None, vec![]);
        err_block.insert_at_back(region, ctx);
        let cont_block = BasicBlock::new(ctx, None, vec![]);
        cont_block.insert_at_back(region, ctx);
        let branch = CondBrOp::new(
            ctx,
            is_err.get_result(ctx),
            err_block,
            vec![],
            cont_block,
            vec![],
        );
        branch.get_operation().insert_at_back(current, ctx);
        // The error's message is the MjString at the error offset, in any
        // of its forms.
        let message = if *err_offset == 0 {
            storage.get_result(ctx)
        } else {
            let index = u32::try_from(*err_offset).expect("outcome offsets fit u32");
            let gep = GetElementPtrOp::new(
                ctx,
                storage.get_result(ctx),
                vec![GepIndex::Constant(index)],
                i8_ty,
            );
            gep.get_operation().insert_at_back(err_block, ctx);
            gep.get_result(ctx)
        };
        let (data, size) = super::release::emit_nominal_string_parts(ctx, message, |ctx, op| {
            op.insert_at_back(err_block, ctx);
        });
        let report = CallOp::new(
            ctx,
            CallOpCallable::Direct("mjrt_unhandled_error".try_into().expect("valid identifier")),
            unhandled_ty,
            vec![data, size],
        );
        report.get_operation().insert_at_back(err_block, ctx);
        let unreachable = UnreachableOp::new(ctx);
        unreachable.get_operation().insert_at_back(err_block, ctx);
        current = cont_block;
    }
    let zero_attr = IntegerAttr::new(i32_int, APInt::from_u64(0, bw(32)));
    let zero = ConstantOp::new(ctx, Box::new(zero_attr));
    zero.get_operation().insert_at_back(current, ctx);
    let ret = ReturnOp::new(ctx, Some(zero.get_result(ctx)));
    ret.get_operation().insert_at_back(current, ctx);
    Ok(())
}

/// Stamp `target`'s CPU and effective feature list on every function
/// `module` defines, as LLVM's `"target-cpu"` and `"target-features"`
/// string attributes; declarations stay bare. All of one module's functions
/// share the pair, so vector arguments agree across the module. Restamping
/// replaces the pair.
pub fn stamp_target_attributes(
    ctx: &Context,
    module: ModuleOp,
    target: &mojito_native::native::target::NativeTarget,
) {
    use pliron_llvm::llvm_attrs::{LlvmAttrValue, LlvmAttributesAttr};

    let defined: Vec<FuncOp> = module
        .get_body(ctx, 0)
        .iter(ctx)
        .filter_map(|op| Operation::get_op::<FuncOp>(op, ctx))
        .filter(|func| func.get_entry_block(ctx).is_some())
        .collect();
    let features = target.cpu.features_string();
    for func in defined {
        let mut attrs = func
            .get_attr_llvm_func_attrs(ctx)
            .map_or_else(LlvmAttributesAttr::new, |attrs| attrs.clone());
        attrs.set(
            "target-cpu",
            LlvmAttrValue::Str(target.cpu.name().to_string()),
        );
        attrs.set("target-features", LlvmAttrValue::Str(features.clone()));
        func.set_attr_llvm_func_attrs(ctx, attrs);
    }
}

/// The private constant-pool global `name` holding `bytes` and then a NUL,
/// the global the lowering interns each text as (`mjstr_<n>`).
pub fn string_global(ctx: &mut Context, name: Identifier, bytes: &[u8]) -> GlobalOp {
    let i8_ty: TypeHandle = IntegerType::get(ctx, 8, Signedness::Signless).into();
    let terminated: Vec<u8> = bytes.iter().copied().chain([0]).collect();
    let array_ty: TypeHandle = ArrayType::get(ctx, i8_ty, terminated.len() as u64).into();
    let global = GlobalOp::new(ctx, name, array_ty);
    global.set_initializer_value(ctx, Box::new(BytesAttr::new(terminated)));
    global.set_attr_llvm_global_linkage(ctx, LinkageAttr::PrivateLinkage);
    global
}

/// The outcome of a raising callee returning a reference to `referent`: the
/// tagged outcome carries a single place pointer as its ok payload. Compiled
/// callees and indirect-call contracts classify by this one rule.
pub(super) fn reference_outcome(
    ctx: &Context,
    layout: LayoutCx<'_>,
    referent: TypeHandle,
) -> Result<OutcomeAbi, LayoutError> {
    let composed = layout.outcome_layout(ctx, KgenPointerType::generic(ctx, referent))?;
    Ok(OutcomeAbi {
        layout: composed.layout,
        ok_offset: composed.offsets[1],
        err_offset: composed.offsets[2],
        ok: LowerTy::Scalar(ScalarTy::PTR),
        ok_is_reference: true,
    })
}

/// A materialized image whose addresses are all symbols: its bytes, and
/// the symbol whose address fills the pointer slot at each offset.
#[derive(Clone, Copy)]
pub struct StaticImage<'a> {
    pub bytes: &'a [u8],
    pub relocations: &'a [(u64, Identifier)],
    pub pointer_size: u64,
}

/// An unappended private global of `align` holding `image`: its bytes, or,
/// when it holds addresses, a packed struct of its byte runs and the
/// addresses between them.
pub fn image_global(
    ctx: &mut Context,
    name: Identifier,
    image: StaticImage<'_>,
    align: u64,
) -> GlobalOp {
    let i8_ty: TypeHandle = IntegerType::get(ctx, 8, Signedness::Signless).into();
    let global = if image.relocations.is_empty() {
        let array_ty: TypeHandle = ArrayType::get(ctx, i8_ty, image.bytes.len() as u64).into();
        let global = GlobalOp::new(ctx, name, array_ty);
        global.set_initializer_value(ctx, Box::new(BytesAttr::new(image.bytes.to_vec())));
        global
    } else {
        let ptr_ty = PointerType::get(ctx, 0);
        let mut fields: Vec<(TypeHandle, Box<dyn TypedAttrInterface>)> = Vec::new();
        let mut relocations = image.relocations.to_vec();
        relocations.sort_by_key(|(offset, _)| *offset);
        let mut at = 0;
        for (offset, symbol) in &relocations {
            fields.extend(byte_run(ctx, &image.bytes[at as usize..*offset as usize]));
            fields.push((
                ptr_ty.into(),
                Box::new(SymbolAddrAttr::new(symbol.clone(), ptr_ty)),
            ));
            at = offset + image.pointer_size;
        }
        fields.extend(byte_run(ctx, &image.bytes[at as usize..]));
        let (field_tys, values): (Vec<_>, Vec<_>) = fields.into_iter().unzip();
        let struct_ty: TypeHandle =
            StructType::get_unnamed(ctx, (field_tys, StructLayout::Packed)).into();
        let global = GlobalOp::new(ctx, name, struct_ty);
        global.set_initializer_value(ctx, Box::new(AggregateAttr::new(values, struct_ty)));
        global
    };
    global.set_attr_llvm_global_linkage(ctx, LinkageAttr::PrivateLinkage);
    global.set_alignment(ctx, u32::try_from(align).unwrap_or(u32::MAX));
    global
}

/// A packed image's field holding `bytes`, or none for an empty run.
fn byte_run(ctx: &Context, bytes: &[u8]) -> Option<(TypeHandle, Box<dyn TypedAttrInterface>)> {
    let i8_ty: TypeHandle = IntegerType::get(ctx, 8, Signedness::Signless).into();
    (!bytes.is_empty()).then(|| {
        let ty: TypeHandle = ArrayType::get(ctx, i8_ty, bytes.len() as u64).into();
        (
            ty,
            Box::new(BytesAttr::new(bytes.to_vec())) as Box<dyn TypedAttrInterface>,
        )
    })
}

/// The elaborated instance of the collector struct `item` at `arguments`,
/// its origins erased as an instance's symbol erases them.
fn collector_instance(ctx: &Context, item: LangItem, arguments: Vec<PayloadTyArg>) -> TypeHandle {
    let instance = instance_symbol(ctx, item.linked(), &arguments);
    LitStructType::get(ctx, instance, arguments).into()
}
