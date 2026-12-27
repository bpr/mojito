//! A list display's construction over constants, written in place of the
//! constant it stands for.
//!
//! A reflected field-name list (`reflect[T].field_names()`) read at an
//! `Array` at run time is the display of its names. Its ops are the call
//! the emitter lowers a display `[a, b]` to: the `VariadicList` over the
//! elements, built by its `@implicit` constructor, and the struct's
//! `__list_literal__` initializer called on it. They name templates and
//! their arguments as an emitted body's do, for the elaborator to process
//! as the ops of the body they join.

use pliron::builtin::op_interfaces::OneResultInterface;
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_ast::lang_items::{LangItem, LangMethod};
use mojito_types::types::Ty;

use crate::import::pointer_conversion;
use crate::kgen::call::{CallOp, FuncSymbolAttr};
use crate::kgen::constant::{Constant, ParamConstantOp};
use crate::kgen::declared_params::DeclaredParams;
use crate::kgen::module::KgenModule;
use crate::kgen::param::ParamAttr;
use crate::kgen::param::domain::closed_type;
use crate::kgen::param::value::PayloadValue;
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::kgen::types::{GeneratorType, NoneType, PointerType};
use crate::mojito::call::CallAttr;
use crate::pop::array::ArrayCreateOp;
use crate::pop::memory::{StackAllocLifetimeStartOp, StackAllocationOp, StoreOp};
use crate::rewriter::PatternRewriter;
use crate::transforms::lifecycle_calls::plain_gap;
use crate::types::{PayloadAddressSpace, PayloadTyArg, dyn_cast};
use crate::variadic_list::{
    array_lit_ref_type, element_lit_ref_type, element_origin, list_array_type,
    list_constructor_args, variadic_list_type,
};

/// The display a constant is built as.
pub struct ListDisplay<'d> {
    /// The type of its elements.
    pub element: TypeHandle,
    pub elements: Vec<Constant>,
    /// The `__list_literal__` initializer called on them, and the
    /// compile-time arguments it is called at, each by its parameter's name.
    pub initializer: &'d str,
    pub arguments: Vec<(&'static str, PayloadTyArg)>,
    /// Whether the initializer's collector owns its elements (`var *xs`).
    pub owned: bool,
}

/// Write `display` in place of `constant`, whose result takes the
/// initializer's, in a program whose symbols are `symbols`.
///
/// The ops made are given in order. The storage they spill to is never
/// ended: an elaborated body says nothing of when a call's temporaries die.
///
/// # Errors
///
/// When `symbols` name no `VariadicList` or no callee.
pub fn construct_display(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    constant: ParamConstantOp,
    display: ListDisplay<'_>,
    symbols: &KgenModule,
) -> Result<Vec<Ptr<Operation>>> {
    let site = constant.get_operation();
    let mut writer = DisplayWriter {
        rewriter,
        site,
        symbols,
        made: Vec::new(),
    };
    let ListDisplay {
        element,
        elements,
        initializer,
        arguments,
        owned,
    } = display;
    let values: Vec<Value> = elements
        .into_iter()
        .map(|value| writer.constant(ctx, value, element))
        .collect();
    let reference = element_lit_ref_type(ctx, element, owned);
    let references = values
        .into_iter()
        .map(|value| writer.spill(ctx, value, (element, reference)))
        .collect();
    let list = writer.list(ctx, references, element, owned)?;
    let none = NoneType::get(ctx).into();
    let value = ParamAttr::constant(ctx, none, PayloadValue::None);
    let none = writer.constant(ctx, value.into(), none);
    let none_type = closed_type(ctx, &Ty::none_type());
    let marker = writer.call(
        ctx,
        (LangMethod::NoneFromNone.symbol(), Vec::new()),
        vec![none],
        none_type,
    )?;
    // The initializer takes the keyword-only `__list_literal__` marker after
    // its collector, operand 0.
    let result = constant.get_result(ctx);
    let gap = CallAttr {
        receiver: OptionalType::Absent,
        spread: OptionalNumber::Some(0),
        param_args: Vec::new(),
    };
    let arguments = writer.applied(ctx, initializer, |ctx, params| {
        params.apply_named(ctx, &arguments)
    })?;
    let callee = writer.callee(ctx, initializer, arguments)?;
    let call = CallOp::new(
        ctx,
        callee,
        gap,
        vec![list, marker],
        vec![result.get_type(ctx)],
    )
    .get_operation();
    writer.rewriter.replace_result(ctx, site, result, call);
    writer.insert(ctx, call);
    let made = writer.made;
    Operation::erase(site, ctx);
    Ok(made)
}

/// What writes the ops of a display before `site`, at its location.
struct DisplayWriter<'w, 'a, 'd> {
    rewriter: &'w mut PatternRewriter<'a>,
    site: Ptr<Operation>,
    symbols: &'d KgenModule,
    made: Vec<Ptr<Operation>>,
}

