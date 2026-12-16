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
//!   of its physical one, and a zero-sized argument, which no physical one
//!   carries, a cast of an `llvm.undef` empty struct, as
//!   `dropEmptyStructArguments` materializes it.
//! - `hlcf.return` becomes `llvm.return` of its operand cast to the
//!   function's result type, or `llvm.unreachable` for a value-less return
//!   from a function returning a value, as the MIR lowering emits.
//! - `hlcf.unreachable` becomes a call of `llvm.trap` then
//!   `llvm.unreachable`, as upstream's `ConvertKGENUnreachable` does.
//! - `kgen.call` and `kgen.call_indirect` become `llvm.call` by the
//!   callee's native signature, with the raise edge the MIR lowering's
//!   raising call builds ([`calls`]).
//!
//! A return through an out-pointer, an aggregate result or a raising
//! function's outcome, and `lit.error_return` are refused by name (R3207).

mod calls;

use std::collections::HashMap;

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::StringAttr;
use pliron::builtin::op_interfaces::{
    OneRegionInterface, OneResultInterface, SingleBlockRegionInterface,
};
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::type_interfaces::FunctionTypeInterface;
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
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron_llvm::attributes::LinkageAttr;
use pliron_llvm::llvm_attrs::{LlvmAttrValue, LlvmAttributesAttr};
use pliron_llvm::ops::{CallIntrinsicOp, FuncOp, ReturnOp, UndefOp, UnreachableOp};
use pliron_llvm::types::{FuncType, VoidType};

use mojito_checked::declaration::InlineLevel;
use mojito_dialect::hlcf::ops::{ReturnOp as HlcfReturnOp, UnreachableOp as HlcfUnreachableOp};
use mojito_dialect::kgen::ops::{FuncOp as KgenFuncOp, Signature as KgenSignature};
use mojito_dialect::lit::ops::ErrorReturnOp;
use mojito_dialect::lit::structs::StructDeclOp;
use mojito_dialect::lit::traits::TraitDeclOp;
use mojito_dialect::mojito::cast::UnrealizedConversionCastOp;
use mojito_mir::mir::entry_parameter_ty;
use mojito_native::native::target::NativeTarget;
use mojito_types::types::{Ty, TyKind};

use super::carried;
use super::type_converter::{TypeConverter, is_empty};
use crate::lower::{FnSignature, LowerTy, ScalarTy, lower_ty, native_signature};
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
        };
        let converted = apply_dialect_conversion(ctx, &mut conversion, op)?;
        let erased = erase_type_symbols(ctx, module);
        let mut result = PassResult::default();
        result.ir_changed = converted | IRStatus::from(erased);
        Ok(result)
    }
}

/// The roadmap entry that owns a return through an out-pointer.
const OUT_POINTER_RETURNS: &str = "R3207";

/// What a function's conversion needs of its signature: its MIR symbol,
/// its native signature, how its result lowers, and its inline level.
struct FunctionAbi {
    symbol: String,
    signature: FnSignature,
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
        Ok(Self {
            symbol,
            signature: native,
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
            return Err(out_pointer_return(
                loc,
                &format!("`lit.error_return` of `{}`", abi.symbol),
            ));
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

    /// Give `entry` the physical arguments of `abi`'s signature, each old
    /// argument a cast of the physical one its slot passes, or of an
    /// `llvm.undef` empty struct for a zero-sized slot, which passes none.
    /// An argument whose converted type is not its slot's physical type is
    /// refused by name.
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
            let ty = argument.get_type(ctx);
            let converted = self.converter.convert(ctx, &abi.symbol, ty)?;
            let input = if is_empty(ctx, converted) && !lowered.has_slot(by_reference) {
                let undef = UndefOp::new(ctx, converted);
                insert(ctx, rewriter, undef.get_operation(), &loc);
                undef.get_result(ctx)
            } else if physical.get(next) == Some(&converted) {
                next += 1;
                entry.deref(ctx).get_argument(next - 1)
            } else {
                return refuse(format!(
                    "entry argument {slot} of `{}`, whose type converts to other than the argument its signature passes",
                    abi.symbol
                ));
            };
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
    /// following the MIR lowering's `lower_return` for each result kind.
    fn convert_return(
        &self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        op: Ptr<Operation>,
        abi: &FunctionAbi,
    ) -> Result<()> {
        let loc = op.deref(ctx).loc().clone();
        if abi.signature.outcome.is_some() {
            return Err(out_pointer_return(
                loc,
                &format!("`hlcf.return` of the raising function `{}`", abi.symbol),
            ));
        }
        let operand = op.deref(ctx).operands().next();
        let value = match (operand, &abi.ret) {
            (Some(_), Some(LowerTy::Aggregate { ty, .. })) => {
                return Err(out_pointer_return(
                    loc,
                    &format!("`hlcf.return` of `{}`'s `{ty}` result", abi.symbol),
                ));
            }
            (Some(value), Some(LowerTy::Scalar(scalar))) => {
                let result = scalar.handle(ctx);
                let converted = self
                    .converter
                    .convert(ctx, &abi.symbol, value.get_type(ctx))?;
                if converted != result {
                    return Err(carried(
                        loc,
                        PlironError {
                            function: Some(abi.symbol.clone()),
                            kind: PlironErrorKind::Unsupported {
                                construct: format!(
                                    "`hlcf.return` of `{}`, whose operand converts to other than its result",
                                    abi.symbol
                                ),
                            },
                            location: None,
                        },
                    ));
                }
                let cast = UnrealizedConversionCastOp::new(ctx, vec![value], vec![result]);
                insert(ctx, rewriter, cast.get_operation(), &loc);
                Some(cast.get_operation().deref(ctx).get_result(0))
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

/// The refusal of `construct`, a return through an out-pointer.
fn out_pointer_return(loc: Location, construct: &str) -> pliron::result::Error {
    carried(
        loc,
        PlironError {
            function: None,
            kind: PlironErrorKind::Unsupported {
                construct: format!(
                    "{construct}, which `{PASS_NAME}` returns through no out-pointer yet ({OUT_POINTER_RETURNS})"
                ),
            },
            location: None,
        },
    )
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
