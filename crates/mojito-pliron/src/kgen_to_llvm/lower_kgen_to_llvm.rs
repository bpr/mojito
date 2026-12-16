//! `lower-kgen-to-llvm`, upstream's first pass of the lowering to LLVM
//! (`Mojo/lib/KGENToLLVM/LowerKGENToLLVM.cpp`).
//!
//! As upstream's `runOnOperation` does, the pass builds its type converter
//! ([`TypeConverter`]), converts each `kgen.func` with the terminators and
//! the calls in it, and then erases the module's type symbols, its `lit.struct_decl`
//! and `lit.trait_decl` ops, whose declarations the converter already holds.
//!
//! - A `kgen.func` becomes an `llvm.func` of the native ABI's signature
//!   ([`native_signature`]), the signature the MIR lowering gives the same
//!   body. Its linkage is internal unless the compile exports it
//!   (upstream's `getLinkageKind`), and its inline level is `alwaysinline`
//!   or `noinline` as upstream's `convertInlineLevel` sets it. Its body
//!   moves into the new function, whose entry block takes the physical
//!   arguments: each old argument is a `mojito.unrealized_conversion_cast`
//!   of the value its parameter binding (`mir::parameter_bindings`) gives,
//!   as the MIR lowering's `bind_entry_registers` binds it. A value-bound
//!   one is its physical argument (loaded when a scalar passes by
//!   reference), or an `llvm.undef` empty struct when it is zero-sized and
//!   none carries it, as `dropEmptyStructArguments` materializes it; an
//!   address-bound one is its incoming pointer, a by-value scalar spilled
//!   to an alloca, or one-byte entry storage when none carries it.
//! - `hlcf.return` becomes `llvm.return`, as the MIR lowering's
//!   `lower_return` emits it: of its operand cast to the function's result
//!   type, or of nothing once it copies an aggregate result into the
//!   prepended sret pointer, or writes a raising function's ok payload and
//!   ok tag into its prepended outcome. A value-less return from a function
//!   returning a value is `llvm.unreachable`.
//! - `lit.error_return` copies the function's error slot, the register
//!   `mojito.body`'s `error_slot` names, into its outcome under the error
//!   tag and returns, as the MIR lowering's propagate block does. The slot
//!   holds the raised error as an owned `MjError`, which the outcome
//!   carries. A fieldless typed error's slot (`StopIteration`) holds none:
//!   its error return writes the static message `Name()` into the outcome,
//!   the `MjError` the MIR lowering's `store_raised` stages for the raise.
//!   A typed error with fields is refused naming its owner (R2093). A
//!   `raises Never` function, of the nonraising ABI, has no outcome, and
//!   its error return is `llvm.unreachable`.
//! - `hlcf.unreachable` becomes a call of `llvm.trap` then
//!   `llvm.unreachable`, as upstream's `ConvertKGENUnreachable` does.
//! - `kgen.call` and `kgen.call_indirect` become `llvm.call` by the
//!   callee's native signature, with the raise edge the MIR lowering's
//!   raising call builds ([`calls`]), which releases the `MjError` it lands
//!   in a fieldless typed error's slot by its type's drop glue ([`drops`]).
//!
//! Each static message an error return writes is a private `mjstr_<n>`
//! global, as the MIR lowering interns one, added to the module once the
//! conversion ends.

mod calls;
mod drops;

use std::cell::RefCell;
use std::collections::HashMap;

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::{IntegerAttr, StringAttr};
use pliron::builtin::op_interfaces::{
    OneRegionInterface, OneResultInterface, SingleBlockRegionInterface,
};
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::irbuild::dialect_conversion::{
    DialectConversion, DialectConversionRewriter, OperandsInfo, apply_dialect_conversion,
};
use pliron::irbuild::inserter::{BlockInsertionPoint, Inserter, OpInsertionPoint};
use pliron::irbuild::rewriter::Rewriter;
use pliron::linked_list::ContainsLinkedList;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::region::Region;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::utils::apint::{APInt, bw};
use pliron::value::Value;
use pliron_llvm::attributes::LinkageAttr;
use pliron_llvm::llvm_attrs::{LlvmAttrValue, LlvmAttributesAttr};
use pliron_llvm::op_interfaces::AlignableOpInterface;
use pliron_llvm::ops::{
    AddressOfOp, AllocaOp, CallIntrinsicOp, ConstantOp, FuncOp, GepIndex, GetElementPtrOp, LoadOp,
    ReturnOp, StoreOp, UndefOp, UnreachableOp,
};
use pliron_llvm::types::{FuncType, PointerType, VoidType};

