//! Upstream KGEN's function ops (`KGENOps.td`).
//!
//! `kgen.generator` is a function body with its signature,
//! `kgen.extern_generator` a signature whose body is elsewhere, and
//! `kgen.func` a concrete body the elaborator leaves.
//!
//! A generator and an extern generator carry upstream's `funcTypeGenerator`
//! (the `!kgen.generator` over a `!kgen.func` the signature is outside the
//! body), `functionType` (the `builtin.function` the body's entry block has),
//! and `inlineLevel` (an `i32` holding upstream's `InlineLevel`). A
//! `kgen.func` carries no `functionType`: its `funcTypeGenerator` is a
//! `!kgen.generator` of no input parameters over the `!kgen.func` of its entry
//! block's form, as upstream's elaborator builds it ([`concrete_signature`]).
//! Pliron's symbol names are identifiers, so `sym_name` is a legalized one and
//! the symbol is the `mojito_symbol` string beside it.
//!
//! A generator and a `kgen.func` are upstream's `KGEN::FunctionLike`
//! ([`FunctionLikeInterface`]), whose verifier checks every control-flow
//! edge of its body ([`crate::hlcf::interfaces::verify_control_flow`]).

use std::cell::Ref;

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::{IntegerAttr, StringAttr, TypeAttr};
use pliron::builtin::op_interfaces::{
    IsolatedFromAboveInterface, NOpdsInterface, NRegionsInterface, NResultsInterface,
    OneRegionInterface, SingleBlockRegionInterface, SymbolOpInterface,
};
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::{FunctionType, IntegerType, Signedness};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{op_interface, op_interface_impl, pliron_op};
use pliron::identifier::Identifier;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::utils::apint::APInt;
use pliron::verify_err;

use mojito_checked::declaration::InlineLevel;

use mojito_types::origin::CallableEnvironment;
use mojito_types::types::TransferSet;

use super::declared_signature::verify_declaration;
use super::func::{FnEffects, FnMetadata, PayloadConvention};
use super::param::domain::spelled_type;
use super::pog::{PogList, VariadicKind};
use super::types::{FuncType, GeneratorType, ParamType, ParamTypeBody, PointerType};
use crate::lit::signature::FnOriginMetadata;
use crate::location::without_arguments;
use crate::mojito::slot::{ATTR_KEY_MOJITO_SLOTS, referent};
use crate::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_DECLARATION, ATTR_KEY_MOJITO_FN_DECL,
    ATTR_KEY_MOJITO_SYMBOL, BodyAttr, FnDeclAttr, PayloadErrorSlot,
};
use crate::type_facts::accessible_as;
use crate::types::dyn_cast;

pliron::dict_key!(
    /// The key of a generator's `!kgen.generator` signature.
    ATTR_KEY_FUNC_TYPE_GENERATOR,
    "funcTypeGenerator"
);
pliron::dict_key!(
    /// The key of a generator's `builtin.function`, its entry block's form.
    ATTR_KEY_FUNCTION_TYPE,
    "functionType"
);
pliron::dict_key!(
    /// The key of a generator's inline level.
    ATTR_KEY_INLINE_LEVEL,
    "inlineLevel"
);

/// Upstream's `KGEN::FunctionLike`: an op whose body is the root of an
/// HLCF control-flow tree, ended by its returns.
#[op_interface]
pub trait FunctionLikeInterface {
    /// The types the function returns.
    fn result_types(&self, ctx: &Context) -> Vec<TypeHandle>;

    /// Every control-flow edge of the body matches, as upstream's
    /// `FunctionLike` verifier checks through `verifyControlFlow`.
    fn verify(op: &dyn Op, ctx: &Context) -> Result<()>
    where
        Self: Sized,
    {
        crate::hlcf::interfaces::verify_control_flow(ctx, op.get_operation())
    }
}

/// `kgen.generator`: a function body, its entry block's arguments the
/// body's entry registers, ended by `hlcf.return`, `lit.error_return`,
/// or `hlcf.unreachable`.
#[pliron_op(
    name = "kgen.generator",
    format,
    interfaces = [
        OneRegionInterface,
        SingleBlockRegionInterface,
        SymbolOpInterface,
        IsolatedFromAboveInterface,
        NOpdsInterface<0>,
        NResultsInterface<0>
    ],
)]
pub struct GeneratorOp;

impl GeneratorOp {
    /// A generator named `name` with `signature`, whose one block takes
    /// `function_type`'s inputs.
    pub fn new(
        ctx: &mut Context,
        name: Identifier,
        signature: &Signature,
        function_type: TypeHandle,
    ) -> Self {
        let op = crate::hlcf::ops::new_op::<Self>(ctx, vec![], vec![], 1);
        op.set_symbol_name(ctx, name);
        signature.set(ctx, op.get_operation(), function_type);
        let inputs = function_inputs(ctx, function_type).unwrap_or_default();
        let block = BasicBlock::new(ctx, None, inputs);
        block.insert_at_front(op.get_region(ctx), ctx);
        op
    }

    /// The body's one block.
    pub fn body(&self, ctx: &Context) -> Ptr<BasicBlock> {
        self.get_body(ctx, 0)
    }
}

#[op_interface_impl]
impl FunctionLikeInterface for GeneratorOp {
    fn result_types(&self, ctx: &Context) -> Vec<TypeHandle> {
        function_type(ctx, self.get_operation())
            .and_then(|ty| dyn_cast::<FunctionType>(ctx, ty).map(|ty| ty.res_types()))
            .unwrap_or_default()
    }
}

