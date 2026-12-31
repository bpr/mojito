//! `ensure-no-parameters`: upstream's `EnsureNoParameters`
//! (`lib/Transforms/EnsureNoParameters.cpp`), over a module of the
//! elaborator's `kgen.func` ops.
//!
//! An instance is a function whose parameters are all bound, so no op of it
//! is typed by a function that still declares some, and no attribute, result,
//! or block argument names a parameter. Like upstream, a debug build alone
//! runs it, after the first `mem-2-reg` of the concrete pipeline
//! ([`super::finish`]).
//!
//! Two records upstream has no counterpart of are held to the same: the
//! declaration a function keeps ([`FnDeclAttr`]), and the
//! `lit.struct_decl` of each struct instance, which upstream's types spell
//! inline. A type naming a trait, a type, or a parameter list is refused
//! too, since each is a parameter's value alone.

use std::collections::HashSet;

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};

use crate::attr_type_walker::{HeldPart, held_parts};
use crate::hlcf::interfaces::op_name;
use crate::kgen::constant::{Constant, ConstantAttr, constant_bool};
use crate::kgen::ops::{FuncOp, Signature};
use crate::kgen::param::callable::FuncSymbolAttr;
use crate::kgen::param::domain::spelled_type;
use crate::kgen::param::value::{is_symbolic, spelled_constant};
use crate::kgen::param::{ParamKey, spelled_param};
use crate::kgen::pog::{ConstraintPayload, DeclExtra};
use crate::kgen::types::{FuncType, GeneratorType, ParamListType, TypeType};
use crate::kgen::utils::{
    self, is_elaborated_parametric, is_parametric_argument, mentions, signature_types,
};
use crate::lit::structs::StructDeclOp;
use crate::lit::types::{MetaType, TraitType};
use crate::mojito::{ATTR_KEY_MOJITO_FN_DECL, ConditionsAttr, FnDeclAttr, OptionalName};
use crate::rewriter::{nested_ops, region_blocks};
use crate::types::{PayloadTyArg, dyn_cast, isa};

/// The name the pass is registered under.
pub const PASS_NAME: &str = "ensure-no-parameters";

/// The pass over a module, changing nothing ([`ensure_no_parameters`]).
pub struct EnsureNoParametersPass;

impl Pass for EnsureNoParametersPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a `builtin.module`"
            );
        };
        ensure_no_parameters(ctx, module)?;
        Ok(PassResult::default())
    }
}

/// Hold each `kgen.func` and each struct instance of `module` to naming no
/// parameter.
///
/// # Errors
///
/// The first one named, in the module's order, and an attribute of a kind no
/// op of a body carries.
pub fn ensure_no_parameters(ctx: &Context, module: ModuleOp) -> Result<()> {
    let mut closed = HashSet::new();
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        if let Some(structure) = Operation::get_op::<StructDeclOp>(op, ctx) {
            if let Err(finding) = struct_instance(ctx, structure) {
                let name = structure.symbol(ctx).unwrap_or_default();
                return input_err!(op.deref(ctx).loc(), "`{name}`: {finding}");
            }
        } else if let Some(func) = Operation::get_op::<FuncOp>(op, ctx) {
            function(ctx, func, &mut closed)?;
        }
    }
    Ok(())
}

/// Whether what has been read so far names no parameter: the first it does,
/// in words.
type Held = std::result::Result<(), String>;

/// Hold the function `declared` to naming no parameter. `closed` holds each type
/// known to name none.
fn function(ctx: &Context, declared: FuncOp, closed: &mut HashSet<TypeHandle>) -> Result<()> {
    let func = declared.get_operation();
    let signature = Signature::of(ctx, func)?;
    if let Err(finding) = function_instance(ctx, declared) {
        return input_err!(func.deref(ctx).loc(), "`{}`: {finding}", signature.symbol);
    }
    for op in std::iter::once(func).chain(nested_ops(ctx, func)) {
        let refuse = |finding: String| {
            input_err!(
                op.deref(ctx).loc(),
                "`{}`: `{}`: {finding}",
                signature.symbol,
                op_name(ctx, op)
            )
        };
        if op != func {
            for part in held_parts(ctx, op)? {
                if let Err(finding) = attribute_part(ctx, &part) {
                    return refuse(finding);
                }
            }
        }
        let mut types: Vec<TypeHandle> = op
            .deref(ctx)
            .results()
            .map(|result| result.get_type(ctx))
            .collect();
        for block in region_blocks(ctx, op) {
            types.extend(
                block
                    .deref(ctx)
                    .arguments()
                    .map(|value| value.get_type(ctx)),
            );
        }
        for ty in types {
            if closed.contains(&ty) {
                continue;
            }
            if let Err(finding) = value_type(ctx, ty) {
                return refuse(finding);
            }
            closed.insert(ty);
        }
    }
    Ok(())
}

