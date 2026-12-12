//! A MIR program into a `builtin.module` of the dialects' ops.
//!
//! Each body is a `kgen.generator`, in `functions` order, whose one block's
//! arguments are the body's entry registers, given the names `r<N>` (MLIR's
//! result names, which `IGNORE_LOC_NAMES` ignores, as it ignores
//! locations). A declaration rides on its body's generator; one without a
//! body is a `kgen.extern_generator` ([`crate::kgen::decl`]). An imported
//! package crosses by reference: the module names it
//! ([`LinkDependenciesAttr`]), and export reattaches it.
//!
//! The registry ([`crate::inventory`]) refuses, by name, every form no op
//! holds yet, and import refuses every shape export would not give back.

use std::collections::{BTreeSet, HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::types::FunctionType;
use pliron::context::{Context, Ptr};
use pliron::identifier::{Identifier, Legaliser};
use pliron::input_err_noloc;
use pliron::location::Location;
use pliron::op::Op;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_checked::declaration::{FunctionDeclaration, InlineLevel};
use mojito_mir::mir::{ErrorSlot, MirFunction, MirProgram, MirTerm, Reg};
use mojito_types::origin::CallableEnvironment;
use mojito_types::types::{FuncTy, TransferSet, Ty};

use crate::hlcf::ReturnOp;
use crate::inventory::{instruction_refusal, terminator_refusal};
use crate::kgen::decl::import_declaration;
use crate::kgen::func::{import_func, import_generator};
use crate::kgen::module::{ATTR_KEY_DEPENDENCIES, LinkDependenciesAttr};
use crate::kgen::ops::{ExternGeneratorOp, GeneratorOp, Signature};
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::location::{Locate, arguments_location, span_location};
use crate::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_FN_DECL, BodyAttr, CalleeArgs, CalleeParams, Orphan,
    PayloadParamId,
};
use crate::types::import_type;

/// The symbol of a program's module.
pub const MODULE_NAME: &str = "main";

/// The package a program imports: the bundled library's root module,
/// the only package a compiled program links.
pub const STD_PACKAGE: &str = "std";

/// The module standing for `program` in `ctx`, its locations placed by
/// `locate`. A form no op holds yet, and a shape export would not give
/// back, are refused by name.
pub fn import_program(
    ctx: &mut Context,
    program: &MirProgram,
    locate: Locate<'_>,
) -> Result<ModuleOp> {
    if let Some(finding) = program.invariant_errors.first() {
        return input_err_noloc!("a program with an invariant error does not cross: {finding}");
    }
    let declarations = &program.declarations;
    if let Some(declaration) = declarations.structs.first() {
        return input_err_noloc!(
            "struct declaration `{}` has no dialect op until R3077",
            declaration.name
        );
    }
    if let Some(declaration) = declarations.traits.first() {
        return input_err_noloc!(
            "trait declaration `{}` has no dialect op until R3078",
            declaration.name
        );
    }
    let module = ModuleOp::new(ctx, Identifier::try_from(MODULE_NAME)?);
    if declarations.imported.is_some() {
        module.get_operation().deref_mut(ctx).attributes.set(
            ATTR_KEY_DEPENDENCIES.clone(),
            LinkDependenciesAttr(vec![STD_PACKAGE.to_string()]),
        );
    }
    let block = module.get_body(ctx, 0);
    let mut legaliser = Legaliser::default();
    let declared: HashMap<&str, &FunctionDeclaration> = declarations
        .functions
        .iter()
        .map(|declaration| (declaration.lowered_name.as_str(), declaration))
        .collect();
    let bodies: HashSet<&str> = program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    for (name, function) in &program.functions {
        let generator = import_function(
            ctx,
            locate,
            &mut legaliser,
            name,
            function,
            declared.get(name.as_str()).copied(),
        )?;
        generator.get_operation().insert_at_back(block, ctx);
    }
    for declaration in &declarations.functions {
        if bodies.contains(declaration.lowered_name.as_str()) {
            continue;
        }
        let (signature, extra) = import_declaration(ctx, declaration)?;
        let name = legaliser.legalise(&declaration.lowered_name);
        let op = ExternGeneratorOp::new(ctx, name, &signature)?;
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_FN_DECL.clone(), extra);
        op.get_operation().insert_at_back(block, ctx);
    }
    Ok(module)
}

