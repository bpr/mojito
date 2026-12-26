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
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_ast::lang_items::{LangItem, LangMethod};
use mojito_checked::declarations::Declarations;
use mojito_types::types::{AddressSpaceSlot, Ty, TyArg, variadic_list_type};

use crate::import::pointer_conversion;
use crate::kgen::call::{CallOp, FuncSymbolAttr};
use crate::kgen::constant::{ParamConstantOp, import_constant};
use crate::kgen::module::KgenModule;
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::mojito::call::CallAttr;
use crate::pop::array::ArrayCreateOp;
use crate::pop::memory::{StackAllocLifetimeStartOp, StackAllocationOp, StoreOp};
use crate::rewriter::PatternRewriter;
use crate::transforms::callees::declared_signature;
use crate::transforms::lifecycle_calls::plain_gap;
use crate::types::{ExportContext, import_ty_args, import_type};
use crate::value::Const;
use crate::variadic_list::{
    array_lit_ref_type, element_lit_ref_type, element_origin, list_array_type,
    list_constructor_args,
};

/// The display a constant is built as.
pub struct ListDisplay<'d> {
    /// The type of its elements.
    pub element: &'d Ty,
    pub elements: &'d [Const],
    /// The `__list_literal__` initializer called on them, and the
    /// compile-time arguments it is called at.
    pub initializer: &'d str,
    pub arguments: &'d [TyArg],
    /// Whether the initializer's collector owns its elements (`var *xs`).
    pub owned: bool,
}

/// Write `display` in place of `constant`, whose result takes the
/// initializer's, in a program whose module is `module`.
///
/// The ops made are given in order. The storage they spill to is never
/// ended: an elaborated body says nothing of when a call's temporaries die.
///
/// # Errors
///
/// When a type or a constant does not import, `module` names no
/// `VariadicList`, or `declarations` declares no callee.
pub fn construct_display(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    constant: ParamConstantOp,
    display: &ListDisplay<'_>,
    (module, declarations): (ModuleOp, &Declarations),
) -> Result<Vec<Ptr<Operation>>> {
    let site = constant.get_operation();
    let mut writer = DisplayWriter {
        rewriter,
        site,
        module: KgenModule::of(ctx, module)?,
        declarations,
        made: Vec::new(),
    };
    let ListDisplay {
        element,
        elements,
        initializer,
        arguments,
        owned,
    } = *display;
    let values = elements
        .iter()
        .map(|value| writer.constant(ctx, value, element))
        .collect::<Result<Vec<_>>>()?;
    let reference = element_lit_ref_type(element, owned);
    let references = values
        .into_iter()
        .map(|value| writer.spill(ctx, value, (element, &reference)))
        .collect::<Result<Vec<_>>>()?;
    let list = writer.list(ctx, references, element, owned)?;
    let none = writer.constant(ctx, &Const::None, &Ty::none())?;
    let marker = writer.call(
        ctx,
        (LangMethod::NoneFromNone.symbol(), &[]),
        vec![none],
        &Ty::none_type(),
    )?;
    // The initializer takes the keyword-only `__list_literal__` marker after
    // its collector, operand 0.
    let result = constant.get_result(ctx);
    let gap = CallAttr {
        receiver: OptionalType::Absent,
        spread: OptionalNumber::Some(0),
        param_args: Vec::new(),
    };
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
    module: KgenModule,
    declarations: &'d Declarations,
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

    fn constant(&mut self, ctx: &mut Context, value: &Const, ty: &Ty) -> Result<Value> {
        let ty = import_type(ctx, ty)?;
        let value = import_constant(ctx, value, ty)?;
        let constant = ParamConstantOp::new(ctx, value, ty).get_operation();
        Ok(self.define(ctx, constant))
    }

    /// Store `value`, of type `ty`, in storage of its own, and give the
    /// `reference` to it.
    fn spill(
        &mut self,
        ctx: &mut Context,
        value: Value,
        (ty, reference): (&Ty, &Ty),
    ) -> Result<Value> {
        let pointer = import_type(
            ctx,
            &Ty::kgen_pointer(ty.clone(), AddressSpaceSlot::GENERIC),
        )?;
        let reference = import_type(ctx, reference)?;
        let allocation = StackAllocationOp::new(ctx, pointer).get_operation();
        let address = self.define(ctx, allocation);
        let start = StackAllocLifetimeStartOp::new(ctx, vec![address]).get_operation();
        let store = StoreOp::new(ctx, value, address).get_operation();
        for op in [start, store] {
            self.rewriter.locate_at(ctx, self.site, op);
            self.insert(ctx, op);
        }
        let converted = pointer_conversion(ctx, address, reference);
        Ok(self.define(ctx, converted))
    }

    /// The `VariadicList` of the `element`s `references` address, which its
    /// `@implicit` constructor builds from the reference to their array.
    fn list(
        &mut self,
        ctx: &mut Context,
        references: Vec<Value>,
        element: &Ty,
        owned: bool,
    ) -> Result<Value> {
        let name = LangItem::VariadicList.linked();
        let Some(list) = self.module.lookup_struct(name) else {
            return input_err_noloc!("a list display's `{name}` is declared by nothing");
        };
        let list = list.param_decls(ctx, &ExportContext::default())?;
        let constructor = self
            .declarations
            .function(LangMethod::VariadicListInit.symbol())
            .map_or(&[][..], |declaration| declaration.param_decls.as_slice());
        let length = references.len();
        let array_ty = list_array_type(element, owned, length);
        let array = import_type(ctx, &array_ty)?;
        let array = ArrayCreateOp::new(ctx, references, array).get_operation();
        let array = self.define(ctx, array);
        let array = self.spill(ctx, array, (&array_ty, &array_lit_ref_type(&array_ty)))?;
        let list = variadic_list_type(&list, element.clone(), owned, owned, element_origin(owned));
        let arguments = list_constructor_args(constructor, element, owned, length);
        self.call(
            ctx,
            (LangMethod::VariadicListInit.symbol(), &arguments),
            vec![array],
            &list,
        )
    }

    /// The `result` of the call of `symbol` at `arguments` on `operands`.
    fn call(
        &mut self,
        ctx: &mut Context,
        (symbol, arguments): (&str, &[TyArg]),
        operands: Vec<Value>,
        result: &Ty,
    ) -> Result<Value> {
        let callee = self.callee(ctx, symbol, arguments)?;
        let result = import_type(ctx, result)?;
        let call = CallOp::new(ctx, callee, plain_gap(), operands, vec![result]).get_operation();
        Ok(self.define(ctx, call))
    }

    /// The callee attribute of a call of `symbol` at `arguments`.
    fn callee(&self, ctx: &Context, symbol: &str, arguments: &[TyArg]) -> Result<FuncSymbolAttr> {
        let Some(signature) = declared_signature(ctx, self.declarations, symbol)? else {
            return input_err_noloc!("a list display's callee `{symbol}` is declared by nothing");
        };
        Ok(FuncSymbolAttr {
            symbol: symbol.to_string(),
            arguments: import_ty_args(ctx, arguments)?,
            signature,
        })
    }
}
