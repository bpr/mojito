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
//! declaration a function keeps ([`export_function_declaration`]), and the
//! `lit.struct_decl` of each struct instance, which upstream's types spell
//! inline. A type naming a trait, a type, or a parameter list is refused
//! too, since each is a parameter's value alone.

use std::collections::HashSet;

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::linked_list::ContainsLinkedList;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};

use mojito_checked::declaration::{FunctionDeclaration, StructDeclaration};
use mojito_types::ct::CtValue;
use mojito_types::types::{
    GenericConstraint, ParamDecl, Ty, TyArg, TyKind, ct_value_is_elaborated_symbolic,
    is_elaborated_symbolic, is_metatype, mentions,
};

use crate::attr_type_walker::{AttrPart, attribute_parts};
use crate::export::export_function_declaration;
use crate::hlcf::interfaces::op_name;
use crate::kgen::ops::{FuncOp, Signature};
use crate::lit::structs::{StructDeclOp, export_struct};
use crate::rewriter::{nested_ops, region_blocks};
use crate::types::{ExportContext, export_type};
use crate::value::Const;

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
/// The first one named, in the module's order, and a type, an attribute, or
/// a declaration that does not export.
pub fn ensure_no_parameters(ctx: &Context, module: ModuleOp) -> Result<()> {
    let params = ExportContext::default();
    let mut closed = HashSet::new();
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        if let Some(structure) = Operation::get_op::<StructDeclOp>(op, ctx) {
            let declaration = export_struct(ctx, &params, structure)?;
            if let Err(finding) = struct_instance(&declaration) {
                return input_err!(op.deref(ctx).loc(), "`{}`: {finding}", declaration.name);
            }
        } else if Operation::is_op::<FuncOp>(op, ctx) {
            function(ctx, &params, op, &mut closed)?;
        }
    }
    Ok(())
}

/// Whether what has been read so far names no parameter: the first it does,
/// in words.
type Held = std::result::Result<(), String>;