impl Verify for GeneratorOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let inputs = verify_signature(self, ctx)?;
        let block = self.body(ctx);
        let arguments: Vec<TypeHandle> = block
            .deref(ctx)
            .arguments()
            .map(|argument| argument.get_type(ctx))
            .collect();
        if arguments != inputs {
            return verify_err!(
                self.loc(ctx),
                "a `kgen.generator`'s entry block takes its `functionType`'s inputs"
            );
        }
        let recorded = self.get_operation().deref(ctx);
        if !recorded.attributes.0.contains_key(&ATTR_KEY_MOJITO_BODY) {
            return verify_err!(
                self.loc(ctx),
                "a `kgen.generator` carries its `mojito_body`"
            );
        }
        verify_signed_body(ctx, *self, &arguments)
    }
}

/// `kgen.extern_generator`: a declared function whose body is elsewhere.
/// Its `functionType` is its signature's `!kgen.func` values.
#[pliron_op(
    name = "kgen.extern_generator",
    format,
    interfaces = [
        SymbolOpInterface,
        NRegionsInterface<0>,
        NOpdsInterface<0>,
        NResultsInterface<0>
    ],
)]
pub struct ExternGeneratorOp;

impl ExternGeneratorOp {
    /// A declaration named `name` with `signature`.
    pub fn new(ctx: &mut Context, name: Identifier, signature: &Signature) -> Result<Self> {
        let function_type = signature_func(ctx, signature.func_type_generator)?.values;
        let op = crate::hlcf::ops::new_op::<Self>(ctx, vec![], vec![], 0);
        op.set_symbol_name(ctx, name);
        signature.set(ctx, op.get_operation(), function_type);
        Ok(op)
    }
}

impl Verify for ExternGeneratorOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_signature(self, ctx)?;
        let signature = Signature::of(ctx, self.get_operation())?;
        let values = signature_func(ctx, signature.func_type_generator)?.values;
        if Some(values) != function_type(ctx, self.get_operation()) {
            return verify_err!(
                self.loc(ctx),
                "a `kgen.extern_generator`'s `functionType` is its signature's values"
            );
        }
        let Some(extra) = FnDeclAttr::of(ctx, self.get_operation()) else {
            return verify_err!(
                self.loc(ctx),
                "a `kgen.extern_generator` carries its `mojito_fn_decl`"
            );
        };
        verify_declaration(ctx, &self.loc(ctx), &signature, &extra)
    }
}

/// `kgen.func`: a concrete function body, which upstream's elaborator
/// leaves of a `kgen.generator`. Its entry block takes its
/// `funcTypeGenerator`'s values inputs, and it has no parameter list.
#[pliron_op(
    name = "kgen.func",
    format,
    interfaces = [
        OneRegionInterface,
        SingleBlockRegionInterface,
        SymbolOpInterface,
        IsolatedFromAboveInterface,
        NOpdsInterface<0>,
        NResultsInterface<0>
    ],
)]
pub struct FuncOp;

impl FuncOp {
    /// A concrete function named `name` with `signature`, whose
    /// `funcTypeGenerator` is a [`concrete_signature`]: its one block takes
    /// the signature's values inputs.
    pub fn new(ctx: &mut Context, name: Identifier, signature: &Signature) -> Result<Self> {
        let values = signature_func(ctx, signature.func_type_generator)?.values;
        let op = crate::hlcf::ops::new_op::<Self>(ctx, vec![], vec![], 1);
        op.set_symbol_name(ctx, name);
        signature.set_slots(ctx, op.get_operation());
        let inputs = function_inputs(ctx, values).unwrap_or_default();
        let block = BasicBlock::new(ctx, None, inputs);
        block.insert_at_front(op.get_region(ctx), ctx);
        Ok(op)
    }

    /// The body's one block.
    pub fn body(&self, ctx: &Context) -> Ptr<BasicBlock> {
        self.get_body(ctx, 0)
    }

    /// The generator type of the function's source declaration, which a call
    /// of it is typed by; `None` when it has none.
    pub fn declared(&self, ctx: &Context) -> Option<TypeHandle> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<TypeAttr>(&ATTR_KEY_MOJITO_DECLARATION)
            .map(|declared| declared.get_type(ctx))
    }

    /// Take no parameter at the ascending `positions`, which nothing in the
    /// body uses, and carry `declared` and `extra`, the source declaration
    /// without them.
    pub fn drop_parameters(
        &self,
        ctx: &Context,
        positions: &[usize],
        declared: TypeHandle,
        extra: FnDeclAttr,
    ) -> Result<()> {
        let block = self.body(ctx);
        for &position in positions.iter().rev() {
            BasicBlock::remove_argument(block, ctx, position);
        }
        let location = without_arguments(block.deref(ctx).loc().clone(), positions);
        block.deref_mut(ctx).set_loc(location);
        self.type_by_arguments(ctx, Some(declared))?;
        let attributes = &mut self.get_operation().deref_mut(ctx).attributes;
        attributes.set(ATTR_KEY_MOJITO_DECLARATION.clone(), TypeAttr::new(declared));
        attributes.set(ATTR_KEY_MOJITO_FN_DECL.clone(), extra);
        Ok(())
    }

    /// Type the function by its body's arguments as they now stand, a pass
    /// having retyped some, keeping its source declaration: its
    /// `funcTypeGenerator` is again the [`concrete_signature`] of its
    /// block's arguments.
    pub fn retype_arguments(&self, ctx: &Context) -> Result<()> {
        self.type_by_arguments(ctx, self.declared(ctx))
    }

    /// Set the function's `funcTypeGenerator` to the [`concrete_signature`]
    /// of its block's arguments under `declared`, its source declaration.
    fn type_by_arguments(self, ctx: &Context, declared: Option<TypeHandle>) -> Result<()> {
        let op = self.get_operation();
        let signature = Signature::of(ctx, op)?;
        let inputs = self
            .body(ctx)
            .deref(ctx)
            .arguments()
            .map(|argument| argument.get_type(ctx))
            .collect();
        let values = FunctionType::get(ctx, inputs, self.result_types(ctx)).into();
        let error_slot = op
            .deref(ctx)
            .attributes
            .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
            .is_some_and(|body| body.error_slot != PayloadErrorSlot::Absent);
        let name = signature.symbol.clone();
        Signature {
            func_type_generator: concrete_signature(ctx, &name, declared, values, error_slot)?,
            ..signature
        }
        .set_slots(ctx, op);
        Ok(())
    }
}