use mojito_checked::declaration::InlineLevel;
use mojito_dialect::export::value_register;
use mojito_dialect::hlcf::ops::{ReturnOp as HlcfReturnOp, UnreachableOp as HlcfUnreachableOp};
use mojito_dialect::kgen::ops::{FuncOp as KgenFuncOp, Signature as KgenSignature};
use mojito_dialect::kgen::pog::OptionalNumber;
use mojito_dialect::lit::ops::ErrorReturnOp;
use mojito_dialect::lit::structs::StructDeclOp;
use mojito_dialect::lit::traits::TraitDeclOp;
use mojito_dialect::mojito::cast::UnrealizedConversionCastOp;
use mojito_dialect::mojito::{ATTR_KEY_MOJITO_BODY, BodyAttr};
use mojito_mir::mir::{ParameterBinding, entry_parameter_ty, parameter_bindings_of};
use mojito_native::native::layout::Layout;
use mojito_native::native::rt_abi::{MJ_TAG_ERR, MJ_TAG_OK};
use mojito_native::native::target::NativeTarget;
use mojito_types::types::{Ty, TyKind};

use super::carried;
use super::type_converter::{TypeConverter, is_empty};
use crate::lower::{
    FnSignature, LowerTy, OutcomeAbi, ScalarTy, lower_ty, native_signature, string_global,
};
use crate::{PlironError, PlironErrorKind};

/// The pass's name, upstream's.
pub const PASS_NAME: &str = "lower-kgen-to-llvm";

/// `lower-kgen-to-llvm` for `target`, exporting the functions whose MIR
/// symbols `exported` names, as upstream's compile marks the symbols it
/// exports.
pub struct LowerKgenToLlvmPass {
    target: NativeTarget,
    exported: Vec<String>,
}

impl LowerKgenToLlvmPass {
    pub const fn new(target: NativeTarget, exported: Vec<String>) -> Self {
        Self { target, exported }
    }
}

impl Pass for LowerKgenToLlvmPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a `builtin.module`"
            );
        };
        let converter = TypeConverter::from_module(ctx, module, &self.target)?;
        let functions: Vec<KgenFuncOp> = module
            .get_body(ctx, 0)
            .deref(ctx)
            .iter(ctx)
            .filter_map(|op| Operation::get_op::<KgenFuncOp>(op, ctx))
            .collect();
        let mut abis = HashMap::new();
        let mut symbols = HashMap::new();
        for func in functions {
            let abi = FunctionAbi::of(ctx, &converter, func)?;
            symbols.insert(func.get_operation(), abi.symbol.clone());
            abis.insert(abi.symbol.clone(), abi);
        }
        let mut conversion = KgenToLlvm {
            converter: &converter,
            exported: &self.exported,
            abis,
            symbols,
            error_slots: HashMap::new(),
            strings: RefCell::new(Vec::new()),
        };
        let converted = apply_dialect_conversion(ctx, &mut conversion, op)?;
        let strings = conversion.strings.into_inner();
        for (index, bytes) in strings.iter().enumerate() {
            let global = string_global(ctx, string_name(index)?, bytes);
            module.append_operation(ctx, global.get_operation(), 0);
        }
        let erased = erase_type_symbols(ctx, module);
        let mut result = PassResult::default();
        result.ir_changed = converted | IRStatus::from(erased || !strings.is_empty());
        Ok(result)
    }
}

/// The roadmap entry that owns a raised error of a typed error with
/// fields.
const TYPED_ERROR_FIELDS: &str = "R2093";

/// What a function's conversion needs of its signature: its MIR symbol,
/// its native signature, how its body binds each parameter, how its
/// result lowers, and its inline level.
struct FunctionAbi {
    symbol: String,
    signature: FnSignature,
    /// How the body binds each parameter slot, as
    /// [`mojito_mir::mir::parameter_bindings`] gives it.
    bindings: Vec<ParameterBinding>,
    /// The lowering of the value a return hands back, as the MIR
    /// lowering's `return_value_lower` gives it: `None` for a `None` or
    /// `Never` result.
    ret: Option<LowerTy>,
    inline: InlineLevel,
}

impl FunctionAbi {
    /// The ABI of `func`: its declaration's signature, the receiver and
    /// collectors typed by its entry block's arguments, as
    /// [`mojito_mir::mir::Signature::param_ty`] types them by a body's
    /// entry registers.
    fn of(ctx: &Context, converter: &TypeConverter, func: KgenFuncOp) -> Result<Self> {
        let op = func.get_operation();
        let KgenSignature { symbol, inline, .. } = KgenSignature::of(ctx, op)?;
        let loc = op.deref(ctx).loc().clone();
        let declarations = converter.declarations();
        let signature = declarations.signature(&symbol);
        let entries = func
            .body(ctx)
            .deref(ctx)
            .arguments()
            .map(|argument| converter.ty(ctx, argument.get_type(ctx)))
            .collect::<Result<Vec<Ty>>>()?;
        let slot_tys: Vec<Option<Ty>> = (0..signature.slot_count())
            .map(|slot| {
                signature.param_ty_with(slot, |slot| {
                    entries.get(slot).map(entry_parameter_ty).cloned()
                })
            })
            .collect();
        let layout = converter.layout();
        let native = native_signature(ctx, &symbol, signature, &slot_tys, &layout, declarations)
            .map_err(|error| carried(loc.clone(), error))?;
        let ret = if signature.returns_reference() {
            Some(LowerTy::Scalar(ScalarTy::Ptr(0)))
        } else {
            let ty = signature.ret_ty();
            (ty != TyKind::None && ty != TyKind::Never)
                .then(|| lower_ty(&symbol, &ty, &layout, declarations, None))
                .transpose()
                .map_err(|error| carried(loc, error))?
        };
        let bindings = parameter_bindings_of(signature, &slot_tys, declarations);
        Ok(Self {
            symbol,
            signature: native,
            bindings,
            ret,
            inline,
        })
    }
}

