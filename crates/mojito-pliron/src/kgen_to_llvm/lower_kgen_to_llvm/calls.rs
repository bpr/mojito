//! `kgen.call` and `kgen.call_indirect` to `llvm.call`, as upstream's
//! `lower-kgen-to-llvm` converts a call, by the native ABI's signature of
//! the callee ([`native_signature`](crate::lower::native_signature)) or of
//! the callable value's contract ([`contract_abi`]): the shapes the MIR
//! lowering's `lower_call` and `lower_call_indirect` give the same call
//! (`docs/notes/dialect-lowering.md`, decision 4).
//!
//! - Each argument passes at its parameter's physical type, cast from its
//!   `kgen` type: a by-address or aggregate parameter takes a pointer, a
//!   scalar its value. A by-value zero-sized parameter takes none, as
//!   upstream's `dropEmptyStructArguments` drops it.
//! - An aggregate result returns through prepended sret storage and a
//!   raising callee through a prepended outcome. A `byref_result` callee
//!   writes the call's result slot, or storage the call allocates when
//!   `lower-memory` left it none. The storage is an entry-block
//!   `llvm.alloca`.
//! - The raise edge: the flag is the outcome's tag compared with the error
//!   tag, and an `hlcf.if` on it copies the outcome's error into the
//!   call's error slot, as the MIR lowering's raising call lands its error
//!   on the raise path before its error region. A call the callee cannot
//!   raise from raises a false flag.
//! - An indirect call loads its value's `invoke` thunk and environment
//!   pointer, and passes the environment after any out-pointer.
//!
//! A `kgen.call_param` and a `mojito.call_method` are calls through a
//! trait bound that elaboration resolves to a `kgen.call`, so one left in
//! a concrete body is refused by name, as an elaboration bug. A call
//! leaving a default is refused too: MIR writes every omitted argument
//! into its call (`fill_omitted_arguments`), as upstream's call binding
//! does. A raise edge into a typed error's slot is refused naming its
//! owner (R3209).

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::{IntegerAttr, StringAttr};
use pliron::builtin::op_interfaces::{CallOpCallable, OneResultInterface};
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::input_err;
use pliron::irbuild::dialect_conversion::DialectConversionRewriter;
use pliron::irbuild::inserter::{Inserter, OpInsertionPoint};
use pliron::irbuild::rewriter::Rewriter;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed, TypedHandle};
use pliron::utils::apint::{APInt, bw};
use pliron::value::Value;
use pliron_llvm::attributes::ICmpPredicateAttr;
use pliron_llvm::op_interfaces::AlignableOpInterface;
use pliron_llvm::ops::{
    AllocaOp, CallIntrinsicOp, CallOp, ConstantOp, FuncOp, GepIndex, GetElementPtrOp, ICmpOp,
    LoadOp, UndefOp,
};
use pliron_llvm::types::{FuncType, PointerType, VoidType};

use mojito_dialect::hlcf::ops::{IfOp, YieldOp, new_op};
use mojito_dialect::kgen::call::{
    CallIndirectOp, CallOp as KgenCallOp, CallOpInterface, CallOperands, CallParamOp,
    RaiseEdgeInterface,
};
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::kgen::types::GeneratorType;
use mojito_dialect::lit::types::RefType;
use mojito_dialect::mojito::call::CallMethodOp;
use mojito_dialect::mojito::cast::UnrealizedConversionCastOp;
use mojito_native::native::layout::Layout;
use mojito_native::native::rt_abi::MJ_TAG_ERR;
use mojito_types::types::TyKind;

use super::{KgenToLlvm, enclosing_function, insert};
use crate::kgen_to_llvm::carried;
use crate::lower::{LowerTy, OutcomeAbi, ScalarTy, contract_abi};
use crate::{PlironError, PlironErrorKind};

/// The roadmap entry that owns a raise edge into a typed error's slot.
const TYPED_ERROR_LANDING: &str = "R3209";

/// Whether `op` is a call the pass converts, or one it refuses by name.
pub(super) fn is_call(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<KgenCallOp>(op, ctx)
        || Operation::is_op::<CallIndirectOp>(op, ctx)
        || Operation::is_op::<CallParamOp>(op, ctx)
        || Operation::is_op::<CallMethodOp>(op, ctx)
}