/// The given name of register `reg`'s value, `r<N>`, which is already an
/// identifier, so the legaliser keeps it.
pub fn register_name(reg: u32) -> Identifier {
    Legaliser::default().legalise(&format!("r{reg}"))
}

/// The generator standing for the body `function` named `name`, carrying
/// `declaration` when MIR declares it.
fn import_function(
    ctx: &mut Context,
    locate: Locate<'_>,
    legaliser: &mut Legaliser,
    name: &str,
    function: &MirFunction,
    declaration: Option<&FunctionDeclaration>,
) -> Result<GeneratorOp> {
    refuse_unlowered(name, function)?;
    let error_slot = match function.error_slot {
        None => OptionalNumber::Absent,
        Some(ErrorSlot::Address(reg)) => OptionalNumber::Some(reg.0),
        Some(ErrorSlot::Var(_)) => {
            return input_err_noloc!("`{name}`'s error slot is a variable, `lower-memory`'s input");
        }
    };
    let (signature, extra) = match declaration {
        Some(declaration) => {
            let (signature, extra) = import_declaration(ctx, declaration)?;
            (signature, Some(extra))
        }
        None => (undeclared_signature(ctx, name, function)?, None),
    };
    let entry_types = function
        .entry_regs
        .iter()
        .map(|reg| register_type(ctx, name, function, *reg))
        .collect::<Result<Vec<_>>>()?;
    let results = function
        .ret_ty
        .iter()
        .map(|ty| import_type(ctx, ty))
        .collect::<Result<Vec<_>>>()?;
    let function_type = FunctionType::get(ctx, entry_types, results).into();
    let generator = GeneratorOp::new(ctx, legaliser.legalise(name), &signature, function_type);
    let block = generator.body(ctx);
    let mut values = HashMap::new();
    let mut spans = Vec::new();
    for (index, reg) in function.entry_regs.iter().enumerate() {
        let argument = block.deref(ctx).get_argument(index);
        argument.set_name(ctx, Some(register_name(reg.0)));
        if values.insert(reg.0, argument).is_some() {
            return input_err_noloc!("`{name}` binds entry register %r{} twice", reg.0);
        }
        spans.push(function.spans.0.get(&reg.0));
    }
    let location = arguments_location(ctx, locate, &spans);
    block.deref_mut(ctx).set_loc(location);
    import_block(ctx, name, function, block, &values)?;
    let body = BodyAttr {
        registers: function.n_regs,
        param_types: function
            .param_types
            .iter()
            .map(|ty| import_type(ctx, ty))
            .collect::<Result<_>>()?,
        owned_params: function.owned_params.clone(),
        deinit_params: function.deinit_params.clone(),
        ref_params: function.ref_params.clone(),
        returns_reference: function.returns_reference,
        raises: function.raises,
        error_type: optional_type(ctx, function.error_ty.as_ref())?,
        error_slot,
        orphans: orphans(ctx, locate, function, &values)?,
        removed_params: function.removed_params.iter().map(param_id).collect(),
        callee_removed_params: function
            .callee_removed_params
            .iter()
            .map(|(callee, params)| CalleeParams {
                callee: callee.clone(),
                params: params.iter().map(param_id).collect(),
            })
            .collect(),
        removed_args: function.removed_args.clone(),
        callee_removed_args: function
            .callee_removed_args
            .iter()
            .map(|(callee, args)| CalleeArgs {
                callee: callee.clone(),
                args: args.clone(),
            })
            .collect(),
    };
    let attributes = &mut generator.get_operation().deref_mut(ctx).attributes;
    attributes.set(ATTR_KEY_MOJITO_BODY.clone(), body);
    if let Some(extra) = extra {
        attributes.set(ATTR_KEY_MOJITO_FN_DECL.clone(), extra);
    }
    Ok(generator)
}