/// The conversion of `kgen.func`, its terminators, and its calls.
struct KgenToLlvm<'a> {
    converter: &'a TypeConverter,
    exported: &'a [String],
    /// Each function's ABI, by its MIR symbol.
    abis: HashMap<String, FunctionAbi>,
    /// The MIR symbol of each `kgen.func`, until it converts, and of each
    /// `llvm.func` one converted to.
    symbols: HashMap<Ptr<Operation>, String>,
    /// The error slot of each converted function holding one, by its MIR
    /// symbol: the value `mojito.body`'s `error_slot` names, recorded
    /// before the conversion erases the attribute with its `kgen.func`.
    error_slots: HashMap<String, Value>,
    /// The static strings the converted ops address, in first-interning
    /// order, the global of each named by its position ([`string_name`]).
    strings: RefCell<Vec<Vec<u8>>>,
}

impl DialectConversion for KgenToLlvm<'_> {
    /// A `kgen.func`, and a terminator or a call in one, whether or not it
    /// has converted yet: a trait requirement's `lit.fn` body is erased
    /// with its trait, not converted.
    fn can_convert_op(&self, ctx: &Context, op: Ptr<Operation>) -> bool {
        if Operation::is_op::<KgenFuncOp>(op, ctx) {
            return true;
        }
        (Operation::is_op::<HlcfReturnOp>(op, ctx)
            || Operation::is_op::<HlcfUnreachableOp>(op, ctx)
            || Operation::is_op::<ErrorReturnOp>(op, ctx)
            || calls::is_call(ctx, op))
            && enclosing_function(ctx, op).is_some()
    }

    fn rewrite(
        &mut self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        op: Ptr<Operation>,
        _operands_info: &OperandsInfo,
    ) -> Result<()> {
        if Operation::is_op::<KgenFuncOp>(op, ctx) {
            return self.convert_func(ctx, rewriter, op);
        }
        if Operation::is_op::<HlcfUnreachableOp>(op, ctx) {
            convert_unreachable(ctx, rewriter, op);
            return Ok(());
        }
        if calls::is_call(ctx, op) {
            return self.convert_call(ctx, rewriter, op);
        }
        let loc = op.deref(ctx).loc().clone();
        let Some(abi) = self.caller(ctx, op) else {
            return input_err!(
                loc,
                "`{PASS_NAME}` converts a function before its terminators"
            );
        };
        if Operation::is_op::<ErrorReturnOp>(op, ctx) {
            return self.convert_error_return(ctx, rewriter, op, abi);
        }
        self.convert_return(ctx, rewriter, op, abi)
    }
}