impl KgenToLlvm<'_> {
    /// Convert the call `op`, or refuse it by name.
    pub(super) fn convert_call(
        &self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        op: Ptr<Operation>,
    ) -> Result<()> {
        if let Some(call) = Operation::get_op::<KgenCallOp>(op, ctx) {
            return self.convert_direct(ctx, rewriter, call);
        }
        if let Some(call) = Operation::get_op::<CallIndirectOp>(op, ctx) {
            return self.convert_indirect(ctx, rewriter, call);
        }
        let site = self.site(ctx, op, None)?;
        let name = Operation::get_opid(op, ctx);
        Err(site.refuse(format!(
            "`{name}` in the concrete body of `{}`, a call through a trait bound that elaboration resolves to a `kgen.call`",
            site.caller
        )))
    }

    /// `kgen.call` to a direct `llvm.call` of its callee's `llvm.func`.
    fn convert_direct(
        &self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        call: KgenCallOp,
    ) -> Result<()> {
        let site = self.site(ctx, call.get_operation(), Some(&call))?;
        let Some(callee) = call.callee(ctx) else {
            return input_err!(
                site.loc.clone(),
                "`kgen.call` requires a `kgen.func_symbol` callee"
            );
        };
        let Some(abi) = self.abis.get(&callee.symbol) else {
            return Err(site.refuse(format!(
                "the `kgen.call` of `{}`, which the module defines no `kgen.func` for",
                callee.symbol
            )));
        };
        let signature = &abi.signature;
        let shape = CallShape {
            callee: &callee.symbol,
            callable: CallOpCallable::Direct(Identifier::try_from(signature.mangled.as_str())?),
            func_ty: signature.func_ty,
            params: &signature.params,
            owned: &signature.owned_params,
            by_reference: &signature.ref_params,
            returns_value: signature.returns_value,
            sret: signature.sret,
            outcome: signature.outcome.as_ref(),
            byref_result: signature.byref_result,
            deinit_receiver: signature.deinit_receiver,
            environment: None,
        };
        self.emit_call(ctx, rewriter, &site, &shape)
    }

    /// `kgen.call_indirect` to an indirect `llvm.call` of its callable
    /// value's `invoke` thunk, by the ABI of the value's contract: its
    /// instantiated contract when it carries one, else its own type, a
    /// reference to a callable read through.
    fn convert_indirect(
        &self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        call: CallIndirectOp,
    ) -> Result<()> {
        let site = self.site(ctx, call.get_operation(), Some(&call))?;
        let (Some(callee), Some(gap)) = (site.operands.leading, call.gap(ctx)) else {
            return input_err!(
                site.loc,
                "`kgen.call_indirect` takes its callee first and carries its `mojito_call_indirect`"
            );
        };
        let generic = gap
            .param_decls
            .deref(ctx)
            .downcast_ref::<GeneratorType>()
            .is_some_and(|declared| !declared.inputs.is_empty());
        if generic {
            return Err(site.refuse(
                "a `kgen.call_indirect` of a generic callable value, which elaboration binds"
                    .to_string(),
            ));
        }
        let declared = match gap.instantiated_contract {
            OptionalType::Some(contract) => contract,
            OptionalType::Absent => callee.get_type(ctx),
        };
        let mut contract = self.converter.ty(ctx, declared)?;
        while let TyKind::Ref(reference) = contract.kind() {
            contract = reference.referent.clone();
        }
        let layout = self.converter.layout();
        let abi = contract_abi(
            ctx,
            &site.caller,
            &contract,
            &layout,
            self.converter.declarations(),
        )
        .map_err(|error| carried(site.loc.clone(), error))?;
        rewriter.set_insertion_point(OpInsertionPoint::BeforeOperation(site.op));
        let ptr = pointer(ctx);
        let base = self.pass_at(ctx, rewriter, &site, callee, ptr, "callee")?;
        let invoke = LoadOp::new(ctx, base, ptr);
        insert(ctx, rewriter, invoke.get_operation(), &site.loc);
        let environment_address = byte_offset(ctx, rewriter, &site.loc, base, 8);
        let environment = LoadOp::new(ctx, environment_address, ptr);
        insert(ctx, rewriter, environment.get_operation(), &site.loc);
        let shape = CallShape {
            callee: "kgen.call_indirect",
            callable: CallOpCallable::Indirect(invoke.get_result(ctx)),
            func_ty: abi.func_ty,
            params: &abi.params,
            owned: &abi.owned_params,
            by_reference: &abi.ref_params,
            returns_value: abi.returns_value,
            sret: abi.sret,
            outcome: abi.outcome.as_ref(),
            byref_result: false,
            deinit_receiver: false,
            environment: Some(environment.get_result(ctx)),
        };
        self.emit_call(ctx, rewriter, &site, &shape)
    }

    /// The call `op`, in its converted caller, its operands split by
    /// `edge` when it has a raise edge's layout.
    fn site(
        &self,
        ctx: &Context,
        op: Ptr<Operation>,
        edge: Option<&dyn RaiseEdgeInterface>,
    ) -> Result<Site> {
        let loc = op.deref(ctx).loc().clone();
        let Some(caller) = self.caller(ctx, op) else {
            return input_err!(
                loc,
                "`{}` converts a function before its calls",
                super::PASS_NAME
            );
        };
        let caller = caller.symbol.clone();
        let Some(edge) = edge else {
            return Ok(Site {
                op,
                loc,
                caller,
                operands: CallOperands {
                    leading: None,
                    arguments: Vec::new(),
                    error_slot: None,
                    result_slot: None,
                    registers: Vec::new(),
                },
                flag: None,
                value: None,
            });
        };
        let Some(operands) = edge.call_operands(ctx) else {
            return input_err!(loc, "a call has the operands its raise edge lays out");
        };
        Ok(Site {
            op,
            loc,
            caller,
            operands,
            flag: edge.raise_flag(ctx),
            value: edge.value_result(ctx),
        })
    }

    /// Emit the `llvm.call` of `shape` in place of `site`'s op, and give
    /// the op's results their values.
    fn emit_call(
        &self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        site: &Site,
        shape: &CallShape<'_>,
    ) -> Result<()> {
        let error_size = match (site.flag, shape.outcome) {
            (Some(_), Some(_)) => Some(self.error_size(ctx, site)?),
            (None, Some(_)) => {
                return Err(site.refuse(format!(
                    "the call of the raising `{}`, which has no raise edge",
                    shape.callee
                )));
            }
            (_, None) => None,
        };
        rewriter.set_insertion_point(OpInsertionPoint::BeforeOperation(site.op));
        let (bound, result_storage) = self.bind(ctx, rewriter, site, shape)?;
        let out = match (shape.outcome, shape.sret) {
            (Some(outcome), _) => Some(entry_alloca(ctx, rewriter, site, outcome.layout)?),
            (None, Some(layout)) => Some(entry_alloca(ctx, rewriter, site, layout)?),
            (None, None) => None,
        };
        let mut operands: Vec<Value> = out.into_iter().chain(shape.environment).collect();
        operands.extend(bound);
        let call = CallOp::new(ctx, shape.callable.clone(), shape.func_ty, operands);
        insert(ctx, rewriter, call.get_operation(), &site.loc);
        let (raised, value) = match (shape.outcome, out) {
            (Some(outcome), Some(out)) => {
                let (raised, value) = read_outcome(ctx, rewriter, &site.loc, out, outcome);
                (Some(raised), value)
            }
            (None, Some(out)) => (None, Some(out)),
            _ if shape.returns_value => (None, Some(call.get_result(ctx))),
            _ => (None, result_value(ctx, rewriter, site, result_storage)),
        };
        if let Some(result) = site.value {
            self.define(ctx, rewriter, site, result, value)?;
        }
        if let Some(flag) = site.flag {
            let raised = match raised {
                Some(raised) => raised,
                None => integer(ctx, rewriter, &site.loc, 1, 0),
            };
            self.define(ctx, rewriter, site, flag, Some(raised))?;
        }
        if let (Some(raised), Some(outcome), Some(out), Some(size), Some(slot)) = (
            raised,
            shape.outcome,
            out,
            error_size,
            site.operands.error_slot,
        ) {
            let slot = self.pass_at(ctx, rewriter, site, slot, pointer(ctx), "error slot")?;
            let error = byte_offset(ctx, rewriter, &site.loc, out, outcome.err_offset);
            land_error(ctx, rewriter, site, raised, error, slot, size);
        }
        rewriter.erase_operation(ctx, site.op);
        Ok(())
    }

    /// The operands `site` passes `shape`'s parameters, each at its
    /// physical type, and the storage of its `byref_result` with that
    /// parameter's lowering, when it has one.
    fn bind<'s>(
        &self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        site: &Site,
        shape: &CallShape<'s>,
    ) -> Result<(Vec<Value>, Option<ResultStorage<'s>>)> {
        let value_count = shape.params.len() - usize::from(shape.byref_result);
        let arguments = &site.operands.arguments;
        if arguments.len() != value_count {
            return Err(site.refuse(format!(
                "the call of `{}`, which passes {} of its {value_count} arguments, where MIR writes every omitted one into the call",
                shape.callee,
                arguments.len()
            )));
        }
        let mut bound = Vec::with_capacity(arguments.len() + 1);
        for (index, argument) in arguments.iter().enumerate() {
            let param = &shape.params[index];
            let by_reference = shape.by_reference.get(index).copied().unwrap_or(false);
            if !param.has_slot(by_reference) {
                continue;
            }
            let owned = shape.owned.get(index).copied().unwrap_or(false);
            let consumes_place =
                shape.deinit_receiver && index == 0 && matches!(param, LowerTy::Aggregate { .. });
            if owned && !by_reference && !consumes_place && is_reference(ctx, *argument) {
                return Err(site.refuse(format!(
                    "argument {index} of the call of `{}`, a reference at a consuming parameter",
                    shape.callee
                )));
            }
            let expected = physical(ctx, param, by_reference);
            let what = format!("argument {index}");
            bound.push(self.pass_at(ctx, rewriter, site, *argument, expected, &what)?);
        }
        if !shape.byref_result {
            return Ok((bound, None));
        }
        let param = &shape.params[value_count];
        let by_reference = shape
            .by_reference
            .get(value_count)
            .copied()
            .unwrap_or(false);
        let storage = match (site.operands.result_slot, param) {
            (Some(slot), _) => {
                Some(self.pass_at(ctx, rewriter, site, slot, pointer(ctx), "result slot")?)
            }
            (None, LowerTy::Aggregate { layout, .. }) => {
                Some(entry_alloca(ctx, rewriter, site, *layout)?)
            }
            // Every native scalar fits one 8-byte slot.
            (None, LowerTy::Scalar(_)) => Some(entry_alloca(
                ctx,
                rewriter,
                site,
                Layout { size: 8, align: 8 },
            )?),
            (None, LowerTy::ZeroSized) => None,
        };
        if param.has_slot(by_reference) {
            bound.extend(storage);
        }
        Ok((bound, storage.map(|storage| (storage, param))))
    }

    /// `value` cast to `expected`, the physical type the call passes it
    /// at, which its `kgen` type must convert to.
    fn pass_at(
        &self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        site: &Site,
        value: Value,
        expected: TypeHandle,
        what: &str,
    ) -> Result<Value> {
        let converted = self
            .converter
            .convert(ctx, &site.caller, value.get_type(ctx))?;
        if converted != expected {
            return Err(site.refuse(format!(
                "the {what} of a call in `{}`, whose type converts to other than the one the call passes",
                site.caller
            )));
        }
        Ok(cast(ctx, rewriter, &site.loc, value, expected))
    }

    /// Give the call's result `result` the value `value` stands for: a
    /// cast of it to `result`'s type, or of an `llvm.undef` when the
    /// call hands back nothing, which only a zero-sized result may be.
    /// A result nothing reads needs neither.
    fn define(
        &self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        site: &Site,
        result: Value,
        value: Option<Value>,
    ) -> Result<()> {
        if result.num_uses(ctx) == 0 {
            return Ok(());
        }
        let ty = result.get_type(ctx);
        let converted = self.converter.convert(ctx, &site.caller, ty)?;
        let value = match value {
            Some(value) if value.get_type(ctx) == converted => value,
            None if super::is_empty(ctx, converted) => {
                let undef = UndefOp::new(ctx, converted);
                insert(ctx, rewriter, undef.get_operation(), &site.loc);
                undef.get_result(ctx)
            }
            _ => {
                return Err(site.refuse(format!(
                    "a result of a call in `{}`, whose type converts to other than the one the call hands back",
                    site.caller
                )));
            }
        };
        let defined = cast(ctx, rewriter, &site.loc, value, ty);
        rewriter.replace_value_uses_with(ctx, result, defined);
        Ok(())
    }

    /// The size of the error the call's error slot holds: an `Error`'s, or
    /// a `String`'s, which a raise converts to one, as the outcome carries
    /// it. A slot of a typed error is refused.
    fn error_size(&self, ctx: &Context, site: &Site) -> Result<u64> {
        let Some(slot) = site.operands.error_slot else {
            return input_err!(site.loc.clone(), "a raising call passes its error slot");
        };
        let slot_ty = self.converter.ty(ctx, slot.get_type(ctx))?;
        let Some((element, _)) = slot_ty.kind().address_parts() else {
            return input_err!(
                site.loc.clone(),
                "a raising call's error slot is an address"
            );
        };
        let holds_message = element.kind().is_error()
            || element
                .kind()
                .as_non_simd_struct()
                .is_some_and(|(name, _)| mojito_symbol::symbol::is_stdlib_string_struct(name));
        if !holds_message {
            return Err(site.refuse(format!(
                "a raise edge in `{}` into the slot of a typed error `{element}`, which the outcome carries no value of ({TYPED_ERROR_LANDING})",
                site.caller
            )));
        }
        self.converter
            .layout()
            .layout_of(element)
            .map(|layout| layout.size)
            .map_err(|error| {
                site.refuse(format!(
                    "the error slot of a call in `{}` ({error})",
                    site.caller
                ))
            })
    }
}