#[op_interface_impl]
impl FunctionLikeInterface for FuncOp {
    fn result_types(&self, ctx: &Context) -> Vec<TypeHandle> {
        body_function_type(ctx, self.get_operation())
            .and_then(|ty| dyn_cast::<FunctionType>(ctx, ty).map(|ty| ty.res_types()))
            .unwrap_or_default()
    }
}

/// Upstream's `FuncOp::verify`, over its `FuncTypeGeneratorType` slot.
impl Verify for FuncOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let operation = self.get_operation();
        let parent = operation.deref(ctx).get_parent_op(ctx);
        if !parent.is_some_and(|parent| Operation::is_op::<ModuleOp>(parent, ctx)) {
            return verify_err!(self.loc(ctx), "a `kgen.func` sits in a `builtin.module`");
        }
        let signature = Signature::of(ctx, operation)?;
        let generator = dyn_cast::<GeneratorType>(ctx, signature.func_type_generator);
        let concrete = generator.filter(|generator| {
            generator.inputs.is_empty()
                && generator.decls.is_empty()
                && generator.params.pogs.is_empty()
                && generator.params.body_constraints.is_empty()
        });
        let func = concrete.and_then(|generator| dyn_cast::<FuncType>(ctx, generator.body));
        let Some(func) = func else {
            return verify_err!(
                self.loc(ctx),
                "a `kgen.func`'s `funcTypeGenerator` is a `!kgen.generator` of no input parameters over a `!kgen.func`"
            );
        };
        let Some(inputs) = function_inputs(ctx, func.values) else {
            return verify_err!(
                self.loc(ctx),
                "a `kgen.func`'s signature values are a `builtin.function`"
            );
        };
        if func.metadata.conventions.len() != inputs.len() {
            return verify_err!(
                self.loc(ctx),
                "a `kgen.func`'s signature holds {} conventions for {} inputs",
                func.metadata.conventions.len(),
                inputs.len()
            );
        }
        let block = self.body(ctx);
        let arguments: Vec<TypeHandle> = block
            .deref(ctx)
            .arguments()
            .map(|argument| argument.get_type(ctx))
            .collect();
        if arguments.len() != inputs.len() {
            return verify_err!(
                self.loc(ctx),
                "'kgen.func' op function type expected {} arguments but region has {}",
                inputs.len(),
                arguments.len()
            );
        }
        if let Some((index, (argument, input))) = arguments
            .iter()
            .zip(&inputs)
            .enumerate()
            .find(|(_, (argument, input))| argument != input)
        {
            return verify_err!(
                self.loc(ctx),
                "'kgen.func' op argument #{index} type is {} but function type expected {}",
                argument.disp(ctx),
                input.disp(ctx)
            );
        }
        match (self.declared(ctx), FnDeclAttr::of(ctx, operation)) {
            (Some(declared), Some(extra)) => {
                let signature = Signature {
                    func_type_generator: declared,
                    ..signature
                };
                verify_declaration(ctx, &self.loc(ctx), &signature, &extra)
            }
            (None, None) => Ok(()),
            _ => verify_err!(
                self.loc(ctx),
                "a `kgen.func` carries its `mojito_declaration` with its `mojito_fn_decl`"
            ),
        }
    }
}

/// What a generator, an extern generator, and a `kgen.func` carry: the symbol,
/// the `!kgen.generator` signature, and the inline level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    pub symbol: String,
    pub func_type_generator: TypeHandle,
    pub inline: InlineLevel,
}

impl Signature {
    /// The signature `op` carries, refused by name when a slot is missing.
    pub fn of(ctx: &Context, op: Ptr<Operation>) -> Result<Self> {
        let op = op.deref(ctx);
        let Some(symbol) = op.attributes.get::<StringAttr>(&ATTR_KEY_MOJITO_SYMBOL) else {
            return verify_err!(op.loc(), "a generator carries its symbol");
        };
        let Some(func_type_generator) =
            op.attributes.get::<TypeAttr>(&ATTR_KEY_FUNC_TYPE_GENERATOR)
        else {
            return verify_err!(op.loc(), "a generator carries its `funcTypeGenerator`");
        };
        let level = op
            .attributes
            .get::<IntegerAttr>(&ATTR_KEY_INLINE_LEVEL)
            .map(|level| level.value().to_u64());
        let Some(inline) = level.and_then(inline_level) else {
            return verify_err!(op.loc(), "a generator carries an `inlineLevel` of 0 to 4");
        };
        Ok(Self {
            symbol: symbol.as_str().to_string(),
            func_type_generator: func_type_generator.get_type(ctx),
            inline,
        })
    }