impl KgenToLlvm<'_> {
    /// `kgen.func` to `llvm.func`, upstream's `ConvertKGENFunc`.
    fn convert_func(
        &mut self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        op: Ptr<Operation>,
    ) -> Result<()> {
        let loc = op.deref(ctx).loc().clone();
        let Some(abi) = self
            .symbols
            .remove(&op)
            .and_then(|symbol| self.abis.get(&symbol))
        else {
            return input_err!(loc, "`{PASS_NAME}` converts each `kgen.func` once");
        };
        let name = Identifier::try_from(abi.signature.mangled.as_str())?;
        let func = FuncOp::new(ctx, name, abi.signature.func_ty);
        func.get_operation().deref_mut(ctx).set_loc(loc.clone());
        let linkage = if self.exported.contains(&abi.symbol) {
            LinkageAttr::ExternalLinkage
        } else {
            LinkageAttr::InternalLinkage
        };
        func.set_attr_llvm_function_linkage(ctx, linkage);
        if let Some(attribute) = inline_attribute(abi.inline) {
            let mut attributes = LlvmAttributesAttr::new();
            attributes.set(attribute, LlvmAttrValue::Unit);
            func.set_attr_llvm_func_attrs(ctx, attributes);
        }
        rewriter.insert_operation(ctx, func.get_operation());
        let region = Operation::add_region(func.get_operation(), ctx);
        let source = Operation::get_op::<KgenFuncOp>(op, ctx).map(|source| source.get_region(ctx));
        if let Some(slot) = source.and_then(|source| error_slot(ctx, op, source)) {
            self.error_slots.insert(abi.symbol.clone(), slot);
        }
        if let Some(source) = source {
            rewriter.inline_region(ctx, source, BlockInsertionPoint::AtRegionStart(region));
        }
        let Some(entry) = func.get_entry_block(ctx) else {
            return input_err!(loc, "a `kgen.func`'s body has its one block");
        };
        self.convert_entry(ctx, rewriter, abi, entry)?;
        rewriter.erase_operation(ctx, op);
        let symbol = abi.symbol.clone();
        self.symbols.insert(func.get_operation(), symbol);
        Ok(())
    }

    /// The ABI of the converted function enclosing `op`, if one does.
    fn caller(&self, ctx: &Context, op: Ptr<Operation>) -> Option<&FunctionAbi> {
        enclosing_function(ctx, op)
            .filter(|func| Operation::is_op::<FuncOp>(*func, ctx))
            .and_then(|func| self.symbols.get(&func))
            .and_then(|symbol| self.abis.get(symbol))
    }

    /// Give `entry` the physical arguments of `abi`'s signature, and bind
    /// each old argument, by its parameter's binding, to a cast of the
    /// value the MIR lowering's `bind_entry_registers` binds its entry
    /// register to.
    ///
    /// A value-bound parameter is its incoming argument, loaded when its
    /// signature passes a scalar by reference, or an `llvm.undef` empty
    /// struct when no argument passes it (a zero-sized one), as
    /// `dropEmptyStructArguments` materializes it. An address-bound one is
    /// its incoming pointer, a scalar its signature passes by value spilled
    /// to an alloca of its own, or one-byte entry storage when no argument
    /// passes it, never a null pointer a dereference guard would classify
    /// as dangling. An argument whose converted type is not the value its
    /// binding gives is refused by name.
    fn convert_entry(
        &self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        abi: &FunctionAbi,
        entry: Ptr<BasicBlock>,
    ) -> Result<()> {
        let loc = entry
            .deref(ctx)
            .get_parent_op(ctx)
            .map_or(Location::Unknown, |func| func.deref(ctx).loc().clone());
        let refuse = |message: String| {
            Err(carried(
                loc.clone(),
                PlironError {
                    function: Some(abi.symbol.clone()),
                    kind: PlironErrorKind::Unsupported { construct: message },
                    location: None,
                },
            ))
        };
        let old: Vec<Value> = entry.deref(ctx).arguments().collect();
        let physical: Vec<TypeHandle> = abi.signature.func_ty.deref(ctx).arg_types();
        for (index, ty) in physical.iter().enumerate() {
            BasicBlock::insert_argument(entry, ctx, index, *ty);
        }
        let point = entry
            .deref(ctx)
            .iter(ctx)
            .next()
            .map_or(OpInsertionPoint::AtBlockEnd(entry), |first| {
                OpInsertionPoint::BeforeOperation(first)
            });
        rewriter.set_insertion_point(point);
        let mut next = usize::from(abi.signature.sret.is_some() || abi.signature.outcome.is_some());
        for (slot, argument) in old.iter().enumerate() {
            let Some(lowered) = abi.signature.params.get(slot) else {
                return refuse(format!(
                    "entry argument {slot} of `{}`, which its signature does not declare",
                    abi.symbol
                ));
            };
            let by_reference = abi.signature.ref_params.get(slot).copied().unwrap_or(false);
            let incoming = lowered.has_slot(by_reference).then(|| {
                next += 1;
                entry.deref(ctx).get_argument(next - 1)
            });
            let binding = abi
                .bindings
                .get(slot)
                .copied()
                .unwrap_or(ParameterBinding::Value);
            let ty = argument.get_type(ctx);
            let converted = self.converter.convert(ctx, &abi.symbol, ty)?;
            let by_pointer = by_reference || matches!(lowered, LowerTy::Aggregate { .. });
            let input = match (binding, lowered, incoming) {
                (ParameterBinding::Value, _, None) => {
                    let undef = UndefOp::new(ctx, converted);
                    insert(ctx, rewriter, undef.get_operation(), &loc);
                    undef.get_result(ctx)
                }
                (ParameterBinding::Value, LowerTy::Scalar(scalar), Some(value)) if by_reference => {
                    let load = LoadOp::new(ctx, value, scalar.handle(ctx));
                    insert(ctx, rewriter, load.get_operation(), &loc);
                    load.get_result(ctx)
                }
                (ParameterBinding::Value, _, Some(value)) => value,
                (_, _, None) => {
                    let one_byte = Layout { size: 0, align: 1 };
                    entry_storage(ctx, rewriter, entry, &loc, one_byte)
                }
                (_, _, Some(value)) if by_pointer => value,
                (_, LowerTy::Scalar(scalar), Some(value)) => {
                    let one = integer(ctx, rewriter, &loc, 64, 1);
                    let alloca = AllocaOp::new(ctx, scalar.handle(ctx), one, 0);
                    insert(ctx, rewriter, alloca.get_operation(), &loc);
                    let spilled = alloca.get_result(ctx);
                    let store = StoreOp::new(ctx, value, spilled);
                    insert(ctx, rewriter, store.get_operation(), &loc);
                    spilled
                }
                (_, _, Some(_)) => {
                    return refuse(format!(
                        "the address-bound entry argument {slot} of `{}`, which its signature passes by value",
                        abi.symbol
                    ));
                }
            };
            if input.get_type(ctx) != converted {
                return refuse(format!(
                    "entry argument {slot} of `{}`, whose type converts to other than the value its binding gives",
                    abi.symbol
                ));
            }
            let cast = UnrealizedConversionCastOp::new(ctx, vec![input], vec![ty]);
            insert(ctx, rewriter, cast.get_operation(), &loc);
            let output = cast.get_operation().deref(ctx).get_result(0);
            rewriter.replace_value_uses_with(ctx, *argument, output);
        }
        if next != physical.len() {
            return refuse(format!(
                "`{}`, whose signature passes {} arguments its entry block does not take",
                abi.symbol,
                physical.len() - next
            ));
        }
        for index in (physical.len()..physical.len() + old.len()).rev() {
            BasicBlock::remove_argument(entry, ctx, index);
        }
        Ok(())
    }

    /// `hlcf.return` to `llvm.return`, upstream's `ConvertKGENReturn`,
    /// following the MIR lowering's `lower_return` for each result kind:
    /// an aggregate result is copied into the sret pointer, and a raising
    /// function's return writes its outcome.
    fn convert_return(
        &self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        op: Ptr<Operation>,
        abi: &FunctionAbi,
    ) -> Result<()> {
        let loc = op.deref(ctx).loc().clone();
        let operand = op.deref(ctx).operands().next();
        rewriter.set_insertion_point(OpInsertionPoint::BeforeOperation(op));
        if let Some(outcome) = &abi.signature.outcome {
            return self.convert_raising_return(ctx, rewriter, op, abi, outcome, operand);
        }
        let value = match (operand, &abi.ret) {
            (Some(value), Some(LowerTy::Aggregate { layout, .. })) => {
                let address = self.returned(ctx, rewriter, abi, &loc, value, pointer(ctx))?;
                let sret = out_pointer(ctx, op, &loc)?;
                mem_copy(ctx, rewriter, &loc, sret, address, layout.size);
                None
            }
            (Some(value), Some(LowerTy::Scalar(scalar))) => {
                let result = scalar.handle(ctx);
                Some(self.returned(ctx, rewriter, abi, &loc, value, result)?)
            }
            (None, Some(_)) => {
                let unreachable = UnreachableOp::new(ctx);
                insert(ctx, rewriter, unreachable.get_operation(), &loc);
                rewriter.erase_operation(ctx, op);
                return Ok(());
            }
            (Some(_), Some(LowerTy::ZeroSized)) | (_, None) => None,
        };
        let ret = ReturnOp::new(ctx, value);
        insert(ctx, rewriter, ret.get_operation(), &loc);
        rewriter.erase_operation(ctx, op);
        Ok(())
    }

    /// The return `op` of the raising function `abi`, as the MIR
    /// lowering's `lower_raising_return` writes it: the ok payload
    /// `operand` into `outcome`, a scalar stored and an aggregate copied,
    /// then the ok tag, and a return of nothing.
    fn convert_raising_return(
        &self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        op: Ptr<Operation>,
        abi: &FunctionAbi,
        outcome: &OutcomeAbi,
        operand: Option<Value>,
    ) -> Result<()> {
        let loc = op.deref(ctx).loc().clone();
        let out = out_pointer(ctx, op, &loc)?;
        match (&outcome.ok, operand) {
            (LowerTy::ZeroSized, _) => {}
            (_, None) => {
                let unreachable = UnreachableOp::new(ctx);
                insert(ctx, rewriter, unreachable.get_operation(), &loc);
                rewriter.erase_operation(ctx, op);
                return Ok(());
            }
            (LowerTy::Scalar(scalar), Some(value)) => {
                let handle = scalar.handle(ctx);
                let value = self.returned(ctx, rewriter, abi, &loc, value, handle)?;
                let address = byte_offset(ctx, rewriter, &loc, out, outcome.ok_offset);
                let store = StoreOp::new(ctx, value, address);
                insert(ctx, rewriter, store.get_operation(), &loc);
            }
            (LowerTy::Aggregate { layout, .. }, Some(value)) => {
                let address = self.returned(ctx, rewriter, abi, &loc, value, pointer(ctx))?;
                let payload = byte_offset(ctx, rewriter, &loc, out, outcome.ok_offset);
                mem_copy(ctx, rewriter, &loc, payload, address, layout.size);
            }
        }
        tag_and_return(ctx, rewriter, &loc, out, MJ_TAG_OK);
        rewriter.erase_operation(ctx, op);
        Ok(())
    }

    /// `lit.error_return` of the function `abi`: its error slot copied into
    /// its outcome's error area under the error tag, and a return of
    /// nothing, as the MIR lowering's propagate block hands the staged
    /// error out.
    fn convert_error_return(
        &self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        op: Ptr<Operation>,
        abi: &FunctionAbi,
    ) -> Result<()> {
        let loc = op.deref(ctx).loc().clone();
        rewriter.set_insertion_point(OpInsertionPoint::BeforeOperation(op));
        let Some(outcome) = &abi.signature.outcome else {
            let unreachable = UnreachableOp::new(ctx);
            insert(ctx, rewriter, unreachable.get_operation(), &loc);
            rewriter.erase_operation(ctx, op);
            return Ok(());
        };
        let Some(slot) = self.error_slots.get(&abi.symbol).copied() else {
            return input_err!(
                loc,
                "`lit.error_return` of `{}` hands out an error slot its body defines",
                abi.symbol
            );
        };
        let held = self.held_error(ctx, &abi.symbol, slot, &loc)?;
        let out = out_pointer(ctx, op, &loc)?;
        let error = byte_offset(ctx, rewriter, &loc, out, outcome.err_offset);
        match held {
            HeldError::Message(size) => {
                let slot = self.returned(ctx, rewriter, abi, &loc, slot, pointer(ctx))?;
                mem_copy(ctx, rewriter, &loc, error, slot, size);
            }
            HeldError::Fieldless(name) => {
                let message = format!("{name}()").into_bytes();
                self.store_static_message(ctx, rewriter, &loc, error, message)?;
            }
        }
        tag_and_return(ctx, rewriter, &loc, out, MJ_TAG_ERR);
        rewriter.erase_operation(ctx, op);
        Ok(())
    }

    /// `value`, which a return of the function `abi` hands out, cast to
    /// `expected`, the physical type it returns at, which its `kgen` type
    /// must convert to.
    fn returned(
        &self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        abi: &FunctionAbi,
        loc: &Location,
        value: Value,
        expected: TypeHandle,
    ) -> Result<Value> {
        let converted = self
            .converter
            .convert(ctx, &abi.symbol, value.get_type(ctx))?;
        if converted != expected {
            return Err(refusal(
                loc,
                &abi.symbol,
                format!(
                    "a return of `{}`, whose operand converts to other than its result",
                    abi.symbol
                ),
            ));
        }
        Ok(cast(ctx, rewriter, loc, value, expected))
    }

    /// Store the static `String` over `message`'s interned bytes into the
    /// `MjError` storage at `storage`, as the MIR lowering's
    /// `store_static_message` builds one: its data pointer, its length,
    /// and a capacity field of 0.
    fn store_static_message(
        &self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        loc: &Location,
        storage: Value,
        message: Vec<u8>,
    ) -> Result<()> {
        let length = message.len() as u64;
        let index = {
            let mut strings = self.strings.borrow_mut();
            strings
                .iter()
                .position(|interned| *interned == message)
                .unwrap_or_else(|| {
                    strings.push(message);
                    strings.len() - 1
                })
        };
        let address = AddressOfOp::new(ctx, string_name(index)?, 0);
        insert(ctx, rewriter, address.get_operation(), loc);
        let fields = [
            address.get_result(ctx),
            integer(ctx, rewriter, loc, 64, length),
            integer(ctx, rewriter, loc, 64, 0),
        ];
        for (offset, field) in [0, 8, 16].into_iter().zip(fields) {
            let at = byte_offset(ctx, rewriter, loc, storage, offset);
            let store = StoreOp::new(ctx, field, at);
            insert(ctx, rewriter, store.get_operation(), loc);
        }
        Ok(())
    }

    /// What the error slot `slot` of a function or a call in `function`
    /// holds: the raised error as an owned `MjError`, of its size, when
    /// the slot's element is an `Error`, or a `String`, which a raise
    /// converts to one, as the outcome carries it; otherwise a typed
    /// error, which the outcome carries no value of, refused unless it is
    /// fieldless, as the MIR lowering's `fieldless_error` refuses it.
    fn held_error(
        &self,
        ctx: &Context,
        function: &str,
        slot: Value,
        loc: &Location,
    ) -> Result<HeldError> {
        let slot_ty = self.converter.ty(ctx, slot.get_type(ctx))?;
        let Some((element, _)) = slot_ty.kind().address_parts() else {
            return input_err!(loc.clone(), "an error slot is an address");
        };
        let holds_message = element.kind().is_error()
            || element
                .kind()
                .as_non_simd_struct()
                .is_some_and(|(name, _)| mojito_symbol::symbol::is_stdlib_string_struct(name));
        let size = self
            .converter
            .layout()
            .layout_of(element)
            .map(|layout| layout.size)
            .map_err(|error| {
                refusal(
                    loc,
                    function,
                    format!("an error slot in `{function}` ({error})"),
                )
            })?;
        if holds_message {
            return Ok(HeldError::Message(size));
        }
        match element.kind().as_non_simd_struct() {
            Some((name, _)) if size == 0 => Ok(HeldError::Fieldless(name.to_string())),
            _ => Err(refusal(
                loc,
                function,
                format!(
                    "an error slot in `{function}` of a typed error `{element}` with fields, which the outcome carries no value of ({TYPED_ERROR_FIELDS})"
                ),
            )),
        }
    }
}