/// The physical shape of one call: its callee's signature, or its
/// callable value's contract.
struct CallShape<'a> {
    /// The callee, as a refusal names it.
    callee: &'a str,
    callable: CallOpCallable,
    func_ty: TypedHandle<FuncType>,
    params: &'a [LowerTy],
    owned: &'a [bool],
    by_reference: &'a [bool],
    returns_value: bool,
    sret: Option<Layout>,
    outcome: Option<&'a OutcomeAbi>,
    byref_result: bool,
    deinit_receiver: bool,
    /// What the call passes after its out-pointer and before its
    /// arguments: an indirect call's environment pointer.
    environment: Option<Value>,
}

/// The storage a `byref_result` call writes its result into, with the
/// result parameter's lowering.
type ResultStorage<'a> = (Value, &'a LowerTy);

/// A call op being converted: the op, its caller's MIR symbol, and its
/// operands and results.
struct Site {
    op: Ptr<Operation>,
    loc: Location,
    caller: String,
    operands: CallOperands,
    flag: Option<Value>,
    value: Option<Value>,
}

impl Site {
    /// The refusal of `construct`, at the call.
    fn refuse(&self, construct: String) -> pliron::result::Error {
        carried(
            self.loc.clone(),
            PlironError {
                function: Some(self.caller.clone()),
                kind: PlironErrorKind::Unsupported { construct },
                location: None,
            },
        )
    }
}