    /// Set the slots of `op` to the signature, with `function_type`.
    pub(crate) fn set(&self, ctx: &Context, op: Ptr<Operation>, function_type: TypeHandle) {
        self.set_slots(ctx, op);
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_FUNCTION_TYPE.clone(), TypeAttr::new(function_type));
    }

    /// Set the slots every function op shares to the signature: the symbol,
    /// `funcTypeGenerator`, and `inlineLevel`.
    pub(crate) fn set_slots(&self, ctx: &Context, op: Ptr<Operation>) {
        let level = IntegerAttr::new(
            IntegerType::get(ctx, 32, Signedness::Signless),
            APInt::from_u64(
                inline_ordinal(self.inline),
                std::num::NonZero::new(32).expect("32 is no zero"),
            ),
        );
        let attributes = &mut op.deref_mut(ctx).attributes;
        attributes.set(
            ATTR_KEY_MOJITO_SYMBOL.clone(),
            StringAttr::new(self.symbol.clone()),
        );
        attributes.set(
            ATTR_KEY_FUNC_TYPE_GENERATOR.clone(),
            TypeAttr::new(self.func_type_generator),
        );
        attributes.set(ATTR_KEY_INLINE_LEVEL.clone(), level);
    }
}

/// The `builtin.function` a generator's `functionType` holds.
pub fn function_type(ctx: &Context, op: Ptr<Operation>) -> Option<TypeHandle> {
    op.deref(ctx)
        .attributes
        .get::<TypeAttr>(&ATTR_KEY_FUNCTION_TYPE)
        .map(|attr| attr.get_type(ctx))
}

/// The `builtin.function` a function op's body takes and returns: a
/// generator's `functionType`, or a `kgen.func`'s signature values.
pub fn body_function_type(ctx: &Context, op: Ptr<Operation>) -> Option<TypeHandle> {
    if !Operation::is_op::<FuncOp>(op, ctx) {
        return function_type(ctx, op);
    }
    let signature = Signature::of(ctx, op).ok()?;
    signature_func(ctx, signature.func_type_generator)
        .ok()
        .map(|func| func.values)
}

/// Whether the function op `op` returns a reference to the result its body
/// type names (the signature's `refresult` effect).
pub fn returns_reference(ctx: &Context, op: Ptr<Operation>) -> bool {
    Signature::of(ctx, op)
        .and_then(|signature| signature_func(ctx, signature.func_type_generator))
        .is_ok_and(|func| func.metadata.effects.refresult)
}

/// The `funcTypeGenerator` of the `kgen.func` `name` whose entry block's
/// form is `values`, as upstream's elaborator builds an instance's.
///
/// It is `FuncType::get(values, conventions, effects)` under a generator of
/// no input parameters, its argument list and origin metadata empty. The
/// conventions and effects are those of the `!kgen.generator` `declared`,
/// the body's declaration, or none for an undeclared body. A body holding
/// its own error slot drops its declaration's `byref_error` input, which
/// upstream's caller passes (R3148). A declaration whose remaining
/// conventions do not number `values`' inputs is refused by name.
pub fn concrete_signature(
    ctx: &Context,
    name: &str,
    declared: Option<TypeHandle>,
    values: TypeHandle,
    error_slot: bool,
) -> Result<TypeHandle> {
    let (mut conventions, effects) = match declared {
        Some(declared) => {
            let func = signature_func(ctx, declared)?;
            (
                func.metadata.conventions.clone(),
                func.metadata.effects.clone(),
            )
        }
        None => (
            Vec::new(),
            FnEffects {
                throws: false,
                refresult: false,
            },
        ),
    };
    if error_slot {
        let Some(at) = conventions
            .iter()
            .position(|convention| *convention == PayloadConvention::ByrefError)
        else {
            return verify_err!(
                Location::Unknown,
                "`{name}` holds an error slot, but its declaration has no `byref_error` input"
            );
        };
        conventions.remove(at);
    }
    let inputs = function_inputs(ctx, values).unwrap_or_default().len();
    if conventions.len() != inputs {
        return verify_err!(
            Location::Unknown,
            "`{name}` binds {inputs} entry registers, where its declaration less `__error__` has {} inputs",
            conventions.len()
        );
    }
    let origins = FnOriginMetadata::import(
        ctx,
        &CallableEnvironment::default(),
        &[],
        None,
        &TransferSet::default(),
    )?;
    let metadata = FnMetadata {
        conventions,
        effects,
        origins,
    };
    let empty = || PogList {
        pogs: Vec::new(),
        body_constraints: Vec::new(),
    };
    let func = FuncType::get(ctx, values, metadata, empty()).into();
    Ok(GeneratorType::get(ctx, Vec::new(), func, empty(), Vec::new()).into())
}

/// The `!kgen.func` body of the `!kgen.generator` `signature`.
pub fn signature_func(ctx: &Context, signature: TypeHandle) -> Result<Ref<'_, FuncType>> {
    let func = dyn_cast::<GeneratorType>(ctx, signature)
        .and_then(|generator| dyn_cast::<FuncType>(ctx, generator.body));
    func.map_or_else(
        || {
            verify_err!(
                Location::Unknown,
                "a `funcTypeGenerator` is a `!kgen.generator` over a `!kgen.func`"
            )
        },
        Ok,
    )
}

/// The inputs of the `builtin.function` `ty`.
fn function_inputs(ctx: &Context, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
    dyn_cast::<FunctionType>(ctx, ty).map(|ty| ty.arg_types())
}