impl DisplayWriter<'_, '_, '_> {
    fn insert(&mut self, ctx: &Context, op: Ptr<Operation>) {
        op.insert_before(ctx, self.site);
        self.made.push(op);
    }

    /// Insert `op`, its one result named.
    fn define(&mut self, ctx: &Context, op: Ptr<Operation>) -> Value {
        let value = self.rewriter.define_unspanned(ctx, self.site, op);
        self.insert(ctx, op);
        value
    }

    fn constant(&mut self, ctx: &mut Context, value: Constant, ty: TypeHandle) -> Value {
        let constant = ParamConstantOp::new(ctx, value, ty).get_operation();
        self.define(ctx, constant)
    }

    /// Store `value`, of type `ty`, in storage of its own, and give the
    /// `reference` to it.
    fn spill(
        &mut self,
        ctx: &mut Context,
        value: Value,
        (ty, reference): (TypeHandle, TypeHandle),
    ) -> Value {
        let pointer = PointerType::get(ctx, ty, PayloadAddressSpace::Known(0)).into();
        let allocation = StackAllocationOp::new(ctx, pointer).get_operation();
        let address = self.define(ctx, allocation);
        let start = StackAllocLifetimeStartOp::new(ctx, vec![address]).get_operation();
        let store = StoreOp::new(ctx, value, address).get_operation();
        for op in [start, store] {
            self.rewriter.locate_at(ctx, self.site, op);
            self.insert(ctx, op);
        }
        let converted = pointer_conversion(ctx, address, reference);
        self.define(ctx, converted)
    }

    /// The `VariadicList` of the `element`s `references` address, which its
    /// `@implicit` constructor builds from the reference to their array.
    fn list(
        &mut self,
        ctx: &mut Context,
        references: Vec<Value>,
        element: TypeHandle,
        owned: bool,
    ) -> Result<Value> {
        let name = LangItem::VariadicList.linked();
        let list = self.symbols.lookup_struct(name);
        let Some(list) = list.and_then(|list| list.generator(ctx)) else {
            return input_err_noloc!("a list display's `{name}` is declared by nothing");
        };
        let symbol = LangMethod::VariadicListInit.symbol();
        let length = references.len();
        let array_ty = list_array_type(ctx, element, owned, length);
        let array = ArrayCreateOp::new(ctx, references, array_ty).get_operation();
        let array = self.define(ctx, array);
        let array = self.spill(ctx, array, (array_ty, array_lit_ref_type(ctx, array_ty)));
        let origin = element_origin(ctx, owned);
        let list = DeclaredParams::new(ctx, &list);
        let list = variadic_list_type(ctx, &list, element, (owned, owned), origin);
        let arguments = self.applied(ctx, symbol, |ctx, constructor| {
            list_constructor_args(ctx, constructor, element, owned, length)
        })?;
        self.call(ctx, (symbol, arguments), vec![array], list)
    }

    /// The `result` of the call of `symbol` at `arguments` on `operands`.
    fn call(
        &mut self,
        ctx: &mut Context,
        (symbol, arguments): (&str, Vec<PayloadTyArg>),
        operands: Vec<Value>,
        result: TypeHandle,
    ) -> Result<Value> {
        let callee = self.callee(ctx, symbol, arguments)?;
        let call = CallOp::new(ctx, callee, plain_gap(), operands, vec![result]).get_operation();
        Ok(self.define(ctx, call))
    }

    /// The arguments `apply` gives the parameters `symbol` declares, none for
    /// a callee that declares none.
    fn applied(
        &self,
        ctx: &Context,
        symbol: &str,
        apply: impl FnOnce(&Context, &DeclaredParams<'_>) -> Vec<PayloadTyArg>,
    ) -> Result<Vec<PayloadTyArg>> {
        let signature = self.signature(ctx, symbol)?;
        Ok(dyn_cast::<GeneratorType>(ctx, signature)
            .map_or_default(|callee| apply(ctx, &DeclaredParams::new(ctx, &callee))))
    }

    /// The signature `symbol` declares.
    fn signature(&self, ctx: &Context, symbol: &str) -> Result<TypeHandle> {
        self.symbols.function_type(ctx, symbol)?.map_or_else(
            || input_err_noloc!("a list display's callee `{symbol}` is declared by nothing"),
            Ok,
        )
    }

    /// The callee attribute of a call of `symbol` at `arguments`.
    fn callee(
        &self,
        ctx: &Context,
        symbol: &str,
        arguments: Vec<PayloadTyArg>,
    ) -> Result<FuncSymbolAttr> {
        Ok(FuncSymbolAttr {
            symbol: symbol.to_string(),
            arguments,
            signature: self.signature(ctx, symbol)?,
        })
    }
}