/// `value` cast to `ty`, inserted at the rewriter's insertion point.
fn cast(
    ctx: &mut Context,
    rewriter: &mut DialectConversionRewriter,
    loc: &Location,
    value: Value,
    ty: TypeHandle,
) -> Value {
    let cast = UnrealizedConversionCastOp::new(ctx, vec![value], vec![ty]);
    insert(ctx, rewriter, cast.get_operation(), loc);
    cast.get_operation().deref(ctx).get_result(0)
}

/// The generic `ptr`.
fn pointer(ctx: &Context) -> TypeHandle {
    PointerType::get(ctx, 0).into()
}

/// The flag of the outcome at `out`, which is true when the call raised,
/// and the ok payload it holds otherwise: a scalar's value, an
/// aggregate's address, or nothing for a zero-sized one.
fn read_outcome(
    ctx: &mut Context,
    rewriter: &mut DialectConversionRewriter,
    loc: &Location,
    out: Value,
    outcome: &OutcomeAbi,
) -> (Value, Option<Value>) {
    let i32_ty: TypeHandle = IntegerType::get(ctx, 32, Signedness::Signless).into();
    let tag = LoadOp::new(ctx, out, i32_ty);
    insert(ctx, rewriter, tag.get_operation(), loc);
    let error_tag = integer(ctx, rewriter, loc, 32, u64::from(MJ_TAG_ERR));
    let raised = ICmpOp::new(ctx, ICmpPredicateAttr::EQ, tag.get_result(ctx), error_tag);
    insert(ctx, rewriter, raised.get_operation(), loc);
    let value = match &outcome.ok {
        LowerTy::Scalar(scalar) => {
            let address = byte_offset(ctx, rewriter, loc, out, outcome.ok_offset);
            let handle = scalar.handle(ctx);
            let load = LoadOp::new(ctx, address, handle);
            insert(ctx, rewriter, load.get_operation(), loc);
            Some(load.get_result(ctx))
        }
        LowerTy::Aggregate { .. } => Some(byte_offset(ctx, rewriter, loc, out, outcome.ok_offset)),
        LowerTy::ZeroSized => None,
    };
    (raised.get_result(ctx), value)
}