/// Refuse a body still holding what `lower-memory` and lowering remove.
fn refuse_unlowered(name: &str, function: &MirFunction) -> Result<()> {
    if function.n_vars != 0
        || !function.var_names.is_empty()
        || !function.var_tys.is_empty()
        || !function.ref_bindings.is_empty()
    {
        return input_err_noloc!("`{name}` keeps variable slots, `lower-memory`'s input");
    }
    if function.entry_regs.len() != function.n_params {
        return input_err_noloc!(
            "`{name}` binds {} parameters to {} entry registers",
            function.n_params,
            function.entry_regs.len()
        );
    }
    if !function.lowered_calls.is_empty() || !function.fresh_splices.is_empty() {
        return input_err_noloc!(
            "`{name}` keeps unbound calls or uncleaned splices, which a finished body has not"
        );
    }
    Ok(())
}

/// The ops of `function`'s one block, into `block`.
fn import_block(
    ctx: &mut Context,
    name: &str,
    function: &MirFunction,
    block: Ptr<BasicBlock>,
    values: &HashMap<u32, Value>,
) -> Result<()> {
    if let Some(instruction) = function.body.instrs.first() {
        return input_err_noloc!("{}", instruction_refusal(instruction));
    }
    let MirTerm::Return(value) = &function.body.term else {
        return input_err_noloc!("{}", terminator_refusal(&function.body.term));
    };
    let value = value.map(|reg| operand(name, values, reg)).transpose()?;
    ReturnOp::new(ctx, value)
        .get_operation()
        .insert_at_back(block, ctx);
    Ok(())
}

/// The value register `reg` holds.
fn operand(name: &str, values: &HashMap<u32, Value>, reg: Reg) -> Result<Value> {
    values.get(&reg.0).copied().map_or_else(
        || {
            input_err_noloc!(
                "`{name}` reads %r{}, which no instruction defines (R1263)",
                reg.0
            )
        },
        Ok,
    )
}

/// The registers of `function` no value defines that hold a type or a
/// span, ascending.
fn orphans(
    ctx: &Context,
    locate: Locate<'_>,
    function: &MirFunction,
    values: &HashMap<u32, Value>,
) -> Result<Vec<Orphan>> {
    let registers: BTreeSet<u32> = function
        .reg_types
        .keys()
        .chain(function.spans.0.keys())
        .copied()
        .filter(|reg| !values.contains_key(reg))
        .collect();
    registers
        .into_iter()
        .map(|reg| {
            Ok(Orphan {
                reg,
                ty: optional_type(ctx, function.reg_types.get(&reg))?,
                loc: function
                    .spans
                    .0
                    .get(&reg)
                    .map_or(Location::Unknown, |span| span_location(ctx, locate, span)),
            })
        })
        .collect()
}

/// The type register `reg` of `function` holds, which an entry register
/// must record.
fn register_type(
    ctx: &Context,
    name: &str,
    function: &MirFunction,
    reg: Reg,
) -> Result<TypeHandle> {
    function.reg_types.get(&reg.0).map_or_else(
        || input_err_noloc!("`{name}`'s entry register %r{} has no type", reg.0),
        |ty| import_type(ctx, ty),
    )
}

/// The signature of a body MIR declares no function for (the module
/// initializer): its own parameters, unnamed, over its own result.
fn undeclared_signature(ctx: &Context, name: &str, function: &MirFunction) -> Result<Signature> {
    let count = function.param_types.len();
    let func = FuncTy {
        environment: CallableEnvironment::default(),
        params: function.param_types.clone(),
        names: vec![String::new(); count],
        ret: function.ret_ty.clone().unwrap_or_else(Ty::none_type),
        required: vec![true; count],
        variadic: None,
        kw_variadic: None,
        positional_only: None,
        keyword_only: None,
        raises: function.raises,
        error: function.error_ty.clone().filter(|_| function.raises),
        conventions: vec![None; count],
        ref_params: vec![None; count],
        ref_return: None,
        transfers: TransferSet::default(),
    };
    Ok(Signature {
        symbol: name.to_string(),
        func_type_generator: import_generator(ctx, &[], import_func(ctx, &func)?)?,
        inline: InlineLevel::default(),
    })
}

fn optional_type(ctx: &Context, ty: Option<&Ty>) -> Result<OptionalType> {
    ty.map_or(Ok(OptionalType::Absent), |ty| {
        import_type(ctx, ty).map(OptionalType::Some)
    })
}

fn param_id(id: &mojito_types::param_expr::ParamId) -> PayloadParamId {
    PayloadParamId {
        owner: id.owner.to_string(),
        slot: id.slot as u64,
    }
}
