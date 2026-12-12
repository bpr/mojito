//! A `builtin.module` of the dialects' ops back to the MIR program it
//! stands for ([`crate::import`]).
//!
//! Every node is rebuilt raw, so nothing folds. The module's link
//! dependency resolves through the caller's `packages`, and the
//! collector lists the program's `*xs` bodies are spelled over are
//! rebuilt from the declarations, as linking builds them.

use std::collections::HashMap;

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::common_traits::Named;
use pliron::context::Context;
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_checked::declaration::FunctionDeclaration;
use mojito_mir::mir::link::ImportedDeclarations;
use mojito_mir::mir::variadics::CollectorParams;
use mojito_mir::mir::{
    ErrorSlot, MirBlock, MirDeclarations, MirFunction, MirProgram, MirTerm, Reg, SpanTable,
};
use mojito_types::param_expr::{ParamContext, ParamId};
use mojito_types::types::Ty;

use crate::hlcf::ReturnOp;
use crate::kgen::decl::export_declaration;
use crate::kgen::module::{ATTR_KEY_DEPENDENCIES, LinkDependenciesAttr};
use crate::kgen::ops::{ExternGeneratorOp, GeneratorOp, Signature, function_type};
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::location::{argument_spans, location_span};
use crate::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_FN_DECL, BodyAttr, FnDeclAttr, PayloadParamId,
};
use crate::types::export_type;

/// The packages a module's link dependencies name, by symbol.
pub type Packages<'a> = &'a dyn Fn(&str) -> Option<ImportedDeclarations>;

/// The program `module` stands for, its expressions into `params`, its
/// imported package resolved through `packages`.
pub fn export_program(
    ctx: &Context,
    params: &ParamContext,
    module: ModuleOp,
    packages: Packages<'_>,
) -> Result<MirProgram> {
    let mut declarations = MirDeclarations {
        imported: imported_package(ctx, module, packages)?,
        ..MirDeclarations::default()
    };
    let mut functions = Vec::new();
    let block = module.get_body(ctx, 0);
    for op in block.deref(ctx).iter(ctx) {
        if let Some(generator) = Operation::get_op::<GeneratorOp>(op, ctx) {
            let (name, function, declaration) = export_function(ctx, params, generator)?;
            functions.push((name, function));
            declarations.functions.extend(declaration);
        } else if let Some(extern_generator) = Operation::get_op::<ExternGeneratorOp>(op, ctx) {
            let signature = Signature::of(ctx, op)?;
            let Some(extra) = declaration_extra(ctx, extern_generator.get_operation()) else {
                return input_err_noloc!(
                    "extern generator `{}` carries its declaration",
                    signature.symbol
                );
            };
            declarations
                .functions
                .push(export_declaration(ctx, params, &signature, &extra)?);
        } else {
            return input_err_noloc!("a program's module holds generators alone");
        }
    }
    declarations.collectors = CollectorParams::of(|name| {
        declarations
            .structure(name)
            .map(|declaration| declaration.param_decls.as_slice())
    });
    Ok(MirProgram {
        functions,
        declarations,
        invariant_errors: Vec::new(),
    })
}

/// The register a value's given name `r<N>` names.
pub fn value_register(ctx: &Context, value: Value) -> Result<u32> {
    let name = value.given_name(ctx);
    let reg = name
        .as_ref()
        .and_then(|name| name.as_ref().strip_prefix('r')?.parse().ok());
    reg.map_or_else(
        || input_err_noloc!("a value is named after its register, `r<N>`"),
        Ok,
    )
}

/// The package `module` names, resolved; `None` when it names none.
fn imported_package(
    ctx: &Context,
    module: ModuleOp,
    packages: Packages<'_>,
) -> Result<Option<ImportedDeclarations>> {
    let module = module.get_operation().deref(ctx);
    let Some(LinkDependenciesAttr(dependencies)) = module
        .attributes
        .get::<LinkDependenciesAttr>(&ATTR_KEY_DEPENDENCIES)
    else {
        return Ok(None);
    };
    match dependencies.as_slice() {
        [] => Ok(None),
        [package] => packages(package).map_or_else(
            || input_err_noloc!("package `{package}` does not resolve"),
            |imported| Ok(Some(imported)),
        ),
        _ => input_err_noloc!("a program imports one package"),
    }
}

/// The `mojito.fn_decl` an op carries, if any.
fn declaration_extra(ctx: &Context, op: pliron::context::Ptr<Operation>) -> Option<FnDeclAttr> {
    op.deref(ctx)
        .attributes
        .get::<FnDeclAttr>(&ATTR_KEY_MOJITO_FN_DECL)
        .cloned()
}