/// The value a `byref_result` call hands back in the storage it
/// allocated, when `lower-memory` left it no result slot: a scalar read
/// from it, or an aggregate's address. A call into its result slot hands
/// back nothing.
fn result_value(
    ctx: &mut Context,
    rewriter: &mut DialectConversionRewriter,
    site: &Site,
    storage: Option<ResultStorage<'_>>,
) -> Option<Value> {
    if site.operands.result_slot.is_some() {
        return None;
    }
    match storage? {
        (storage, LowerTy::Scalar(scalar)) => {
            let handle = scalar.handle(ctx);
            let load = LoadOp::new(ctx, storage, handle);
            insert(ctx, rewriter, load.get_operation(), &site.loc);
            Some(load.get_result(ctx))
        }
        (storage, LowerTy::Aggregate { .. }) => Some(storage),
        (_, LowerTy::ZeroSized) => None,
    }
}

/// The physical type of a parameter lowered as `param`: a pointer when it
/// passes by address or is an aggregate, which passes its storage.
fn physical(ctx: &Context, param: &LowerTy, by_reference: bool) -> TypeHandle {
    match param {
        LowerTy::Scalar(scalar) if !by_reference => scalar.handle(ctx),
        _ => ScalarTy::Ptr(0).handle(ctx),
    }
}