/// Hold the function `func` to naming no parameter. `closed` holds each type
/// known to name none.
fn function(
    ctx: &Context,
    params: &ExportContext,
    func: Ptr<Operation>,
    closed: &mut HashSet<TypeHandle>,
) -> Result<()> {
    let signature = Signature::of(ctx, func)?;
    if let Some(declaration) = export_function_declaration(ctx, params, func, &signature)?
        && let Err(finding) = function_instance(&declaration)
    {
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
            for part in attribute_parts(ctx, params, op)? {
                if let Err(finding) = attribute_part(&part) {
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
            if let Err(finding) = value_type(&export_type(ctx, params, ty)?) {
                return refuse(finding);
            }
            closed.insert(ty);
        }
    }
    Ok(())
}

/// Hold the declaration of an instance: it declares no parameter, asks
/// nothing of one, is nested in no function whose parameters it could name,
/// and its signature names none.
fn function_instance(declaration: &FunctionDeclaration) -> Held {
    declares_none(&declaration.param_decls)?;
    if !declaration.availability.is_empty() {
        return Err("its availability is undecided post-elaboration".to_string());
    }
    if let Some(enclosing) = &declaration.enclosing {
        return Err(format!(
            "it is nested in `{enclosing}`, whose parameters it may name"
        ));
    }
    declaration
        .param_types
        .iter()
        .chain(&declaration.variadic)
        .chain(&declaration.kw_variadic)
        .chain([&declaration.ret_ty])
        .chain(&declaration.error_ty)
        .try_for_each(closed_type)
}

/// Hold the declaration of a struct instance: it declares no parameter, its
/// fields name none, each conformance is decided, and it keeps no witness
/// table, which names the members of its template.
fn struct_instance(declaration: &StructDeclaration) -> Held {
    declares_none(&declaration.param_decls)?;
    for (name, ty) in &declaration.fields {
        closed_type(ty).map_err(|finding| format!("field `{name}`: {finding}"))?;
    }
    let undecided = declaration
        .conformances
        .iter()
        .chain(&declaration.declared)
        .find(|row| {
            row.conditions
                .iter()
                .any(|condition| !matches!(condition, GenericConstraint::Bool(_)))
        });
    if let Some(row) = undecided {
        return Err(format!(
            "its conformance to `{}` is undecided post-elaboration",
            row.trait_name
        ));
    }
    match declaration.witness_tables.first() {
        Some(table) => Err(format!(
            "it keeps the witness table of `{}` post-elaboration",
            table.trait_name
        )),
        None => Ok(()),
    }
}

/// No parameter is left in `decls`.
fn declares_none(decls: &[ParamDecl]) -> Held {
    decls.first().map_or(Ok(()), |decl| {
        Err(format!(
            "it declares the parameter `{}` post-elaboration",
            decl.name()
        ))
    })
}

/// Hold one part of an op's attributes.
fn attribute_part(part: &AttrPart) -> Held {
    match part {
        AttrPart::Symbol(_) => Ok(()),
        AttrPart::Constant(constant) => closed_constant(constant),
        AttrPart::Index(expr) | AttrPart::Expression(expr) => {
            if expr.as_constant().is_some() {
                Ok(())
            } else {
                Err(dangling(expr))
            }
        }
        AttrPart::Binder(binder) => Err(dangling(&binder.name)),
        AttrPart::Type(ty) => closed_type(ty),
        AttrPart::TypeArgs(arguments) => arguments.iter().try_for_each(|argument| match argument {
            TyArg::Ty(ty) => closed_type(ty),
            argument if argument.is_elaborated_symbolic() => Err(dangling(argument)),
            _ => Ok(()),
        }),
        AttrPart::ParamArgs(arguments) if arguments.is_empty() => Ok(()),
        AttrPart::ParamDecls(decls) if decls.is_empty() => Ok(()),
        AttrPart::ParamArgs(_) | AttrPart::ParamDecls(_) => Err(PARAMETERIZED.to_string()),
        AttrPart::Witness(witness) => Err(dangling(format_args!(
            "{} of {}",
            witness.requirement, witness.ty
        ))),
    }
}

/// Hold a constant: it is no parameter, and no generic function's instance
/// the elaborator left unnamed.
fn closed_constant(constant: &Const) -> Held {
    let unnamed =
        |value: &CtValue| matches!(value, CtValue::FuncSymbol(function) if !function.is_bare());
    match constant {
        Const::Param(expr) => Err(dangling(expr)),
        Const::FunctionInstance { .. } => Err(PARAMETERIZED.to_string()),
        Const::Value(CtValue::Tuple(items)) if items.iter().any(unnamed) => {
            Err(PARAMETERIZED.to_string())
        }
        Const::Value(value) if ct_value_is_elaborated_symbolic(value) => {
            Err(dangling(format_args!("{value:?}")))
        }
        _ => Ok(()),
    }
}

/// Hold the type of a value. A function that declares parameters is a value
/// of none, though its type may be an argument of another
/// (`OptionalReg[G]`).
fn value_type(ty: &Ty) -> Held {
    if matches!(ty.kind(), TyKind::GenericFunc(_)) && !ty.is_runtime_function() {
        return Err(PARAMETERIZED.to_string());
    }
    closed_type(ty)
}

/// Hold a type wherever it is named.
fn closed_type(ty: &Ty) -> Held {
    if is_elaborated_symbolic(ty) {
        return Err(dangling(ty));
    }
    let parameter_alone = |ty: &Ty| is_metatype(ty) || matches!(ty.kind(), TyKind::ParamList(_));
    if mentions(ty, &parameter_alone) {
        return Err(format!("{ty} is a parameter's type alone"));
    }
    Ok(())
}

/// The finding of a parameter named by `spelled`, in upstream's words.
fn dangling(spelled: impl std::fmt::Display) -> String {
    format!("dangling parameter reference post-elaboration: {spelled}")
}

/// Upstream's finding of a function left with parameters.
const PARAMETERIZED: &str = "parameterized functions cannot be used at runtime";