/// The body `generator` stands for, with its name and declaration.
fn export_function(
    ctx: &Context,
    params: &ParamContext,
    generator: GeneratorOp,
) -> Result<(String, MirFunction, Option<FunctionDeclaration>)> {
    let op = generator.get_operation();
    let signature = Signature::of(ctx, op)?;
    let name = signature.symbol.clone();
    let declaration = declaration_extra(ctx, op)
        .map(|extra| export_declaration(ctx, params, &signature, &extra))
        .transpose()?;
    let Some(body) = op
        .deref(ctx)
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .cloned()
    else {
        return input_err_noloc!("generator `{name}` carries its `mojito.body`");
    };
    let ret_ty = match function_results(ctx, op)?.as_slice() {
        [] => None,
        [ret] => Some(export_type(ctx, params, *ret)?),
        _ => return input_err_noloc!("generator `{name}` returns at most one value"),
    };
    let block = generator.body(ctx);
    let arguments: Vec<Value> = block.deref(ctx).arguments().collect();
    let mut spans = SpanTable::default();
    let mut reg_types = HashMap::new();
    let mut entry_regs = Vec::new();
    let argument_spans = argument_spans(ctx, block.deref(ctx).loc(), arguments.len())?;
    for (argument, span) in arguments.iter().zip(argument_spans) {
        let reg = value_register(ctx, *argument)?;
        entry_regs.push(Reg(reg));
        reg_types.insert(reg, export_type(ctx, params, argument.get_type(ctx))?);
        if let Some(span) = span {
            spans.0.insert(reg, span);
        }
    }
    for orphan in &body.orphans {
        if let OptionalType::Some(ty) = orphan.ty {
            reg_types.insert(orphan.reg, export_type(ctx, params, ty)?);
        }
        if let Some(span) = location_span(ctx, &orphan.loc)? {
            spans.0.insert(orphan.reg, span);
        }
    }
    let term = export_block(ctx, &name, block)?;
    let function = MirFunction {
        body: MirBlock {
            instrs: Vec::new(),
            term,
        },
        n_regs: body.registers,
        n_params: entry_regs.len(),
        entry_regs,
        param_types: export_types(ctx, params, &body.param_types)?,
        owned_params: body.owned_params,
        deinit_params: body.deinit_params,
        ref_params: body.ref_params,
        returns_reference: body.returns_reference,
        ret_ty,
        raises: body.raises,
        error_ty: match body.error_type {
            OptionalType::Some(ty) => Some(export_type(ctx, params, ty)?),
            OptionalType::Absent => None,
        },
        error_slot: match body.error_slot {
            OptionalNumber::Some(reg) => Some(ErrorSlot::Address(Reg(reg))),
            OptionalNumber::Absent => None,
        },
        spans,
        reg_types,
        removed_params: body.removed_params.iter().map(param_id).collect(),
        callee_removed_params: body
            .callee_removed_params
            .iter()
            .map(|callee| {
                (
                    callee.callee.clone(),
                    callee.params.iter().map(param_id).collect(),
                )
            })
            .collect(),
        removed_args: body.removed_args,
        callee_removed_args: body
            .callee_removed_args
            .into_iter()
            .map(|callee| (callee.callee, callee.args))
            .collect(),
        ..MirFunction::default()
    };
    Ok((name, function, declaration))
}

/// The terminator of a generator's block, which holds only its
/// `hlcf.return`.
fn export_block(
    ctx: &Context,
    name: &str,
    block: pliron::context::Ptr<pliron::basic_block::BasicBlock>,
) -> Result<MirTerm> {
    let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
    let [op] = ops.as_slice() else {
        return input_err_noloc!("generator `{name}`'s block holds its return alone");
    };
    let Some(ret) = Operation::get_op::<ReturnOp>(*op, ctx) else {
        return input_err_noloc!("generator `{name}`'s block ends in `hlcf.return`");
    };
    Ok(MirTerm::Return(
        ret.value(ctx)
            .map(|value| value_register(ctx, value).map(Reg))
            .transpose()?,
    ))
}

/// The results of a generator's `functionType`.
fn function_results(ctx: &Context, op: pliron::context::Ptr<Operation>) -> Result<Vec<TypeHandle>> {
    let ty = function_type(ctx, op);
    let results = ty.and_then(|ty| {
        ty.deref(ctx)
            .downcast_ref::<FunctionType>()
            .map(FunctionType::res_types)
    });
    results.map_or_else(
        || input_err_noloc!("a generator's `functionType` is a `builtin.function`"),
        Ok,
    )
}

fn export_types(ctx: &Context, params: &ParamContext, types: &[TypeHandle]) -> Result<Vec<Ty>> {
    types
        .iter()
        .map(|ty| export_type(ctx, params, *ty))
        .collect()
}

fn param_id(id: &PayloadParamId) -> ParamId {
    ParamId {
        owner: id.owner.as_str().into(),
        slot: id.slot as usize,
    }
}