/// Check the slots a generator and an extern generator share, and return
/// the inputs of its `functionType`.
fn verify_signature(op: &dyn Op, ctx: &Context) -> Result<Vec<TypeHandle>> {
    let operation = op.get_operation();
    let parent = operation.deref(ctx).get_parent_op(ctx);
    if !parent.is_some_and(|parent| Operation::is_op::<ModuleOp>(parent, ctx)) {
        return verify_err!(op.loc(ctx), "a generator sits in a `builtin.module`");
    }
    let signature = Signature::of(ctx, operation)?;
    signature_func(ctx, signature.func_type_generator)?;
    let Some(inputs) = function_type(ctx, operation).and_then(|ty| function_inputs(ctx, ty)) else {
        return verify_err!(
            op.loc(ctx),
            "a generator's `functionType` is a `builtin.function`"
        );
    };
    Ok(inputs)
}

/// Check that the body of `generator`, whose entry block takes `arguments`,
/// has the type its `funcTypeGenerator` signs, as upstream's
/// `FunctionLike` verifier compares an entry block with its function type.
///
/// The body takes no `byref_error` input, whose slot it holds itself
/// ([`BodyAttr::error_slot`]). An argument is the value its input signs or
/// the address of one: the slot of a body keeping its slots, or, lowered,
/// the pointer a by-address convention passes. A receiver and a collector
/// have the type the entry gives them, which their inputs do not spell. A
/// body no source declares, the module initializer's, takes nothing and
/// never raises.
fn verify_signed_body(
    ctx: &Context,
    generator: GeneratorOp,
    arguments: &[TypeHandle],
) -> Result<()> {
    let operation = generator.get_operation();
    let signature = Signature::of(ctx, operation)?;
    let func = signature_func(ctx, signature.func_type_generator)?;
    let signed: Vec<_> = function_inputs(ctx, func.values)
        .unwrap_or_default()
        .into_iter()
        .zip(&func.metadata.conventions)
        .enumerate()
        .filter(|(_, (_, convention))| **convention != PayloadConvention::ByrefError)
        .map(|(index, (input, _))| (input, func.args.pogs.get(index)))
        .collect();
    if arguments.len() != signed.len() {
        return verify_err!(
            generator.loc(ctx),
            "'kgen.generator' op `funcTypeGenerator` expected {} arguments but region has {}",
            signed.len(),
            arguments.len()
        );
    }
    let results = |function| dyn_cast::<FunctionType>(ctx, function).map(|ty| ty.res_types());
    if results(func.values) != function_type(ctx, operation).and_then(results) {
        return verify_err!(
            generator.loc(ctx),
            "a `kgen.generator`'s `functionType` returns what its `funcTypeGenerator` signs"
        );
    }
    if let Some(extra) = FnDeclAttr::of(ctx, operation) {
        verify_declaration(ctx, &generator.loc(ctx), &signature, &extra)?;
    } else if func.metadata.effects.throws || !signed.is_empty() {
        return verify_err!(
            generator.loc(ctx),
            "a `kgen.generator` carrying no `mojito_fn_decl` takes no argument and raises nothing"
        );
    }
    let keeps_slots = operation
        .deref(ctx)
        .attributes
        .0
        .contains_key(&ATTR_KEY_MOJITO_SLOTS);
    for (index, (&argument, (input, pog))) in arguments.iter().zip(signed).enumerate() {
        if pog.is_some_and(|pog| pog.variadic != VariadicKind::NotVararg) {
            continue;
        }
        let signed = referent(ctx, input).unwrap_or(input);
        if dyn_cast::<ParamType>(ctx, signed)
            .is_some_and(|parameter| matches!(parameter.0, ParamTypeBody::SelfType))
        {
            continue;
        }
        let held = if keeps_slots {
            referent(ctx, argument).unwrap_or(argument)
        } else {
            argument
        };
        let addressed = referent(ctx, held)
            .or_else(|| dyn_cast::<PointerType>(ctx, held).map(|pointer| pointer.element));
        if ![Some(held), addressed]
            .into_iter()
            .flatten()
            .any(|held| accessible_as(ctx, held, signed) || accessible_as(ctx, held, input))
        {
            return verify_err!(
                generator.loc(ctx),
                "'kgen.generator' op argument #{index} type is {} but `funcTypeGenerator` expected {}",
                spelled_type(ctx, held),
                spelled_type(ctx, input)
            );
        }
    }
    Ok(())
}

/// Upstream's `InlineLevel` number of `level`.
const fn inline_ordinal(level: InlineLevel) -> u64 {
    match level {
        InlineLevel::Automatic => 0,
        InlineLevel::Always => 1,
        InlineLevel::NoDebug => 2,
        InlineLevel::Builtin => 3,
        InlineLevel::Never => 4,
    }
}

