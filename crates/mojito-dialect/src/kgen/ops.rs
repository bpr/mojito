//! Upstream KGEN's generator ops (`KGENOps.td`): `kgen.generator`, a
//! function body with its signature, and `kgen.extern_generator`, a
//! signature whose body is elsewhere.
//!
//! Both carry upstream's `funcTypeGenerator` (the `!kgen.generator` over a
//! `!kgen.func` the signature is outside the body), `functionType` (the
//! `builtin.function` the body's entry block has), and `inlineLevel` (an
//! `i32` holding upstream's `InlineLevel`). Pliron's symbol names are
//! identifiers, so `sym_name` is a legalised one and the MIR symbol is the
//! `mojito_symbol` string beside it.
//!
//! A generator is upstream's `KGEN::FunctionLike`
//! ([`FunctionLikeInterface`]), whose verifier checks every control-flow
//! edge of its body ([`crate::hlcf::interfaces::verify_control_flow`]).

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
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::utils::apint::APInt;
use pliron::verify_err;

use mojito_checked::declaration::InlineLevel;

use super::types::{FuncType, GeneratorType};
use crate::mojito::ATTR_KEY_MOJITO_SYMBOL;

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
        let op = Operation::new_op::<Self>(ctx, vec![], vec![], vec![], 1);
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
            .and_then(|ty| {
                ty.deref(ctx)
                    .downcast_ref::<FunctionType>()
                    .map(FunctionType::res_types)
            })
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
        Ok(())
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
        let op = Operation::new_op::<Self>(ctx, vec![], vec![], vec![], 0);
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
        Ok(())
    }
}

/// What a generator and an extern generator both carry: the MIR symbol,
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
            return verify_err!(op.loc(), "a generator carries its MIR symbol");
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
        attributes.set(ATTR_KEY_FUNCTION_TYPE.clone(), TypeAttr::new(function_type));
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

/// The `!kgen.func` body of the `!kgen.generator` `signature`.
pub fn signature_func(ctx: &Context, signature: TypeHandle) -> Result<FuncType> {
    let body = signature
        .deref(ctx)
        .downcast_ref::<GeneratorType>()
        .map(|generator| generator.body);
    let func = body.and_then(|body| body.deref(ctx).downcast_ref::<FuncType>().cloned());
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
    ty.deref(ctx)
        .downcast_ref::<FunctionType>()
        .map(FunctionType::arg_types)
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
            kw_variadic: None,
            positional_only: None,
            keyword_only: None,
            raises: false,
            error: None,
            conventions: vec![None; count],
            ref_params: vec![None; count],
            ref_return: None,
            transfers: mojito_types::types::TransferSet::default(),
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
        let argument = generator.body(ctx).deref(ctx).get_argument(0);
        ReturnOp::new(ctx, Some(argument))
            .get_operation()
            .insert_at_back(generator.body(ctx), ctx);
        generator
            .get_operation()
            .insert_at_back(module.get_body(ctx, 0), ctx);
        (module, generator)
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
        let function_type = FunctionType::get(&ctx, vec![none], vec![none]).into();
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
        let (module, _) = one_generator(&mut ctx);
        let signature = signature(&ctx, Vec::new());
        let op = ExternGeneratorOp::new(&mut ctx, Identifier::try_from("g").unwrap(), &signature)
            .unwrap();
        op.get_operation()
            .insert_at_back(module.get_body(&ctx, 0), &ctx);
        verify_operation(module.get_operation(), &ctx).unwrap();
        let int = crate::types::import_type(&ctx, &Ty::int()).unwrap();
        let function_type = FunctionType::get(&ctx, vec![int], vec![int]).into();
        op.get_operation()
            .deref_mut(&ctx)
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
            Operation::new_op::<ReturnOp>(&mut ctx, vec![], vec![argument, argument], vec![], 0);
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
}