/// Whether `value` is a `!lit.ref`, a reference to a place.
fn is_reference(ctx: &Context, value: Value) -> bool {
    value
        .get_type(ctx)
        .deref(ctx)
        .downcast_ref::<RefType>()
        .is_some()
}

/// The `llvm.constant` `value` of a `width`-bit integer.
fn integer(
    ctx: &mut Context,
    rewriter: &mut DialectConversionRewriter,
    loc: &Location,
    width: u32,
    value: u64,
) -> Value {
    let ty = IntegerType::get(ctx, width, Signedness::Signless);
    let attr = IntegerAttr::new(ty, APInt::from_u64(value, bw(width as usize)));
    let constant = ConstantOp::new(ctx, Box::new(attr));
    insert(ctx, rewriter, constant.get_operation(), loc);
    constant.get_result(ctx)
}

/// The address `offset` bytes past `base`.
fn byte_offset(
    ctx: &mut Context,
    rewriter: &mut DialectConversionRewriter,
    loc: &Location,
    base: Value,
    offset: u64,
) -> Value {
    if offset == 0 {
        return base;
    }
    let index = integer(ctx, rewriter, loc, 64, offset);
    let i8_ty: TypeHandle = IntegerType::get(ctx, 8, Signedness::Signless).into();
    let gep = GetElementPtrOp::new(ctx, base, vec![GepIndex::Value(index)], i8_ty);
    insert(ctx, rewriter, gep.get_operation(), loc);
    gep.get_result(ctx)
}