/// Hold the declaration of the instance `func`: it declares no parameter,
/// asks nothing of one, is nested in no function whose parameters it could
/// name, and its signature names none. A method's receiver, its first
/// argument, is declared as the abstract `Self`.
fn function_instance(ctx: &Context, func: FuncOp) -> Held {
    let Some(declared) = func.declared(ctx) else {
        return Ok(());
    };
    if let Some(generator) = dyn_cast::<GeneratorType>(ctx, declared) {
        declares_none(&generator)?;
        if !generator.params.body_constraints.is_empty() {
            return Err("its availability is undecided post-elaboration".to_string());
        }
    }
    let operation = func.get_operation().deref(ctx);
    let extra = operation
        .attributes
        .get::<FnDeclAttr>(&ATTR_KEY_MOJITO_FN_DECL);
    if let Some(OptionalName::Some(enclosing)) = extra.map(|extra| &extra.enclosing) {
        return Err(format!(
            "it is nested in `{enclosing}`, whose parameters it may name"
        ));
    }
    let receiver = usize::from(extra.is_some_and(|extra| extra.method));
    utils::function(ctx, declared)
        .iter()
        .flat_map(|func| signature_types(ctx, func).into_iter().skip(receiver))
        .try_for_each(|ty| closed_type(ctx, ty))
}

/// Hold the declaration of a struct instance: it declares no parameter, its
/// fields name none, each conformance is decided, and it keeps no witness
/// table, which names the members of its template.
fn struct_instance(ctx: &Context, structure: StructDeclOp) -> Held {
    if let Some(generator) = structure.generator(ctx) {
        declares_none(&generator)?;
    }
    for (name, ty) in structure.fields(ctx) {
        closed_type(ctx, ty).map_err(|finding| format!("field `{name}`: {finding}"))?;
    }
    let tables = structure.conformances(ctx);
    let answers = tables.iter().filter_map(|table| {
        let ConditionsAttr(conditions) = table.conditions(ctx)?;
        Some((table.trait_name(ctx)?, conditions))
    });
    let undecided = answers
        .chain(structure.declared_conformances(ctx))
        .find(|(_, conditions)| {
            conditions
                .iter()
                .any(|condition| !matches!(condition.get(ctx), ConstraintPayload::Bool(_)))
        });
    if let Some((trait_name, _)) = undecided {
        return Err(format!(
            "its conformance to `{trait_name}` is undecided post-elaboration"
        ));
    }
    let kept = tables
        .iter()
        .find(|table| table.conditions(ctx).is_none() || !table.witnesses(ctx).is_empty());
    match kept.and_then(|table| table.trait_name(ctx)) {
        Some(trait_name) => Err(format!(
            "it keeps the witness table of `{trait_name}` post-elaboration"
        )),
        None => Ok(()),
    }
}

/// No parameter is left in the input list of `generator`.
fn declares_none(generator: &GeneratorType) -> Held {
    generator.params.pogs.first().map_or(Ok(()), |pog| {
        Err(format!(
            "it declares the parameter `{}` post-elaboration",
            pog.name
        ))
    })
}