/// What an error slot holds ([`KgenToLlvm::held_error`]).
enum HeldError {
    /// An owned `MjError` of this size, which the outcome carries.
    Message(u64),
    /// The fieldless typed error struct of this name, which the outcome
    /// carries as the `MjError` of its static message `Name()`.
    Fieldless(String),
}

/// The name of the global holding the static string interned at `index`,
/// `mjstr_<index>`, as the MIR lowering names its constant pool.
fn string_name(index: usize) -> Result<Identifier> {
    Identifier::try_from(format!("mjstr_{index}").as_str())
}

/// The `kgen.func` or `llvm.func` enclosing `op`, if any.
fn enclosing_function(ctx: &Context, op: Ptr<Operation>) -> Option<Ptr<Operation>> {
    std::iter::successors(op.deref(ctx).get_parent_op(ctx), |parent| {
        parent.deref(ctx).get_parent_op(ctx)
    })
    .find(|parent| {
        Operation::is_op::<KgenFuncOp>(*parent, ctx) || Operation::is_op::<FuncOp>(*parent, ctx)
    })
}

/// Insert `op` at the rewriter's insertion point, at `loc`.
fn insert(
    ctx: &Context,
    rewriter: &mut DialectConversionRewriter,
    op: Ptr<Operation>,
    loc: &Location,
) {
    op.deref_mut(ctx).set_loc(loc.clone());
    rewriter.insert_operation(ctx, op);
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

/// Fresh byte storage of `layout` at the start of the entry block
/// `entry`, as the MIR lowering's `entry_alloca` hoists it, so a block
/// that runs repeatedly reuses one slot; zero-sized storage still takes
/// one byte for a stable address.
fn entry_storage(
    ctx: &mut Context,
    rewriter: &mut DialectConversionRewriter,
    entry: Ptr<BasicBlock>,
    loc: &Location,
    layout: Layout,
) -> Value {
    let point = rewriter.get_insertion_point();
    rewriter.set_insertion_point(OpInsertionPoint::AtBlockStart(entry));
    let i64_ty = IntegerType::get(ctx, 64, Signedness::Signless);
    let size = APInt::from_u64(layout.size.max(1), bw(64));
    let count = ConstantOp::new(ctx, Box::new(IntegerAttr::new(i64_ty, size)));
    let i8_ty: TypeHandle = IntegerType::get(ctx, 8, Signedness::Signless).into();
    let alloca = AllocaOp::new(ctx, i8_ty, count.get_result(ctx), 0);
    alloca.set_alignment(ctx, layout.align as u32);
    insert(ctx, rewriter, alloca.get_operation(), loc);
    insert(ctx, rewriter, count.get_operation(), loc);
    rewriter.set_insertion_point(point);
    alloca.get_result(ctx)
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

/// `size` bytes copied from `src` to `dest` by `llvm.memcpy`, as the MIR
/// lowering's `mem_copy` copies them; nothing for none.
fn mem_copy(
    ctx: &mut Context,
    rewriter: &mut DialectConversionRewriter,
    loc: &Location,
    dest: Value,
    src: Value,
    size: u64,
) {
    if size == 0 {
        return;
    }
    let length = integer(ctx, rewriter, loc, 64, size);
    let volatile = integer(ctx, rewriter, loc, 1, 0);
    let void = VoidType::get(ctx).into();
    let ptr = pointer(ctx);
    let i64_ty = IntegerType::get(ctx, 64, Signedness::Signless).into();
    let i1_ty = IntegerType::get(ctx, 1, Signedness::Signless).into();
    let memcpy_ty = FuncType::get(ctx, void, vec![ptr, ptr, i64_ty, i1_ty], false);
    let memcpy = CallIntrinsicOp::new(
        ctx,
        StringAttr::new("llvm.memcpy.p0.p0.i64".to_string()),
        memcpy_ty,
        vec![dest, src, length, volatile],
    );
    insert(ctx, rewriter, memcpy.get_operation(), loc);
}

/// The refusal of `construct` in the function `function`, at `loc`.
fn refusal(loc: &Location, function: &str, construct: String) -> pliron::result::Error {
    carried(
        loc.clone(),
        PlironError {
            function: Some(function.to_string()),
            kind: PlironErrorKind::Unsupported { construct },
            location: None,
        },
    )
}

/// The out-pointer of the converted function enclosing `op`, the first
/// argument of its entry block: an aggregate result's sret pointer, or a
/// raising function's outcome.
fn out_pointer(ctx: &Context, op: Ptr<Operation>, loc: &Location) -> Result<Value> {
    enclosing_function(ctx, op)
        .and_then(|func| Operation::get_op::<FuncOp>(func, ctx))
        .and_then(|func| func.get_entry_block(ctx))
        .filter(|entry| entry.deref(ctx).get_num_arguments() > 0)
        .map(|entry| entry.deref(ctx).get_argument(0))
        .map_or_else(
            || {
                input_err!(
                    loc.clone(),
                    "a function returning through an out-pointer takes it first"
                )
            },
            Ok,
        )
}

/// Store `tag` into the outcome `out` and return nothing, as a raising
/// function's return ends.
fn tag_and_return(
    ctx: &mut Context,
    rewriter: &mut DialectConversionRewriter,
    loc: &Location,
    out: Value,
    tag: u32,
) {
    let tag = integer(ctx, rewriter, loc, 32, u64::from(tag));
    let store = StoreOp::new(ctx, tag, out);
    insert(ctx, rewriter, store.get_operation(), loc);
    let ret = ReturnOp::new(ctx, None);
    insert(ctx, rewriter, ret.get_operation(), loc);
}

/// The error slot of the `kgen.func` `func`, whose body is `body`: the
/// value its `mojito.body`'s `error_slot` names, if it names one the body
/// defines. A body no raise leaves, its raises all caught, defines none.
fn error_slot(ctx: &Context, func: Ptr<Operation>, body: Ptr<Region>) -> Option<Value> {
    let named = func
        .deref(ctx)
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .map(|body| body.error_slot.clone());
    let Some(OptionalNumber::Some(reg)) = named else {
        return None;
    };
    register_value(ctx, body, reg)
}

/// The value named after the register `reg` in `region`, a block's
/// argument or an op's result, at any depth.
fn register_value(ctx: &Context, region: Ptr<Region>, reg: u32) -> Option<Value> {
    let named = |value: &Value| value_register(ctx, *value).ok() == Some(reg);
    let blocks: Vec<Ptr<BasicBlock>> = region.deref(ctx).iter(ctx).collect();
    blocks.into_iter().find_map(|block| {
        let argument = block.deref(ctx).arguments().find(named);
        argument.or_else(|| {
            let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
            ops.into_iter().find_map(|op| {
                let result = op.deref(ctx).results().find(named);
                let regions: Vec<Ptr<Region>> = op.deref(ctx).regions().collect();
                result.or_else(|| {
                    regions
                        .into_iter()
                        .find_map(|inner| register_value(ctx, inner, reg))
                })
            })
        })
    })
}

/// `hlcf.unreachable` to a call of `llvm.trap` and `llvm.unreachable`,
/// upstream's `ConvertKGENUnreachable`.
fn convert_unreachable(
    ctx: &mut Context,
    rewriter: &mut DialectConversionRewriter,
    op: Ptr<Operation>,
) {
    let loc = op.deref(ctx).loc().clone();
    let void = VoidType::get(ctx).into();
    let trap_ty = FuncType::get(ctx, void, Vec::new(), false);
    let trap = CallIntrinsicOp::new(
        ctx,
        StringAttr::new("llvm.trap".to_string()),
        trap_ty,
        Vec::new(),
    );
    insert(ctx, rewriter, trap.get_operation(), &loc);
    let unreachable = UnreachableOp::new(ctx);
    insert(ctx, rewriter, unreachable.get_operation(), &loc);
    rewriter.erase_operation(ctx, op);
}

/// The LLVM function attribute upstream's `convertInlineLevel` gives
/// `level`, if any.
const fn inline_attribute(level: InlineLevel) -> Option<&'static str> {
    match level {
        InlineLevel::Automatic => None,
        InlineLevel::Always | InlineLevel::NoDebug | InlineLevel::Builtin => Some("alwaysinline"),
        InlineLevel::Never => Some("noinline"),
    }
}

/// Erase the module's type symbols, its `lit.struct_decl` and
/// `lit.trait_decl` ops with the ops they hold, as upstream erases its
/// `kgen.struct_instance` symbols, and return whether any were.
fn erase_type_symbols(ctx: &mut Context, module: ModuleOp) -> bool {
    let symbols: Vec<Ptr<Operation>> = module
        .get_body(ctx, 0)
        .deref(ctx)
        .iter(ctx)
        .filter(|op| {
            Operation::is_op::<StructDeclOp>(*op, ctx) || Operation::is_op::<TraitDeclOp>(*op, ctx)
        })
        .collect();
    for op in &symbols {
        Operation::erase(*op, ctx);
    }
    !symbols.is_empty()
}