/// Fresh storage of `layout` for the call at `site`, an `llvm.alloca` of
/// bytes at the start of its function's entry block, as the MIR
/// lowering's `entry_alloca` hoists it.
fn entry_alloca(
    ctx: &mut Context,
    rewriter: &mut DialectConversionRewriter,
    site: &Site,
    layout: Layout,
) -> Result<Value> {
    let Some(entry) = enclosing_function(ctx, site.op)
        .and_then(|func| Operation::get_op::<FuncOp>(func, ctx))
        .and_then(|func| func.get_entry_block(ctx))
    else {
        return input_err!(site.loc.clone(), "a call's function has its entry block");
    };
    let point = rewriter.get_insertion_point();
    rewriter.set_insertion_point(OpInsertionPoint::AtBlockStart(entry));
    let i64_ty = IntegerType::get(ctx, 64, Signedness::Signless);
    let count = ConstantOp::new(
        ctx,
        Box::new(IntegerAttr::new(
            i64_ty,
            APInt::from_u64(layout.size.max(1), bw(64)),
        )),
    );
    let i8_ty: TypeHandle = IntegerType::get(ctx, 8, Signedness::Signless).into();
    let alloca = AllocaOp::new(ctx, i8_ty, count.get_result(ctx), 0);
    alloca.set_alignment(ctx, layout.align as u32);
    insert(ctx, rewriter, alloca.get_operation(), &site.loc);
    insert(ctx, rewriter, count.get_operation(), &site.loc);
    rewriter.set_insertion_point(point);
    Ok(alloca.get_result(ctx))
}

/// Copy `size` bytes of the raised error at `error` into `slot` when
/// `raised`, by an `hlcf.if` on it, as the MIR lowering's raising call
/// lands the error on its raise path.
fn land_error(
    ctx: &mut Context,
    rewriter: &mut DialectConversionRewriter,
    site: &Site,
    raised: Value,
    error: Value,
    slot: Value,
    size: u64,
) {
    let landing = IfOp::new(ctx, raised, Vec::new(), 0).get_operation();
    let then_yield = yielding_block(ctx, landing, 0, &site.loc);
    yielding_block(ctx, landing, 1, &site.loc);
    insert(ctx, rewriter, landing, &site.loc);
    rewriter.set_insertion_point(OpInsertionPoint::BeforeOperation(then_yield));
    let length = integer(ctx, rewriter, &site.loc, 64, size);
    let volatile = integer(ctx, rewriter, &site.loc, 1, 0);
    let void = VoidType::get(ctx).into();
    let ptr = pointer(ctx);
    let i64_ty = IntegerType::get(ctx, 64, Signedness::Signless).into();
    let i1_ty = IntegerType::get(ctx, 1, Signedness::Signless).into();
    let memcpy_ty = FuncType::get(ctx, void, vec![ptr, ptr, i64_ty, i1_ty], false);
    let memcpy = CallIntrinsicOp::new(
        ctx,
        StringAttr::new("llvm.memcpy.p0.p0.i64".to_string()),
        memcpy_ty,
        vec![slot, error, length, volatile],
    );
    insert(ctx, rewriter, memcpy.get_operation(), &site.loc);
    rewriter.set_insertion_point(OpInsertionPoint::BeforeOperation(site.op));
}

/// Give region `index` of `op` one block ending in `hlcf.yield`, and
/// return the yield.
fn yielding_block(
    ctx: &mut Context,
    op: Ptr<Operation>,
    index: usize,
    loc: &Location,
) -> Ptr<Operation> {
    let region = op.deref(ctx).get_region(index);
    let block = BasicBlock::new(ctx, None, Vec::new());
    block.insert_at_back(region, ctx);
    let yield_op = new_op::<YieldOp>(ctx, Vec::new(), Vec::new(), 0).get_operation();
    yield_op.deref_mut(ctx).set_loc(loc.clone());
    yield_op.insert_at_back(block, ctx);
    yield_op
}