/// Hold one part of an op's attributes.
fn attribute_part(ctx: &Context, part: &HeldPart) -> Held {
    match part {
        HeldPart::Symbol(_) => Ok(()),
        HeldPart::Constant(constant) => closed_constant(ctx, constant),
        HeldPart::Condition(value) if constant_bool(ctx, *value).is_some() => Ok(()),
        HeldPart::Index(value) | HeldPart::Expression(value) if value.is_constant(ctx) => Ok(()),
        HeldPart::Condition(value) | HeldPart::Index(value) | HeldPart::Expression(value) => {
            Err(dangling(spelled_param(ctx, *value)))
        }
        HeldPart::Binder(binder) => Err(dangling(&binder.name)),
        HeldPart::Type(ty) => closed_type(ctx, *ty),
        HeldPart::TypeArgs(arguments) => arguments.iter().try_for_each(|argument| match argument {
            PayloadTyArg::Ty(ty) => closed_type(ctx, *ty),
            PayloadTyArg::Val(value) if is_parametric_argument(ctx, argument, true) => {
                Err(dangling(spelled_param(ctx, *value)))
            }
            _ => Ok(()),
        }),
        HeldPart::ParamArgs(arguments) if arguments.is_empty() => Ok(()),
        HeldPart::ParamDecls(decls)
            if dyn_cast::<GeneratorType>(ctx, *decls)
                .is_some_and(|generator| generator.decls.is_empty()) =>
        {
            Ok(())
        }
        HeldPart::ParamArgs(_) | HeldPart::ParamDecls(_) => Err(PARAMETERIZED.to_string()),
        HeldPart::Witness(witness) => Err(dangling(format_args!(
            "{} of {}",
            witness.witness_name,
            spelled_type(ctx, witness.subject(ctx))
        ))),
    }
}

/// Hold a constant: it is no parameter, and no generic function's instance
/// the elaborator left unnamed.
fn closed_constant(ctx: &Context, constant: &Constant) -> Held {
    let unnamed = |item: &ParamKey| {
        item.dyn_cast::<FuncSymbolAttr>(ctx)
            .is_some_and(|held| !held.arguments.is_empty())
    };
    if matches!(constant.function(ctx), Some((_, true))) {
        return Err(PARAMETERIZED.to_string());
    }
    match (constant.closed(ctx), &constant.value) {
        (Some(key), _) => match key.as_sequence(ctx) {
            Some(items) if items.iter().any(unnamed) => Err(PARAMETERIZED.to_string()),
            _ if is_symbolic(ctx, key, true) => Err(dangling(spelled_constant(ctx, key))),
            _ => Ok(()),
        },
        (None, ConstantAttr::Param(value)) => Err(dangling(spelled_param(ctx, *value))),
        (None, ConstantAttr::UninitMem(_)) => Ok(()),
    }
}

/// Hold the type of a value. A function that declares parameters is a value
/// of none, though its type may be an argument of another
/// (`OptionalReg[G]`).
fn value_type(ctx: &Context, ty: TypeHandle) -> Held {
    let declares = dyn_cast::<GeneratorType>(ctx, ty)
        .filter(|generator| isa::<FuncType>(ctx, generator.body))
        .is_some_and(|generator| {
            let origin = |decl: &DeclExtra| matches!(decl, DeclExtra::Origin { .. });
            !generator.decls.iter().all(origin)
        });
    if declares {
        return Err(PARAMETERIZED.to_string());
    }
    closed_type(ctx, ty)
}

/// Hold a type wherever it is named.
fn closed_type(ctx: &Context, ty: TypeHandle) -> Held {
    if is_elaborated_parametric(ctx, ty) {
        return Err(dangling(spelled_type(ctx, ty)));
    }
    let parameter_alone = |ty: TypeHandle| {
        isa::<MetaType>(ctx, ty)
            || isa::<TraitType>(ctx, ty)
            || isa::<TypeType>(ctx, ty)
            || isa::<ParamListType>(ctx, ty)
    };
    if mentions(ctx, ty, &parameter_alone) {
        let spelled = spelled_type(ctx, ty);
        return Err(format!("{spelled} is a parameter's type alone"));
    }
    Ok(())
}

/// The finding of a parameter named by `spelled`, in upstream's words.
fn dangling(spelled: impl std::fmt::Display) -> String {
    format!("dangling parameter reference post-elaboration: {spelled}")
}

/// Upstream's finding of a function left with parameters.
const PARAMETERIZED: &str = "parameterized functions cannot be used at runtime";