/// The level upstream numbers `ordinal`.
const fn inline_level(ordinal: u64) -> Option<InlineLevel> {
    Some(match ordinal {
        0 => InlineLevel::Automatic,
        1 => InlineLevel::Always,
        2 => InlineLevel::NoDebug,
        3 => InlineLevel::Builtin,
        4 => InlineLevel::Never,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hlcf::ReturnOp;
    use crate::kgen::func::{import_func, import_generator};
    use crate::kgen::module::declare_function;
    use crate::kgen::types::NoneType;
    use crate::mojito::OptionalName;
    use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
    use pliron::irbuild::equivalence::{IGNORE_LOC_NAMES, operation_hash};
    use pliron::irfmt::parsers::spaced;
    use pliron::linked_list::ContainsLinkedList;
    use pliron::operation::verify_operation;
    use pliron::parsable::parse_from_str;
    use pliron::printable::Printable;

    use mojito_types::types::{FuncTy, Ty};

    fn signature(ctx: &Context, params: Vec<Ty>) -> Signature {
        let count = params.len();
        let func = FuncTy {
            environment: mojito_types::origin::CallableEnvironment::default(),
            params,
            names: vec!["x".into(); count],
            ret: Ty::int(),
            required: vec![true; count],
            variadic: None,
            variadic_convention: None,
            kw_variadic: None,
            positional_only: None,
            keyword_only: None,
            raises: false,
            error: None,
            conventions: vec![None; count],
            ref_params: vec![None; count],
            ref_return: None,
            transfers: mojito_types::types::TransferSet::default(),
            defaults: None,
        };
        Signature {
            symbol: "Foo.bar$ov".into(),
            func_type_generator: import_generator(ctx, &[], import_func(ctx, &func).unwrap())
                .unwrap(),
            inline: InlineLevel::Never,
        }
    }

    /// A module holding one generator `(x: Int) -> Int` returning `x`, and
    /// the generator.
    fn one_generator(ctx: &mut Context) -> (ModuleOp, GeneratorOp) {
        crate::register(ctx).unwrap();
        let int = crate::types::import_type(ctx, &Ty::int()).unwrap();
        let module = ModuleOp::new(ctx, Identifier::try_from("main").unwrap());
        let signature = signature(ctx, vec![Ty::int()]);
        let function_type = FunctionType::get(ctx, vec![int], vec![int]).into();
        let generator = GeneratorOp::new(
            ctx,
            Identifier::try_from("Foo_bar_ov").unwrap(),
            &signature,
            function_type,
        );
        let declared = FnDeclAttr {
            method: false,
            synthesized: false,
            enclosing: OptionalName::Absent,
            region_binders: import_generator(ctx, &[], NoneType::get(ctx).into()).unwrap(),
        };
        let recorded = BodyAttr {
            error_slot: PayloadErrorSlot::Absent,
            removed_params: Vec::new(),
            callee_removed_params: Vec::new(),
            removed_args: Vec::new(),
            callee_removed_args: Vec::new(),
        };
        {
            let attributes = &mut generator.get_operation().deref_mut(ctx).attributes;
            attributes.set(ATTR_KEY_MOJITO_FN_DECL.clone(), declared);
            attributes.set(ATTR_KEY_MOJITO_BODY.clone(), recorded);
        }
        let argument = generator.body(ctx).deref(ctx).get_argument(0);
        ReturnOp::new(ctx, Some(argument))
            .get_operation()
            .insert_at_back(generator.body(ctx), ctx);
        generator
            .get_operation()
            .insert_at_back(module.get_body(ctx, 0), ctx);
        (module, generator)
    }

    /// A module holding one `kgen.func` `(x: Int) -> Int` returning `x`,
    /// elaborated from `Foo.bar$ov`, and the function.
    fn one_func(ctx: &mut Context) -> (ModuleOp, FuncOp) {
        crate::register(ctx).unwrap();
        let int = crate::types::import_type(ctx, &Ty::int()).unwrap();
        let module = ModuleOp::new(ctx, Identifier::try_from("main").unwrap());
        let declared = signature(ctx, vec![Ty::int()]);
        let values = FunctionType::get(ctx, vec![int], vec![int]).into();
        let concrete = Signature {
            func_type_generator: concrete_signature(
                ctx,
                "Foo.bar$ov",
                Some(declared.func_type_generator),
                values,
                false,
            )
            .unwrap(),
            ..declared
        };
        let func =
            FuncOp::new(ctx, Identifier::try_from("Foo_bar_ov").unwrap(), &concrete).unwrap();
        let argument = func.body(ctx).deref(ctx).get_argument(0);
        ReturnOp::new(ctx, Some(argument))
            .get_operation()
            .insert_at_back(func.body(ctx), ctx);
        func.get_operation()
            .insert_at_back(module.get_body(ctx, 0), ctx);
        (module, func)
    }

    fn set_signature(ctx: &Context, func: FuncOp, signature: TypeHandle) {
        func.get_operation().deref_mut(ctx).attributes.set(
            ATTR_KEY_FUNC_TYPE_GENERATOR.clone(),
            TypeAttr::new(signature),
        );
    }

    fn message(ctx: &Context, op: Ptr<Operation>) -> String {
        verify_operation(op, ctx).unwrap_err().err.to_string()
    }

    #[test]
    fn a_generator_verifies_prints_and_parses() {
        let mut ctx = Context::new();
        let (module, generator) = one_generator(&mut ctx);
        verify_operation(module.get_operation(), &ctx).unwrap();
        assert_eq!(
            Signature::of(&ctx, generator.get_operation()).unwrap(),
            signature(&ctx, vec![Ty::int()])
        );
        let printed = module.get_operation().disp(&ctx).to_string();
        let mut other = Context::new();
        crate::register(&mut other).unwrap();
        let parsed =
            parse_from_str(spaced(Operation::top_level_parser()), &mut other, &printed).unwrap();
        verify_operation(parsed, &other).unwrap();
        assert_eq!(
            operation_hash(&other, parsed, &IGNORE_LOC_NAMES),
            operation_hash(&ctx, module.get_operation(), &IGNORE_LOC_NAMES)
        );
    }

    #[test]
    fn a_generator_block_disagreeing_with_its_function_type_is_refused() {
        let mut ctx = Context::new();
        let (module, generator) = one_generator(&mut ctx);
        let none = crate::types::import_type(&ctx, &Ty::none_type()).unwrap();
        let int = crate::types::import_type(&ctx, &Ty::int()).unwrap();
        let function_type = FunctionType::get(&ctx, vec![none], vec![int]).into();
        generator
            .get_operation()
            .deref_mut(&ctx)
            .attributes
            .set(ATTR_KEY_FUNCTION_TYPE.clone(), TypeAttr::new(function_type));
        assert!(
            message(&ctx, module.get_operation()).contains("entry block takes"),
            "{}",
            message(&ctx, module.get_operation())
        );
    }

    #[test]
    fn a_generator_with_two_blocks_is_refused() {
        let mut ctx = Context::new();
        let (module, generator) = one_generator(&mut ctx);
        let block = BasicBlock::new(&mut ctx, None, Vec::new());
        block.insert_at_back(generator.get_region(&ctx), &ctx);
        assert!(verify_operation(module.get_operation(), &ctx).is_err());
    }

    #[test]
    fn a_generator_without_a_signature_or_a_level_is_refused() {
        let mut ctx = Context::new();
        let (module, generator) = one_generator(&mut ctx);
        generator
            .get_operation()
            .deref_mut(&ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_INLINE_LEVEL);
        assert!(message(&ctx, module.get_operation()).contains("inlineLevel"));
        let mut ctx = Context::new();
        let (module, generator) = one_generator(&mut ctx);
        generator
            .get_operation()
            .deref_mut(&ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_FUNC_TYPE_GENERATOR);
        assert!(message(&ctx, module.get_operation()).contains("funcTypeGenerator"));
    }

    #[test]
    fn a_generator_outside_a_module_is_refused() {
        let mut ctx = Context::new();
        let (_, generator) = one_generator(&mut ctx);
        generator.get_operation().unlink(&ctx);
        assert!(message(&ctx, generator.get_operation()).contains("`builtin.module`"));
    }

    #[test]
    fn an_extern_generator_takes_its_signature_values() {
        let mut ctx = Context::new();
        let (module, generator) = one_generator(&mut ctx);
        let signature = signature(&ctx, Vec::new());
        let extra = FnDeclAttr::of(&ctx, generator.get_operation()).unwrap();
        let name = Identifier::try_from("g").unwrap();
        let op = declare_function(&mut ctx, name, &signature, extra).unwrap();
        op.insert_at_back(module.get_body(&ctx, 0), &ctx);
        verify_operation(module.get_operation(), &ctx).unwrap();
        let int = crate::types::import_type(&ctx, &Ty::int()).unwrap();
        let function_type = FunctionType::get(&ctx, vec![int], vec![int]).into();
        op.deref_mut(&ctx)
            .attributes
            .set(ATTR_KEY_FUNCTION_TYPE.clone(), TypeAttr::new(function_type));
        assert!(message(&ctx, module.get_operation()).contains("signature's values"));
    }

    #[test]
    fn returns_are_checked() {
        let mut ctx = Context::new();
        let (module, generator) = one_generator(&mut ctx);
        let block = generator.body(&ctx);
        let argument = block.deref(&ctx).get_argument(0);
        let ret = block.deref(&ctx).iter(&ctx).next().unwrap();
        ret.unlink(&ctx);
        let two =
            crate::hlcf::ops::new_op::<ReturnOp>(&mut ctx, vec![], vec![argument, argument], 0);
        two.get_operation().insert_at_back(block, &ctx);
        assert!(message(&ctx, module.get_operation()).contains("at most one value"));
        let mut ctx = Context::new();
        crate::register(&mut ctx).unwrap();
        let module = ModuleOp::new(&mut ctx, Identifier::try_from("main").unwrap());
        let ret = ReturnOp::new(&mut ctx, None);
        ret.get_operation()
            .insert_at_back(module.get_body(&ctx, 0), &ctx);
        assert!(
            message(&ctx, module.get_operation()).contains("but got `builtin.module`"),
            "{}",
            message(&ctx, module.get_operation())
        );
    }

    /// The op `kgen.func` and the `!kgen.func` type its signature holds
    /// share a name, and both print and parse.
    #[test]
    fn a_func_verifies_prints_and_parses() {
        let mut ctx = Context::new();
        let (module, func) = one_func(&mut ctx);
        verify_operation(module.get_operation(), &ctx).unwrap();
        assert_eq!(
            Signature::of(&ctx, func.get_operation()).unwrap().symbol,
            "Foo.bar$ov"
        );
        assert_eq!(func.result_types(&ctx).len(), 1);
        let printed = module.get_operation().disp(&ctx).to_string();
        assert!(printed.contains("kgen.func <"), "{printed}");
        let mut other = Context::new();
        crate::register(&mut other).unwrap();
        let parsed =
            parse_from_str(spaced(Operation::top_level_parser()), &mut other, &printed).unwrap();
        verify_operation(parsed, &other).unwrap();
        assert_eq!(
            operation_hash(&other, parsed, &IGNORE_LOC_NAMES),
            operation_hash(&ctx, module.get_operation(), &IGNORE_LOC_NAMES)
        );
    }

    #[test]
    fn a_func_block_disagreeing_with_its_signature_is_refused() {
        let mut ctx = Context::new();
        let (module, func) = one_func(&mut ctx);
        let int = crate::types::import_type(&ctx, &Ty::int()).unwrap();
        let none = crate::types::import_type(&ctx, &Ty::none_type()).unwrap();
        let declared = signature(&ctx, vec![Ty::int(), Ty::int()]).func_type_generator;
        let two = FunctionType::get(&ctx, vec![int, int], vec![int]).into();
        let wider = concrete_signature(&ctx, "f", Some(declared), two, false).unwrap();
        set_signature(&ctx, func, wider);
        assert!(
            message(&ctx, module.get_operation())
                .contains("function type expected 2 arguments but region has 1"),
            "{}",
            message(&ctx, module.get_operation())
        );
        let declared = signature(&ctx, vec![Ty::none_type()]).func_type_generator;
        let other = FunctionType::get(&ctx, vec![none], vec![int]).into();
        let retyped = concrete_signature(&ctx, "f", Some(declared), other, false).unwrap();
        set_signature(&ctx, func, retyped);
        assert!(
            message(&ctx, module.get_operation()).contains("argument #0 type is"),
            "{}",
            message(&ctx, module.get_operation())
        );
    }

    /// A `kgen.func` has no input parameters: a source signature is no
    /// concrete one.
    #[test]
    fn a_func_with_a_parameter_list_is_refused() {
        let mut ctx = Context::new();
        let (module, func) = one_func(&mut ctx);
        let int = crate::types::import_type(&ctx, &Ty::int()).unwrap();
        let current = Signature::of(&ctx, func.get_operation()).unwrap();
        let mut generator = current
            .func_type_generator
            .deref(&ctx)
            .downcast_ref::<GeneratorType>()
            .cloned()
            .unwrap();
        generator.inputs.push(int);
        let generic = GeneratorType::get(
            &ctx,
            generator.inputs,
            generator.body,
            generator.params,
            generator.decls,
        )
        .into();
        set_signature(&ctx, func, generic);
        assert!(
            message(&ctx, module.get_operation()).contains("of no input parameters"),
            "{}",
            message(&ctx, module.get_operation())
        );
    }

    #[test]
    fn a_func_with_two_blocks_is_refused() {
        let mut ctx = Context::new();
        let (module, func) = one_func(&mut ctx);
        let block = BasicBlock::new(&mut ctx, None, Vec::new());
        block.insert_at_back(func.get_region(&ctx), &ctx);
        assert!(verify_operation(module.get_operation(), &ctx).is_err());
    }

    #[test]
    fn a_func_without_a_signature_or_a_level_is_refused() {
        let mut ctx = Context::new();
        let (module, func) = one_func(&mut ctx);
        func.get_operation()
            .deref_mut(&ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_INLINE_LEVEL);
        assert!(message(&ctx, module.get_operation()).contains("inlineLevel"));
        let mut ctx = Context::new();
        let (module, func) = one_func(&mut ctx);
        func.get_operation()
            .deref_mut(&ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_FUNC_TYPE_GENERATOR);
        assert!(message(&ctx, module.get_operation()).contains("funcTypeGenerator"));
    }

    #[test]
    fn a_func_outside_a_module_is_refused() {
        let mut ctx = Context::new();
        let (_, func) = one_func(&mut ctx);
        func.get_operation().unlink(&ctx);
        assert!(message(&ctx, func.get_operation()).contains("`builtin.module`"));
    }

    #[test]
    fn a_return_beneath_a_func_verifies() {
        let mut ctx = Context::new();
        let (module, func) = one_func(&mut ctx);
        let block = func.body(&ctx);
        let ret = block.deref(&ctx).iter(&ctx).next().unwrap();
        assert!(Operation::is_op::<ReturnOp>(ret, &ctx));
        verify_operation(module.get_operation(), &ctx).unwrap();
        ret.unlink(&ctx);
        let stray = ReturnOp::new(&mut ctx, None);
        stray.get_operation().insert_at_back(block, &ctx);
        assert!(verify_operation(module.get_operation(), &ctx).is_err());
    }

    /// A body holding its own error slot drops its declaration's
    /// `byref_error` input; one whose declaration has none is refused.
    #[test]
    fn a_concrete_signature_drops_the_error_input() {
        let mut ctx = Context::new();
        crate::register(&mut ctx).unwrap();
        let int = crate::types::import_type(&ctx, &Ty::int()).unwrap();
        let values = FunctionType::get(&ctx, vec![int], vec![int]).into();
        let mut raising = signature(&ctx, vec![Ty::int()]);
        let func = mojito_types::types::FuncTy {
            raises: true,
            error: Some(Ty::int()),
            ..export_func_ty(&ctx, raising.func_type_generator)
        };
        raising.func_type_generator =
            import_generator(&ctx, &[], import_func(&ctx, &func).unwrap()).unwrap();
        let concrete =
            concrete_signature(&ctx, "f", Some(raising.func_type_generator), values, true).unwrap();
        let concrete = signature_func(&ctx, concrete).unwrap();
        assert_eq!(concrete.metadata.conventions.len(), 1);
        assert!(concrete.metadata.effects.throws);
        let plain = signature(&ctx, vec![Ty::int()]).func_type_generator;
        let error = concrete_signature(&ctx, "f", Some(plain), values, true).unwrap_err();
        assert!(error.err.to_string().contains("no `byref_error` input"));
    }

    fn export_func_ty(ctx: &Context, generator: TypeHandle) -> mojito_types::types::FuncTy {
        let func = signature_func(ctx, generator).unwrap();
        crate::kgen::func::export_func(ctx, &crate::types::ExportContext::default(), &func).unwrap()
    }
}
