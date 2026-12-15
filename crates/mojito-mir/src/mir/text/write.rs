use super::{instruction_mnemonic, quote, terminator_mnemonic, version_header};
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use crate::mir::*;
use mojito_ast::ast::{ArgConvention, InfixOp, PrefixOp};
use mojito_checked::checked::{
    CheckedCallArgument, CheckedCallArgumentSource, CheckedConst, CheckedResultAdapter,
    ComptimeSequence,
};
use mojito_checked::declaration::InlineLevel;
use mojito_types::ct::CtValue;
use mojito_types::origin::{
    CallableEnvironment, CaptureAccess, CaptureOriginSet, Mutability, Origin, OriginSeg, RefSig,
    RefTy, SigMutability, SigOrigin,
};
use mojito_types::param_expr::{MetaTy, PackQuery, ParamExpr, ParamKind};
use mojito_types::types::{
    CallableDefault, ConstraintOperand, DependentType, FuncTy, GenericConstraint, GenericFuncTy,
    OriginKind, OriginMutability, PackPredicateRef, ParamDecl, TrivialLifecycle, Ty, TyArg,
};
use mojito_types::types::{ScalarKind, TyKind};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

pub(super) fn schema_findings(program: &MirProgram) -> Vec<String> {
    let mut findings = Vec::new();
    let mut functions = BTreeSet::new();
    for (name, function) in &program.functions {
        if !functions.insert(name) {
            findings.push(format!("duplicate MIR function name `{name}`"));
        }
        if function.var_names.len() != function.n_vars {
            findings.push(format!(
                "function `{name}` has {} variable names for {} slots",
                function.var_names.len(),
                function.n_vars
            ));
        }
        for (reg, (source, _)) in &function.spans.0 {
            if source.span.0 > source.span.1 {
                findings.push(format!(
                    "function `{name}` register %r{reg} has a reversed span"
                ));
            }
        }
    }
    let mut structs = BTreeSet::new();
    for declaration in &program.declarations.structs {
        if !structs.insert(&declaration.name) {
            findings.push(format!(
                "duplicate MIR struct declaration `{}`",
                declaration.name
            ));
        }
    }
    let mut declarations = BTreeSet::new();
    for declaration in &program.declarations.functions {
        if !declarations.insert(&declaration.lowered_name) {
            findings.push(format!(
                "duplicate MIR function declaration `{}`",
                declaration.lowered_name
            ));
        }
    }
    findings
}

pub(super) fn program(program: &MirProgram) -> String {
    let files = files(program);
    let mut output = String::new();
    write_artifact_head(&mut output, program, &files);
    write_functions(&mut output, program, &files);
    writeln!(output, "}}").unwrap();
    output
}

/// The artifact's `functions: [ … ]` section alone, numbered against the
/// whole artifact's file table.
pub(super) fn functions_section(program: &MirProgram) -> String {
    let mut output = String::new();
    write_functions(&mut output, program, &files(program));
    output
}

/// The text of a generic constraint, as a declaration's conditions
/// spell it.
pub(super) fn constraint(value: &GenericConstraint) -> String {
    match value {
        GenericConstraint::WithMessage(condition, message) => record(
            "with_message",
            &[
                ("condition", constraint(condition)),
                ("message", quote(message)),
            ],
        ),
        GenericConstraint::Conforms {
            operand,
            trait_name,
        } => record(
            "conforms",
            &[
                ("operand", constraint_operand(operand)),
                ("trait", symbol(trait_name)),
            ],
        ),
        GenericConstraint::PackPredicate {
            operand,
            predicate,
            all,
        } => record(
            "pack_predicate",
            &[
                ("operand", constraint_operand(operand)),
                ("predicate", pack_predicate(predicate)),
                ("all", all.to_string()),
            ],
        ),
        GenericConstraint::PackContains { operand, element } => record(
            "pack_contains",
            &[
                ("operand", constraint_operand(operand)),
                ("element", constraint_operand(element)),
            ],
        ),
        GenericConstraint::Trivial(kind, operand) => record(
            "trivial",
            &[
                ("lifecycle", lifecycle(*kind).into()),
                ("operand", constraint_operand(operand)),
            ],
        ),
        GenericConstraint::Eq(left, right) => comparison("eq", left, right),
        GenericConstraint::Ne(left, right) => comparison("ne", left, right),
        GenericConstraint::Lt(left, right) => comparison("lt", left, right),
        GenericConstraint::Le(left, right) => comparison("le", left, right),
        GenericConstraint::Gt(left, right) => comparison("gt", left, right),
        GenericConstraint::Ge(left, right) => comparison("ge", left, right),
        GenericConstraint::And(left, right) => logical("and", left, right),
        GenericConstraint::Or(left, right) => logical("or", left, right),
        GenericConstraint::Not(value) => positional("not", &constraint(value)),
        GenericConstraint::Bool(value) => positional("constraint_bool", &value.to_string()),
    }
}

/// `place` written as a `place` record.
pub(super) fn place_value(place: &MirPlace) -> String {
    let projections = place
        .proj
        .iter()
        .zip(&place.projection_tys)
        .map(|(projection, ty)| {
            record(
                "projection",
                &[("op", projection_value(projection)), ("type", ty_value(ty))],
            )
        });
    record(
        "place",
        &[
            ("root", var_value(place.root)),
            ("root_type", option(place.root_ty.as_ref().map(ty_value))),
            ("projections", list(projections)),
            ("type", option(place.ty.as_ref().map(ty_value))),
            ("through", option(place.through.map(var_value))),
        ],
    )
}

/// The version header and an artifact's leading fields, through its
/// function declarations.
fn write_artifact_head(
    output: &mut String,
    program: &MirProgram,
    files: &BTreeMap<Option<String>, usize>,
) {
    writeln!(output, "{}", version_header()).unwrap();
    writeln!(output, "artifact {{").unwrap();
    writeln!(output, "  features: [],").unwrap();
    write_files(output, files);
    writeln!(
        output,
        "  traits: {},",
        list(program.declarations.traits.iter().map(|declaration| {
            record(
                "trait",
                &[
                    ("name", symbol(&declaration.name)),
                    (
                        "param_decls",
                        list(declaration.param_decls.iter().map(param_decl)),
                    ),
                    (
                        "refines",
                        list(declaration.refines.iter().map(|parent| symbol(parent))),
                    ),
                    (
                        "requirements",
                        list(declaration.requirements.iter().map(|requirement| {
                            record(
                                "requirement",
                                &[
                                    ("name", symbol(&requirement.name)),
                                    ("arity", requirement.arity.to_string()),
                                    ("dispatch", symbol(&requirement.dispatch)),
                                    (
                                        "param_names",
                                        list(requirement.param_names.iter().map(|v| symbol(v))),
                                    ),
                                    (
                                        "param_types",
                                        list(requirement.param_types.iter().map(ty_value)),
                                    ),
                                    (
                                        "defaults",
                                        list(
                                            requirement
                                                .defaults
                                                .iter()
                                                .map(|v| option(v.as_ref().map(checked_const))),
                                        ),
                                    ),
                                    (
                                        "param_conventions",
                                        list(
                                            requirement
                                                .param_conventions
                                                .iter()
                                                .map(|v| option(v.map(convention))),
                                        ),
                                    ),
                                    (
                                        "variadic_index",
                                        option(requirement.variadic_index.map(|v| v.to_string())),
                                    ),
                                    (
                                        "required",
                                        list(requirement.required.iter().map(bool::to_string)),
                                    ),
                                    (
                                        "positional_only",
                                        option(requirement.positional_only.map(|v| v.to_string())),
                                    ),
                                    (
                                        "keyword_only",
                                        option(requirement.keyword_only.map(|v| v.to_string())),
                                    ),
                                    (
                                        "variadic",
                                        option(requirement.variadic.as_ref().map(ty_value)),
                                    ),
                                    (
                                        "kw_variadic",
                                        option(requirement.kw_variadic.as_ref().map(ty_value)),
                                    ),
                                    (
                                        "variadic_convention",
                                        option(requirement.variadic_convention.map(convention)),
                                    ),
                                    (
                                        "receiver_convention",
                                        option(requirement.receiver_convention.map(convention)),
                                    ),
                                    (
                                        "param_decls",
                                        list(requirement.param_decls.iter().map(param_decl)),
                                    ),
                                    ("return_type", ty_value(&requirement.return_type)),
                                ],
                            )
                        })),
                    ),
                ],
            )
        }))
    )
    .unwrap();
    write_structs(output, &program.declarations.structs);
    write_declarations(output, &program.declarations.functions);
}

fn files(program: &MirProgram) -> BTreeMap<Option<String>, usize> {
    let mut sources: BTreeSet<Option<String>> = program
        .functions
        .iter()
        .flat_map(|(_, function)| function.spans.0.values())
        .map(|(span, _)| span.source.clone())
        .collect();
    for (_, function) in &program.functions {
        op_sources(&function.body, &mut sources);
    }
    sources
        .into_iter()
        .enumerate()
        .map(|(id, path)| (path, id))
        .collect()
}

fn write_files(output: &mut String, files: &BTreeMap<Option<String>, usize>) {
    writeln!(output, "  files: [").unwrap();
    for (index, (path, id)) in files.iter().enumerate() {
        write!(
            output,
            "    file {{ id: file{id}, path: {}, module: absent }}",
            option(path.as_ref().map(|path| quote(path)))
        )
        .unwrap();
        writeln!(
            output,
            "{}",
            if index + 1 == files.len() { "" } else { "," }
        )
        .unwrap();
    }
    writeln!(output, "  ],").unwrap();
}

fn write_structs(output: &mut String, declarations: &[MirStructDeclaration]) {
    let mut declarations = declarations.iter().collect::<Vec<_>>();
    declarations.sort_by(|left, right| left.name.as_bytes().cmp(right.name.as_bytes()));
    writeln!(output, "  structs: [").unwrap();
    for (index, declaration) in declarations.iter().enumerate() {
        let fields =
            list(declaration.fields.iter().map(|(name, ty)| {
                record("field", &[("name", symbol(name)), ("type", ty_value(ty))])
            }));
        let explicit_destroy = declaration.explicit_destroy.as_ref();
        let destructors = {
            let mut entries = declaration.explicit_destructors.iter().collect::<Vec<_>>();
            entries.sort_by(|left, right| left.0.cmp(right.0));
            list(entries.into_iter().map(|(name, raises)| {
                record(
                    "destructor",
                    &[("name", symbol(name)), ("raises", raises.to_string())],
                )
            }))
        };
        let obligated_fields = {
            let mut entries = explicit_destroy
                .into_iter()
                .flat_map(|info| &info.fields)
                .collect::<Vec<_>>();
            entries.sort_by(|left, right| left.0.cmp(right.0));
            list(entries.into_iter().map(|(name, owner)| {
                record(
                    "field",
                    &[("name", symbol(name)), ("struct", symbol(owner))],
                )
            }))
        };
        let mut entries = vec![
            ("name", symbol(&declaration.name)),
            ("fields", fields),
            (
                "param_decls",
                list(declaration.param_decls.iter().map(param_decl)),
            ),
            (
                "explicit_destroy_message",
                option(explicit_destroy.map(|info| quote(&info.message))),
            ),
            ("explicit_destructors", destructors),
            (
                "explicit_destroy_declared",
                explicit_destroy
                    .is_some_and(|info| info.declared)
                    .to_string(),
            ),
            ("explicit_destroy_fields", obligated_fields),
            ("conformances", conformance_rows(&declaration.conformances)),
            ("declared", conformance_rows(&declaration.declared)),
            (
                "associated_types",
                list(declaration.associated_types.iter().map(|(name, ty)| {
                    record(
                        "associated_type",
                        &[("name", symbol(name)), ("type", ty_value(ty))],
                    )
                })),
            ),
            (
                "parameterized_associated_types",
                list(
                    declaration
                        .parameterized_associated_types
                        .iter()
                        .map(parameterized_associated_type),
                ),
            ),
            (
                "associated_values",
                list(declaration.associated_values.iter().map(|(name, value)| {
                    record(
                        "associated_value",
                        &[("name", symbol(name)), ("value", param_expr(value))],
                    )
                })),
            ),
        ];
        // Schema 1.80 carries the parameterized value members, written only
        // when the struct declares one.
        if !declaration.parameterized_associated_values.is_empty() {
            entries.push((
                "parameterized_associated_values",
                list(
                    declaration
                        .parameterized_associated_values
                        .iter()
                        .map(parameterized_associated_value),
                ),
            ));
        }
        // Schema 1.228 lists the inherited defaults an own member provides,
        // written only when the struct has one.
        if !declaration.provided_defaults.is_empty() {
            entries.push((
                "provided_defaults",
                list(declaration.provided_defaults.iter().map(|(method, arity)| {
                    record(
                        "provided_default",
                        &[("name", symbol(method)), ("arity", arity.to_string())],
                    )
                })),
            ));
        }
        // Schema 1.175 says whether the struct declares register-passability
        // unconditionally, written only when it does.
        if declaration.register_passable {
            entries.push(("register_passable", "true".to_string()));
        }
        // Schema 1.271 says whether the struct carries
        // `@__transparent_wrapper`, written only when it does.
        if declaration.transparent_wrapper {
            entries.push(("transparent_wrapper", "true".to_string()));
        }
        // Schema 1.138 carries the declaring module's path, written only
        // when the struct has one.
        if !declaration.module.is_empty() {
            entries.push(("module", quote(&declaration.module)));
        }
        // Schema 1.65 carries the member table, written only when the
        // struct owns a lifecycle member.
        if !declaration.members.is_empty() {
            entries.push((
                "members",
                list(declaration.members.iter().map(|entry| {
                    record(
                        "member",
                        &[
                            ("name", symbol(&entry.member)),
                            ("symbol", symbol(&entry.symbol)),
                        ],
                    )
                })),
            ));
        }
        // Schema 1.89 carries the witness tables, written only when the
        // struct declares a conformance with method requirements.
        if !declaration.witness_tables.is_empty() {
            entries.push((
                "witness_tables",
                list(declaration.witness_tables.iter().map(|table| {
                    record(
                        "witness_table",
                        &[
                            ("trait", symbol(&table.trait_name)),
                            (
                                "witnesses",
                                list(table.witnesses.iter().map(|witness| {
                                    record(
                                        "witness",
                                        &[
                                            ("requirement", symbol(&witness.requirement)),
                                            ("member", symbol(&witness.member)),
                                        ],
                                    )
                                })),
                            ),
                        ],
                    )
                })),
            ));
        }
        let value = record("struct", &entries);
        write!(output, "    {value}").unwrap();
        writeln!(
            output,
            "{}",
            if index + 1 == declarations.len() {
                ""
            } else {
                ","
            }
        )
        .unwrap();
    }
    writeln!(output, "  ],").unwrap();
}

/// A struct's conformance rows, each a `conformance` record.
fn conformance_rows(rows: &[mojito_checked::checked::StructConformance]) -> String {
    list(rows.iter().map(|row| {
        record(
            "conformance",
            &[
                ("trait", symbol(&row.trait_name)),
                ("conditions", list(row.conditions.iter().map(constraint))),
            ],
        )
    }))
}

fn write_declarations(output: &mut String, declarations: &[MirFunctionDeclaration]) {
    let mut declarations = declarations.iter().collect::<Vec<_>>();
    declarations.sort_by(|left, right| {
        left.lowered_name
            .as_bytes()
            .cmp(right.lowered_name.as_bytes())
    });
    writeln!(output, "  decls: [").unwrap();
    for (index, declaration) in declarations.iter().enumerate() {
        let value = record(
            "decl",
            &[
                ("lowered_name", symbol(&declaration.lowered_name)),
                (
                    "param_names",
                    list(declaration.param_names.iter().map(|v| symbol(v))),
                ),
                (
                    "param_types",
                    list(declaration.param_types.iter().map(ty_value)),
                ),
                (
                    "defaults",
                    list(
                        declaration
                            .defaults
                            .iter()
                            .map(|v| option(v.as_ref().map(checked_const))),
                    ),
                ),
                (
                    "required",
                    list(declaration.required.iter().map(bool::to_string)),
                ),
                (
                    "variadic",
                    option(declaration.variadic.as_ref().map(ty_value)),
                ),
                (
                    "variadic_convention",
                    option(declaration.variadic_convention.map(convention)),
                ),
                (
                    "variadic_index",
                    option(declaration.variadic_index.map(|v| v.to_string())),
                ),
                (
                    "kw_variadic",
                    option(declaration.kw_variadic.as_ref().map(ty_value)),
                ),
                (
                    "kw_variadic_convention",
                    option(declaration.kw_variadic_convention.map(convention)),
                ),
                (
                    "kw_variadic_index",
                    option(declaration.kw_variadic_index.map(|v| v.to_string())),
                ),
                (
                    "positional_only",
                    option(declaration.positional_only.map(|v| v.to_string())),
                ),
                (
                    "keyword_only",
                    option(declaration.keyword_only.map(|v| v.to_string())),
                ),
                (
                    "param_decls",
                    list(declaration.param_decls.iter().map(param_decl)),
                ),
                ("has_receiver", declaration.has_receiver.to_string()),
                (
                    "receiver_convention",
                    option(declaration.receiver_convention.map(convention)),
                ),
                (
                    "param_conventions",
                    list(
                        declaration
                            .param_conventions
                            .iter()
                            .map(|v| option(v.map(convention))),
                    ),
                ),
                ("return_type", ty_value(&declaration.ret_ty)),
                (
                    "returns_reference",
                    declaration.returns_reference.to_string(),
                ),
                ("raises", declaration.raises.to_string()),
                (
                    "error_type",
                    option(declaration.error_ty.as_ref().map(ty_value)),
                ),
                (
                    "ref_params",
                    list(declaration.ref_params.iter().map(bool::to_string)),
                ),
                (
                    "param_writes",
                    list(declaration.param_writes.iter().map(bool::to_string)),
                ),
                (
                    "availability",
                    list(declaration.availability.iter().map(constraint)),
                ),
                (
                    "enclosing",
                    option(declaration.enclosing.as_ref().map(|v| symbol(v))),
                ),
                (
                    "region_binders",
                    list(declaration.region_binders.iter().map(param_decl)),
                ),
            ]
            .into_iter()
            .chain(
                (declaration.inline != InlineLevel::Automatic)
                    .then(|| ("inline", declaration.inline.spelling().to_string())),
            )
            .chain(
                declaration
                    .is_synthesized()
                    .then(|| ("synthesized", "true".to_string())),
            )
            .chain((!declaration.reference_binders.is_empty()).then(|| {
                (
                    "reference_binders",
                    list(declaration.reference_binders.iter().map(|binder| {
                        option(binder.map(|id| positional("origin_param", &id.0.to_string())))
                    })),
                )
            }))
            .collect::<Vec<_>>(),
        );
        write!(output, "    {value}").unwrap();
        writeln!(
            output,
            "{}",
            if index + 1 == declarations.len() {
                ""
            } else {
                ","
            }
        )
        .unwrap();
    }
    writeln!(output, "  ],").unwrap();
}

fn write_functions(
    output: &mut String,
    program: &MirProgram,
    files: &BTreeMap<Option<String>, usize>,
) {
    writeln!(output, "  functions: [").unwrap();
    OP_FILES.with_borrow_mut(|op_files| op_files.clone_from(files));
    for (index, (name, function)) in program.functions.iter().enumerate() {
        write_function(output, name, function, files, 2);
        writeln!(
            output,
            "{}",
            if index + 1 == program.functions.len() {
                ""
            } else {
                ","
            }
        )
        .unwrap();
    }
    writeln!(output, "  ]").unwrap();
}

fn write_function(
    output: &mut String,
    name: &str,
    function: &MirFunction,
    files: &BTreeMap<Option<String>, usize>,
    indent: usize,
) {
    let pad = "  ".repeat(indent);
    writeln!(output, "{pad}  fn {{").unwrap();
    writeln!(output, "{pad}    name: {},", symbol(name)).unwrap();
    writeln!(output, "{pad}    registers: {},", function.n_regs).unwrap();
    writeln!(output, "{pad}    vars: {},", function.n_vars).unwrap();
    writeln!(
        output,
        "{pad}    var_names: {},",
        list(function.var_names.iter().map(|v| symbol(v)))
    )
    .unwrap();
    writeln!(output, "{pad}    params: {},", function.n_params).unwrap();
    if !function.entry_regs.is_empty() {
        writeln!(
            output,
            "{pad}    entry_registers: {},",
            list(function.entry_regs.iter().copied().map(reg_value))
        )
        .unwrap();
    }
    writeln!(
        output,
        "{pad}    param_types: {},",
        list(function.param_types.iter().map(ty_value))
    )
    .unwrap();
    writeln!(
        output,
        "{pad}    owned_params: {},",
        list(function.owned_params.iter().map(bool::to_string))
    )
    .unwrap();
    writeln!(
        output,
        "{pad}    deinit_params: {},",
        list(function.deinit_params.iter().map(bool::to_string))
    )
    .unwrap();
    writeln!(
        output,
        "{pad}    ref_params: {},",
        list(function.ref_params.iter().map(bool::to_string))
    )
    .unwrap();
    writeln!(
        output,
        "{pad}    returns_reference: {},",
        function.returns_reference
    )
    .unwrap();
    if !function.ref_bindings.is_empty() {
        writeln!(
            output,
            "{pad}    ref_bindings: {},",
            list(function.ref_bindings.iter().copied().map(var_value))
        )
        .unwrap();
    }
    let var_types = function
        .var_tys
        .iter()
        .map(|(var, ty)| (*var, ty))
        .collect::<BTreeMap<_, _>>();
    writeln!(
        output,
        "{pad}    var_types: {},",
        list(var_types.into_iter().map(|(var, ty)| record(
            "var_type",
            &[("var", var_value(var)), ("type", ty_value(ty))]
        )))
    )
    .unwrap();
    writeln!(
        output,
        "{pad}    return_type: {},",
        option(function.ret_ty.as_ref().map(ty_value))
    )
    .unwrap();
    writeln!(output, "{pad}    raises: {},", function.raises).unwrap();
    writeln!(
        output,
        "{pad}    error_type: {},",
        option(function.error_ty.as_ref().map(ty_value))
    )
    .unwrap();
    // A raising function's error slot; a nonraising one has none.
    if let Some(slot) = function.error_slot {
        writeln!(output, "{pad}    error_slot: {},", error_slot_value(slot)).unwrap();
    }
    let reg_types = function
        .reg_types
        .iter()
        .map(|(reg, ty)| (*reg, ty))
        .collect::<BTreeMap<_, _>>();
    writeln!(
        output,
        "{pad}    register_types: {},",
        list(reg_types.into_iter().map(|(reg, ty)| record(
            "reg_type",
            &[("reg", format!("%r{reg}")), ("type", ty_value(ty))]
        )))
    )
    .unwrap();
    let locations = (0..function.n_regs).map(|reg| {
        let location = function.spans.0.get(&reg).map(|(span, origin)| {
            let file = files
                .get(&span.source)
                .copied()
                .expect("source files were collected before writing");
            record(
                "loc",
                &[
                    ("file", format!("file{file}")),
                    ("start", span.span.0.to_string()),
                    ("end", span.span.1.to_string()),
                    ("origin", option(origin.map(var_value))),
                ],
            )
        });
        record(
            "reg_loc",
            &[("reg", format!("%r{reg}")), ("location", option(location))],
        )
    });
    writeln!(output, "{pad}    locations: {},", list(locations)).unwrap();
    if !function.removed_params.is_empty() {
        let removed = function.removed_params.iter().map(|id| {
            record(
                "param_id",
                &[("owner", quote(&id.owner)), ("slot", id.slot.to_string())],
            )
        });
        writeln!(output, "{pad}    removed_params: {},", list(removed)).unwrap();
    }
    if !function.callee_removed_params.is_empty() {
        let callees = function.callee_removed_params.iter().map(|(callee, ids)| {
            let params = ids.iter().map(|id| {
                record(
                    "param_id",
                    &[("owner", quote(&id.owner)), ("slot", id.slot.to_string())],
                )
            });
            record(
                "callee_params",
                &[("callee", quote(callee)), ("params", list(params))],
            )
        });
        writeln!(output, "{pad}    callee_removed_params: {},", list(callees)).unwrap();
    }
    if !function.removed_args.is_empty() {
        let removed = function.removed_args.iter().copied().map(var_value);
        writeln!(output, "{pad}    removed_args: {},", list(removed)).unwrap();
    }
    if !function.callee_removed_args.is_empty() {
        let callees = function.callee_removed_args.iter().map(|(callee, slots)| {
            let args = slots.iter().copied().map(var_value);
            record(
                "callee_args",
                &[("callee", quote(callee)), ("args", list(args))],
            )
        });
        writeln!(output, "{pad}    callee_removed_args: {},", list(callees)).unwrap();
    }
    writeln!(output, "{pad}    blocks: [").unwrap();
    write_block(output, &function.body, indent + 3);
    writeln!(output, "{pad}    ]").unwrap();
    write!(output, "{pad}  }}").unwrap();
}

/// A body's one block, spelled as the one-entry block list the text keeps:
/// MLIR prints a region's entry block label only when it has arguments,
/// and the text names it `bb0` throughout.
fn write_block(output: &mut String, block: &MirBlock, indent: usize) {
    let pad = "  ".repeat(indent);
    writeln!(output, "{pad}bb0 {{").unwrap();
    writeln!(output, "{pad}  instructions: [").unwrap();
    for (index, instruction) in block.instrs.iter().enumerate() {
        write!(output, "{pad}    {}", op_value(instruction)).unwrap();
        writeln!(
            output,
            "{}",
            if index + 1 == block.instrs.len() {
                ""
            } else {
                ","
            }
        )
        .unwrap();
    }
    writeln!(output, "{pad}  ],").unwrap();
    writeln!(output, "{pad}  terminator: {}", term_value(&block.term)).unwrap();
    write!(output, "{pad}}}").unwrap();
    writeln!(output).unwrap();
}

thread_local! {
    /// The file table [`op_value`] numbers an op's location against: the
    /// artifact's, which [`write_functions`] sets before it writes a body.
    static OP_FILES: std::cell::RefCell<BTreeMap<Option<String>, usize>> =
        const { std::cell::RefCell::new(BTreeMap::new()) };
}

/// The file of every op location of `block` and its regions.
fn op_sources(block: &MirBlock, sources: &mut BTreeSet<Option<String>>) {
    for op in &block.instrs {
        if let Some(loc) = &op.loc {
            sources.extend(loc.spans().map(|span| span.source.clone()));
        }
        for region in crate::mir::instruction_regions(op) {
            op_sources(region, sources);
        }
    }
}

/// An op: its instruction's record, ending in its location when it has
/// one, as MLIR prints an op's `loc(…)` after it.
fn op_value(op: &MirOp) -> String {
    let instruction = instruction_value(op);
    let Some(loc) = &op.loc else {
        return instruction;
    };
    let location = loc_value(loc);
    if let Some(tag) = instruction.strip_suffix(" {}") {
        return format!("{tag} {{ loc: {location} }}");
    }
    let fields = instruction
        .strip_suffix(" }")
        .expect("an instruction is a record");
    format!("{fields}, loc: {location} }}")
}

/// An op's location: a `loc` record of its span, or, for code inlined at
/// a call, MLIR's `callsite(callee at caller)` as a `callsite` record
/// naming the inlined function.
fn loc_value(loc: &MirLoc) -> String {
    let file = OP_FILES
        .with_borrow(|files| files.get(&loc.span.source).copied())
        .expect("source files were collected before writing");
    let span = record(
        "loc",
        &[
            ("file", format!("file{file}")),
            ("start", loc.span.span.0.to_string()),
            ("end", loc.span.span.1.to_string()),
        ],
    );
    let Some(frame) = &loc.inlined_at else {
        return span;
    };
    record(
        "callsite",
        &[
            ("callee", quote(&frame.callee)),
            ("loc", span),
            ("caller", loc_value(&frame.call)),
        ],
    )
}

#[allow(clippy::too_many_lines, reason = "TODO: split this pass")]
fn instruction_value(instruction: &MirInstr) -> String {
    let tag = instruction_mnemonic(instruction);
    match instruction {
        MirInstr::EstablishLoans {
            reference,
            loans,
            marker,
            dest_interior,
        } => record(
            tag,
            &[
                ("reference", var_value(*reference)),
                ("loans", list(loans.iter().map(loan))),
                ("marker", reg_value(*marker)),
                (
                    "dest_interior",
                    option(dest_interior.as_ref().map(interior_origin)),
                ),
            ],
        ),
        MirInstr::InvalidateInteriors {
            base,
            except,
            include_base_generation,
            marker,
        } => record(
            tag,
            &[
                ("base", interior_origin(base)),
                ("except", option(except.map(var_value))),
                (
                    "include_base_generation",
                    include_base_generation.to_string(),
                ),
                ("marker", reg_value(*marker)),
            ],
        ),
        MirInstr::MakeRef { dest, place } => record(
            tag,
            &[("dest", reg_value(*dest)), ("place", place_value(place))],
        ),
        MirInstr::ReadRef { dest, reference } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("reference", reg_value(*reference)),
            ],
        ),
        MirInstr::LoadIndirect { dest, pack } => record(
            tag,
            &[("dest", reg_value(*dest)), ("pack", reg_value(*pack))],
        ),
        MirInstr::CopyValue {
            dest,
            value,
            constructor,
        }
        | MirInstr::MoveValue {
            dest,
            value,
            constructor,
        } => record(
            tag,
            &with_symbol(
                vec![("dest", reg_value(*dest)), ("value", reg_value(*value))],
                "constructor",
                constructor.as_deref(),
            ),
        ),
        MirInstr::Rebind { dest, value } => record(
            tag,
            &[("dest", reg_value(*dest)), ("value", reg_value(*value))],
        ),
        MirInstr::WriteRef { reference, value } => record(
            tag,
            &[
                ("reference", reg_value(*reference)),
                ("value", reg_value(*value)),
            ],
        ),
        MirInstr::MakeClosure {
            dest,
            function,
            captures,
            captured,
            arguments,
        } => {
            let mut fields = vec![
                ("dest", reg_value(*dest)),
                ("function", symbol(function)),
                (
                    "captures",
                    list(captures.iter().map(|capture| {
                        record("closure_capture", &[("place", place_value(&capture.place))])
                    })),
                ),
            ];
            if !captured.is_empty() {
                fields.push(("captured", list(captured.iter().copied().map(reg_value))));
            }
            fields.push(("arguments", list(arguments.iter().map(ty_arg))));
            record(tag, &fields)
        }
        MirInstr::KeepAlive { var } => record(tag, &[("var", var_value(*var))]),
        MirInstr::Const { dest, k } => record(
            tag,
            &[("dest", reg_value(*dest)), ("value", const_value(k))],
        ),
        MirInstr::ParamListAddress { dest, values } => record(
            tag,
            &[("dest", reg_value(*dest)), ("values", const_value(values))],
        ),
        MirInstr::GlobalConstant { dest, value } => record(
            tag,
            &[("dest", reg_value(*dest)), ("value", const_value(value))],
        ),
        MirInstr::StoreToMem { dest, src } => {
            record(tag, &[("dest", reg_value(*dest)), ("src", reg_value(*src))])
        }
        MirInstr::IsRunInComptimeInterpreter { dest } => record(tag, &[("dest", reg_value(*dest))]),
        MirInstr::SourceLoc {
            dest,
            inline_count,
            location,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("inline_count", const_value(inline_count)),
                ("location", list(location.iter().map(site_value))),
            ],
        ),
        MirInstr::MaterializeLiteral {
            dest,
            value,
            target,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("value", reg_value(*value)),
                ("target", ty_value(target)),
            ],
        ),
        MirInstr::BuiltinCast { dest, value }
        | MirInstr::PointerConvert { dest, value }
        | MirInstr::PointerBitcast { dest, value } => record(
            tag,
            &[("dest", reg_value(*dest)), ("value", reg_value(*value))],
        ),
        MirInstr::ScalarCast {
            dest,
            value,
            target,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("value", reg_value(*value)),
                ("target", target.name().into()),
            ],
        ),
        MirInstr::Pop {
            dest,
            op,
            operands,
            fastmath,
        } => record(
            tag,
            &with_fastmath(
                vec![
                    ("dest", reg_value(*dest)),
                    ("op", op.mnemonic().into()),
                    ("operands", regs(operands)),
                ],
                fastmath.as_ref(),
            ),
        ),
        MirInstr::CallLlvmIntrinsic {
            dest,
            intrinsic,
            has_side_effect,
            args,
            spread,
        } => record(
            tag,
            &[
                ("dest", option(dest.map(reg_value))),
                ("intrinsic", const_value(intrinsic)),
                ("has_side_effect", const_value(has_side_effect)),
                ("args", regs(args)),
                (
                    "spread",
                    option(spread.map(|position| position.to_string())),
                ),
            ],
        ),
        MirInstr::ExternalCall {
            dest,
            symbol: name,
            args,
        } => record(
            tag,
            &[
                ("dest", option(dest.map(reg_value))),
                ("symbol", symbol(name)),
                ("args", regs(args)),
            ],
        ),
        MirInstr::Atomic {
            dest,
            op,
            reference,
            operands,
            ordering,
            failure_ordering,
            syncscope,
        } => record(
            tag,
            &[
                ("dest", option(dest.map(reg_value))),
                ("op", op.mnemonic()),
                ("reference", option(reference.map(reg_value))),
                ("operands", regs(operands)),
                ("ordering", const_value(ordering)),
                (
                    "failure_ordering",
                    option(failure_ordering.as_ref().map(const_value)),
                ),
                ("syncscope", option(syncscope.as_ref().map(const_value))),
            ],
        ),
        MirInstr::UseVar {
            dest,
            var,
            mode,
            constructor,
        } => record(
            tag,
            &with_symbol(
                vec![
                    ("dest", reg_value(*dest)),
                    ("var", var_value(*var)),
                    ("mode", super::use_mode_spelling(*mode).into()),
                ],
                "constructor",
                constructor.as_deref(),
            ),
        ),
        MirInstr::MovePlace { dest, place } => record(
            tag,
            &[("dest", reg_value(*dest)), ("place", place_value(place))],
        ),
        MirInstr::DefVar {
            var,
            src,
            binding_ty,
            in_place,
        } => record(
            tag,
            &[
                ("var", var_value(*var)),
                ("src", reg_value(*src)),
                ("binding_type", option(binding_ty.as_ref().map(ty_value))),
                ("in_place", in_place.to_string()),
            ],
        ),
        MirInstr::UnOp {
            op,
            dest,
            a,
            raises,
        } => record(
            tag,
            &[
                ("op", prefix(*op).into()),
                ("dest", reg_value(*dest)),
                ("a", reg_value(*a)),
                ("raises", option(raises.as_ref().map(raises_value))),
            ],
        ),
        MirInstr::BinOp {
            op,
            dest,
            a,
            b,
            resolved,
            raises,
            refined_bound,
            fastmath,
        } => record(
            tag,
            &with_fastmath(
                with_refined_bound(
                    vec![
                        ("op", infix(*op).into()),
                        ("dest", reg_value(*dest)),
                        ("a", reg_value(*a)),
                        ("b", reg_value(*b)),
                        ("resolved", option(resolved.as_ref().map(|v| symbol(v)))),
                        ("raises", option(raises.as_ref().map(raises_value))),
                    ],
                    refined_bound
                        .as_deref()
                        .map(|bound| bound.traits.as_slice()),
                ),
                fastmath.as_ref(),
            ),
        ),
        MirInstr::Call {
            dest,
            func,
            raises,
            args,
            capture_accesses,
            param_arg_regs,
            receiver,
            instantiated_args,
            spread,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("func", symbol(&func.0)),
                ("raises", option(raises.as_ref().map(raises_value))),
                ("args", regs(args)),
                (
                    "capture_accesses",
                    list(capture_accesses.iter().map(capture_access)),
                ),
                ("param_arg_regs", list(param_arg_regs.iter().map(param_arg))),
                ("receiver", option(receiver.as_ref().map(ty_value))),
                (
                    "instantiated_args",
                    list(instantiated_args.iter().map(ty_arg)),
                ),
                (
                    "spread",
                    option(spread.map(|position| position.to_string())),
                ),
            ],
        ),
        MirInstr::CallIndirect {
            dest,
            callee,
            resolved,
            raises,
            args,
            capture_accesses,
            param_arg_regs,
            param_decls,
            instantiated_contract,
            instantiated_args,
            spread,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("callee", reg_value(*callee)),
                ("resolved", option(resolved.as_ref().map(|v| symbol(v)))),
                ("raises", option(raises.as_ref().map(raises_value))),
                ("args", regs(args)),
                (
                    "capture_accesses",
                    list(capture_accesses.iter().map(capture_access)),
                ),
                ("param_arg_regs", list(param_arg_regs.iter().map(param_arg))),
                ("param_decls", list(param_decls.iter().map(param_decl))),
                (
                    "instantiated_contract",
                    option(instantiated_contract.as_ref().map(ty_value)),
                ),
                (
                    "instantiated_args",
                    list(instantiated_args.iter().map(ty_arg)),
                ),
                (
                    "spread",
                    option(spread.map(|position| position.to_string())),
                ),
            ],
        ),
        MirInstr::MethodCall {
            dest,
            recv,
            method,
            resolved,
            raises,
            reference_result,
            result_adapter,
            args,
            recv_writes,
            receiver_convention,
            capture_accesses,
            param_arg_regs,
            param_decls,
            instantiated_args,
            spread,
            refined_bound,
        } => record(
            tag,
            &with_refined_bound(
                with_symbol(
                    vec![
                        ("dest", reg_value(*dest)),
                        ("recv", reg_value(*recv)),
                        ("method", symbol(method)),
                        ("resolved", option(resolved.as_ref().map(|v| symbol(v)))),
                        ("raises", option(raises.as_ref().map(raises_value))),
                        (
                            "reference_result",
                            option(reference_result.as_deref().map(ref_ty)),
                        ),
                        (
                            "result_adapter",
                            option(
                                result_adapter
                                    .as_deref()
                                    .map(|adapter| result_adapter_value(adapter.kind)),
                            ),
                        ),
                        ("args", regs(args)),
                        ("recv_writes", recv_writes.to_string()),
                        (
                            "receiver_convention",
                            option(receiver_convention.map(convention)),
                        ),
                        (
                            "capture_accesses",
                            list(capture_accesses.iter().map(capture_access)),
                        ),
                        ("param_arg_regs", list(param_arg_regs.iter().map(param_arg))),
                        ("param_decls", list(param_decls.iter().map(param_decl))),
                        (
                            "instantiated_args",
                            list(instantiated_args.iter().map(ty_arg)),
                        ),
                        (
                            "spread",
                            option(spread.map(|position| position.to_string())),
                        ),
                    ],
                    "adapter_constructor",
                    result_adapter
                        .as_deref()
                        .and_then(|adapter| adapter.constructor.as_deref()),
                ),
                refined_bound
                    .as_deref()
                    .map(|bound| bound.traits.as_slice()),
            ),
        ),
        MirInstr::CallParam {
            dest,
            callee,
            recv,
            raises,
            reference_result,
            result_adapter,
            args,
            recv_writes,
            receiver_convention,
            capture_accesses,
            param_arg_regs,
            param_decls,
            instantiated_args,
            spread,
        } => record(
            tag,
            &with_symbol(
                vec![
                    ("dest", reg_value(*dest)),
                    ("callee", witness_value(callee)),
                    ("recv", option(recv.map(reg_value))),
                    ("raises", option(raises.as_ref().map(raises_value))),
                    (
                        "reference_result",
                        option(reference_result.as_deref().map(ref_ty)),
                    ),
                    (
                        "result_adapter",
                        option(
                            result_adapter
                                .as_deref()
                                .map(|adapter| result_adapter_value(adapter.kind)),
                        ),
                    ),
                    ("args", regs(args)),
                    ("recv_writes", recv_writes.to_string()),
                    (
                        "receiver_convention",
                        option(receiver_convention.map(convention)),
                    ),
                    (
                        "capture_accesses",
                        list(capture_accesses.iter().map(capture_access)),
                    ),
                    ("param_arg_regs", list(param_arg_regs.iter().map(param_arg))),
                    ("param_decls", list(param_decls.iter().map(param_decl))),
                    (
                        "instantiated_args",
                        list(instantiated_args.iter().map(ty_arg)),
                    ),
                    (
                        "spread",
                        option(spread.map(|position| position.to_string())),
                    ),
                ],
                "adapter_constructor",
                result_adapter
                    .as_deref()
                    .and_then(|adapter| adapter.constructor.as_deref()),
            ),
        ),
        MirInstr::PointerStorageTake {
            dest,
            pointer,
            index,
            element,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("pointer", reg_value(*pointer)),
                ("index", reg_value(*index)),
                ("element", ty_value(element)),
            ],
        ),
        MirInstr::PointerStorageDestroy {
            dest,
            pointer,
            index,
            element,
            destructor,
        } => record(
            tag,
            &with_symbol(
                vec![
                    ("dest", reg_value(*dest)),
                    ("pointer", reg_value(*pointer)),
                    ("index", reg_value(*index)),
                    ("element", ty_value(element)),
                ],
                "destructor",
                destructor.as_deref(),
            ),
        ),
        MirInstr::GetField { dest, base, field } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("base", reg_value(*base)),
                ("field", symbol(field)),
            ],
        ),
        MirInstr::Index {
            dest,
            base,
            index,
            call,
            intrinsic,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("base", reg_value(*base)),
                ("index", reg_value(*index)),
                ("call", option(call.as_deref().map(subscript_call))),
                (
                    "intrinsic",
                    option(intrinsic.map(|v| super::intrinsic_subscript_spelling(v).into())),
                ),
            ],
        ),
        MirInstr::MultiIndex {
            dest,
            object,
            args,
            call,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("object", reg_value(*object)),
                ("args", list(args.iter().map(subscript_arg))),
                ("call", option(call.as_deref().map(subscript_call))),
            ],
        ),
        MirInstr::MultiSet {
            receiver,
            args,
            value,
            call,
            value_slot,
        } => {
            let mut fields = vec![
                ("receiver", reg_value(*receiver)),
                ("args", list(args.iter().map(subscript_arg))),
                ("value", reg_value(*value)),
                ("call", subscript_call(call)),
            ];
            // The value's position, omitted while it is the last operand.
            fields.extend(value_slot.map(|slot| ("value_slot", slot.to_string())));
            record(tag, &fields)
        }
        MirInstr::Store { place, src } => record(
            tag,
            &[("place", place_value(place)), ("src", reg_value(*src))],
        ),
        MirInstr::StoreRef { place, reference } => record(
            tag,
            &[
                ("place", place_value(place)),
                ("reference", reg_value(*reference)),
            ],
        ),
        MirInstr::LoadPlace { dest, place } => record(
            tag,
            &[("dest", reg_value(*dest)), ("place", place_value(place))],
        ),
        MirInstr::MakeTuple {
            dest,
            elems,
            element_types,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("elems", regs(elems)),
                (
                    "element_types",
                    option(element_types.as_ref().map(|v| list(v.iter().map(ty_value)))),
                ),
            ],
        ),
        MirInstr::MakeStruct { dest, fields } => {
            record(tag, &[("dest", reg_value(*dest)), ("fields", regs(fields))])
        }
        MirInstr::MakeArray { dest, elems } | MirInstr::MakeRefPack { dest, elems } => {
            record(tag, &[("dest", reg_value(*dest)), ("elems", regs(elems))])
        }
        MirInstr::ConcatRefPack { dest, packs } => {
            record(tag, &[("dest", reg_value(*dest)), ("packs", regs(packs))])
        }
        MirInstr::StructConcat { dest, structs } => record(
            tag,
            &[("dest", reg_value(*dest)), ("structs", regs(structs))],
        ),
        MirInstr::ArrayRepeat { dest, value } => record(
            tag,
            &[("dest", reg_value(*dest)), ("value", reg_value(*value))],
        ),
        MirInstr::StructExtract { dest, base, index } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("base", reg_value(*base)),
                ("index", const_value(index)),
            ],
        ),
        MirInstr::ArrayGet { dest, array, index } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("array", reg_value(*array)),
                ("index", const_value(index)),
            ],
        ),
        MirInstr::ArrayReplace {
            dest,
            array,
            value,
            index,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("array", reg_value(*array)),
                ("value", reg_value(*value)),
                ("index", const_value(index)),
            ],
        ),
        MirInstr::ArrayGep { dest, array, index } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("array", reg_value(*array)),
                ("index", reg_value(*index)),
            ],
        ),
        MirInstr::StackAllocation { dest, name } => record(
            tag,
            &with_symbol(vec![("dest", reg_value(*dest))], "name", name.as_deref()),
        ),
        MirInstr::StackAllocLifetimeStart { values }
        | MirInstr::StackAllocLifetimeEnd { values } => record(tag, &[("values", regs(values))]),
        MirInstr::StructGep {
            dest,
            container,
            index,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("container", reg_value(*container)),
                ("index", index_attr(index)),
            ],
        ),
        MirInstr::PopLoad { dest, pointer } => record(
            tag,
            &[("dest", reg_value(*dest)), ("pointer", reg_value(*pointer))],
        ),
        MirInstr::PopStore { value, pointer } => record(
            tag,
            &[
                ("value", reg_value(*value)),
                ("pointer", reg_value(*pointer)),
            ],
        ),
        MirInstr::VariantBitcast {
            dest,
            variant,
            index,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("variant", reg_value(*variant)),
                ("index", index_attr(index)),
            ],
        ),
        MirInstr::VariantDiscrGep { dest, variant } => record(
            tag,
            &[("dest", reg_value(*dest)), ("variant", reg_value(*variant))],
        ),
        MirInstr::MakeVariant {
            dest,
            alternatives,
            index,
            value,
            constructor,
        } => record(
            tag,
            &with_symbol(
                vec![
                    ("dest", reg_value(*dest)),
                    ("alternatives", list(alternatives.iter().map(ty_value))),
                    ("index", index_attr(index)),
                    ("value", reg_value(*value)),
                ],
                "constructor",
                constructor.as_deref(),
            ),
        ),
        MirInstr::VariantIs {
            dest,
            variant,
            index,
        }
        | MirInstr::VariantGet {
            dest,
            variant,
            index,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("variant", reg_value(*variant)),
                ("index", index_attr(index)),
            ],
        ),
        MirInstr::VariantTag { dest, variant } => record(
            tag,
            &[("dest", reg_value(*dest)), ("variant", reg_value(*variant))],
        ),
        MirInstr::VariantTake {
            dest,
            variant,
            index,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("variant", reg_value(*variant)),
                ("index", index_attr(index)),
            ],
        ),
        MirInstr::VariantCopy {
            dest,
            variant,
            index,
            constructor,
        } => record(
            tag,
            &with_symbol(
                vec![
                    ("dest", reg_value(*dest)),
                    ("variant", reg_value(*variant)),
                    ("index", index_attr(index)),
                ],
                "constructor",
                constructor.as_deref(),
            ),
        ),
        MirInstr::MakeSimd {
            dest,
            dtype,
            width,
            elems,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("dtype", simd_dtype_slot(dtype)),
                ("width", simd_width_slot(width)),
                ("elems", regs(elems)),
            ],
        ),
        MirInstr::SimdCast {
            dest,
            value,
            dtype,
            width,
            fastmath,
        } => record(
            tag,
            &with_fastmath(
                vec![
                    ("dest", reg_value(*dest)),
                    ("value", reg_value(*value)),
                    ("dtype", simd_dtype_slot(dtype)),
                    ("width", simd_width_slot(width)),
                ],
                fastmath.as_ref(),
            ),
        ),
        MirInstr::SimdBitcast {
            dest,
            value,
            dtype,
            width,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("value", reg_value(*value)),
                ("dtype", simd_dtype_slot(dtype)),
                ("width", simd_width_slot(width)),
            ],
        ),
        MirInstr::SimdShuffle {
            dest,
            value,
            other,
            mask,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("value", reg_value(*value)),
                ("other", option(other.map(reg_value))),
                ("mask", lane_mask(mask)),
            ],
        ),
        MirInstr::Select {
            dest,
            condition,
            on_true,
            on_false,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("condition", reg_value(*condition)),
                ("on_true", reg_value(*on_true)),
                ("on_false", reg_value(*on_false)),
            ],
        ),
        MirInstr::SimdSelect {
            dest,
            mask,
            on_true,
            on_false,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("mask", reg_value(*mask)),
                ("on_true", reg_value(*on_true)),
                ("on_false", reg_value(*on_false)),
            ],
        ),
        MirInstr::SimdExtract { dest, value, index } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("value", reg_value(*value)),
                ("index", reg_value(*index)),
            ],
        ),
        MirInstr::SimdInsert {
            dest,
            value,
            element,
            index,
        } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("value", reg_value(*value)),
                ("element", reg_value(*element)),
                ("index", reg_value(*index)),
            ],
        ),
        MirInstr::SimdReduce { dest, value, op } => record(
            tag,
            &[
                ("dest", reg_value(*dest)),
                ("value", reg_value(*value)),
                ("op", op.mnemonic().into()),
            ],
        ),
        MirInstr::Try {
            label,
            results,
            body,
            handlers,
            else_args,
            orelse,
        } => {
            let first = handlers.first();
            let mut fields = vec![
                ("label", try_label(*label)),
                (
                    "error",
                    option(first.and_then(|handler| handler.error.map(error_slot_value))),
                ),
                ("results", regs(results)),
                ("body", region_value(body)),
                (
                    "handler_arguments",
                    regs(first.map_or(&[][..], |handler| &handler.args)),
                ),
                (
                    "handler",
                    option(first.map(|handler| region_value(&handler.block))),
                ),
            ];
            if handlers.len() > 1 {
                fields.push((
                    "extra_handlers",
                    list(handlers[1..].iter().map(|handler| {
                        record(
                            "handler",
                            &[
                                ("error", option(handler.error.map(error_slot_value))),
                                ("arguments", regs(&handler.args)),
                                ("region", region_value(&handler.block)),
                            ],
                        )
                    })),
                ));
            }
            fields.push(("else_arguments", regs(else_args)));
            fields.push(("orelse", option(orelse.as_deref().map(region_value))));
            record(tag, &fields)
        }
        MirInstr::If {
            results,
            cond,
            then,
            elifs,
            else_args,
            orelse,
        } => record(
            tag,
            &[
                ("results", list(results.iter().map(|v| reg_value(*v)))),
                ("condition", reg_value(*cond)),
                ("then", region_value(then)),
                (
                    "elifs",
                    list(elifs.iter().map(|elif| {
                        record(
                            "elif",
                            &[
                                ("condition_arguments", regs(&elif.cond_args)),
                                ("condition", region_value(&elif.cond)),
                                ("then_arguments", regs(&elif.then_args)),
                                ("then", region_value(&elif.then)),
                            ],
                        )
                    })),
                ),
                ("else_arguments", regs(else_args)),
                ("else", region_value(orelse)),
            ],
        ),
        MirInstr::Loop {
            label,
            operands,
            args,
            results,
            body,
        } => record(
            tag,
            &[
                ("results", list(results.iter().map(|v| reg_value(*v)))),
                ("label", option(label.map(loop_label))),
                ("operands", list(operands.iter().map(|v| reg_value(*v)))),
                ("arguments", list(args.iter().map(|v| reg_value(*v)))),
                ("body", region_value(body)),
            ],
        ),
        MirInstr::ComptimeIf {
            results,
            values,
            arms,
            orelse,
        } => record(
            tag,
            &[
                ("results", list(results.iter().map(|v| reg_value(*v)))),
                ("values", list(values.iter().map(const_value))),
                ("arms", list(arms.iter().map(region_value))),
                ("else", region_value(orelse)),
            ],
        ),
        MirInstr::ComptimeFor {
            binder,
            source,
            operands,
            args,
            results,
            body,
            orelse,
        } => {
            let mut fields = vec![("results", regs(results)), ("binder", binder_ref(binder))];
            fields.extend(sequence_fields(source));
            fields.extend([
                ("operands", regs(operands)),
                ("arguments", regs(args)),
                ("body", region_value(body)),
                ("else", region_value(orelse)),
            ]);
            record(tag, &fields)
        }
        MirInstr::ComptimeAssert {
            value,
            message,
            spliced,
        } => {
            let mut fields = vec![
                ("value", const_value(value)),
                ("message", option(message.as_ref().map(const_value))),
            ];
            if *spliced {
                fields.push(("spliced", "true".into()));
            }
            record(tag, &fields)
        }
        MirInstr::Match {
            results,
            cases,
            else_args,
            orelse,
        } => record(
            tag,
            &[
                ("results", regs(results)),
                (
                    "cases",
                    list(cases.iter().map(|case| {
                        record(
                            "case",
                            &[
                                ("arguments", regs(&case.args)),
                                ("body", region_value(&case.body)),
                            ],
                        )
                    })),
                ),
                ("else_arguments", regs(else_args)),
                ("else", region_value(orelse)),
            ],
        ),
        MirInstr::Drop { reg, destructor } => record(
            tag,
            &with_symbol(
                vec![("reg", reg_value(*reg))],
                "destructor",
                destructor.as_deref(),
            ),
        ),
        MirInstr::DeclareVar { var } | MirInstr::ConsumeVar { var } => {
            record(tag, &[("var", var_value(*var))])
        }
        MirInstr::DropVar { var, destructor } => record(
            tag,
            &with_symbol(
                vec![("var", var_value(*var))],
                "destructor",
                destructor.as_deref(),
            ),
        ),
        MirInstr::DropPlace { place, destructor } => record(
            tag,
            &with_symbol(
                vec![("place", place_value(place))],
                "destructor",
                destructor.as_deref(),
            ),
        ),
        MirInstr::MarkInitialized { place } | MirInstr::MarkDestroyed { place } => {
            record(tag, &[("place", place_value(place))])
        }
        MirInstr::Unsupported(message) => record(tag, &[("message", quote(message))]),
    }
}

fn term_value(term: &MirTerm) -> String {
    let tag = terminator_mnemonic(term);
    match term {
        MirTerm::Return(value) => record(tag, &[("value", option(value.map(reg_value)))]),
        MirTerm::Unreachable | MirTerm::ErrorReturn => record(tag, &[]),
        MirTerm::TryRaise {
            label,
            handler,
            values,
        } => {
            let mut fields = vec![("label", try_label(*label))];
            if *handler != 0 {
                fields.push(("handler", handler.to_string()));
            }
            fields.push(("values", regs(values)));
            record(tag, &fields)
        }
        MirTerm::Yield(values)
        | MirTerm::TryYield(values)
        | MirTerm::ComptimeYield(values)
        | MirTerm::MatchNext(values)
        | MirTerm::MatchComplete(values)
        | MirTerm::ComptimeBreak(values)
        | MirTerm::ComptimeContinue(values) => record(
            tag,
            &[("values", list(values.iter().map(|v| reg_value(*v))))],
        ),
        MirTerm::ElifCond { cond, values } => record(
            tag,
            &[("condition", reg_value(*cond)), ("values", regs(values))],
        ),
        MirTerm::Break { label, values } | MirTerm::Continue { label, values } => record(
            tag,
            &[
                ("label", option(label.map(loop_label))),
                ("values", list(values.iter().map(|v| reg_value(*v)))),
            ],
        ),
    }
}

/// A `comptime for` source's fields.
fn sequence_fields(source: &ComptimeSequence) -> Vec<(&'static str, String)> {
    vec![
        ("initial", param_expr(&source.initial)),
        ("has_next", param_expr(&source.has_next)),
        ("next_iter", param_expr(&source.next_iter)),
        ("next_value", param_expr(&source.next_value)),
    ]
}

/// A lifecycle site's fields: its operands, then the `destructor` a drop or
/// the `constructor` (a result adapter's `adapter_constructor`) a copy or
/// move names, omitted when it names none.
fn with_symbol<'a>(
    mut fields: Vec<(&'a str, String)>,
    key: &'a str,
    member: Option<&str>,
) -> Vec<(&'a str, String)> {
    fields.extend(member.map(|member| (key, symbol(member))));
    fields
}

/// A call's fields, then the `refined_bound` it was selected through,
/// omitted while it records none.
fn with_refined_bound<'a>(
    mut fields: Vec<(&'a str, String)>,
    bound: Option<&[String]>,
) -> Vec<(&'a str, String)> {
    fields
        .extend(bound.map(|bound| ("refined_bound", list(bound.iter().map(|name| symbol(name))))));
    fields
}

/// An op's fields, then its `fastmath` flag constant, omitted while it
/// has none.
fn with_fastmath<'a>(
    mut fields: Vec<(&'a str, String)>,
    fastmath: Option<&Const>,
) -> Vec<(&'a str, String)> {
    fields.extend(fastmath.map(|flag| ("fastmath", const_value(flag))));
    fields
}

fn loop_label(label: LoopLabel) -> String {
    format!("loop{}", label.0)
}

fn try_label(label: TryLabel) -> String {
    format!("try{}", label.0)
}

/// A region's one block, spelled as a one-entry block list, as
/// [`write_block`] spells a body's.
fn region_value(block: &MirBlock) -> String {
    list(std::iter::once(record(
        "bb0",
        &[
            ("instructions", list(block.instrs.iter().map(op_value))),
            ("terminator", term_value(&block.term)),
        ],
    )))
}

fn projection_value(projection: &Proj) -> String {
    match projection {
        Proj::Field(v) => positional("field", &symbol(v)),
        Proj::Index(v) => positional("index", &reg_value(*v)),
        Proj::ConstIndex(v) => positional("const_index", &v.to_string()),
        Proj::Variant(v) => positional("variant", &index_attr(v)),
        Proj::Rebind => "rebind".into(),
        Proj::FieldAt(index) => positional("field_at", &positional("ct_expr", &param_expr(index))),
    }
}
fn loan(value: &MirLoan) -> String {
    record(
        "loan",
        &[
            ("place", place_value(&value.place)),
            ("mutable", value.mutable.to_string()),
            (
                "interior",
                option(value.interior.as_ref().map(interior_origin)),
            ),
            ("shared", value.shared.to_string()),
            ("setup", value.setup.to_string()),
        ],
    )
}
fn interior_origin(value: &MirInteriorOrigin) -> String {
    record(
        "interior_origin",
        &[
            ("root", var_value(value.root)),
            ("path", list(value.path.iter().map(origin_seg))),
        ],
    )
}
fn capture_access(value: &MirCaptureAccess) -> String {
    record(
        "capture_access",
        &[
            ("root", var_value(value.root)),
            ("path", list(value.path.iter().map(origin_seg))),
            ("access", capture_access_kind(value.access).into()),
        ],
    )
}
fn parameterized_associated_type(
    value: &mojito_checked::declaration::ParameterizedAssociatedType,
) -> String {
    use mojito_checked::declaration::AssociatedParameter;
    record(
        "parameterized_associated_type",
        &[
            ("name", symbol(&value.name)),
            (
                "params",
                list(value.params.iter().map(|param| match param {
                    AssociatedParameter::Type(binder) => {
                        positional("type_param", &binder_ref(binder))
                    }
                    AssociatedParameter::Value(binder) => {
                        positional("value_param", &binder_ref(binder))
                    }
                    AssociatedParameter::Origin(id) => {
                        positional("origin_param", &id.0.to_string())
                    }
                })),
            ),
            ("type", ty_value(&value.template)),
        ],
    )
}
fn parameterized_associated_value(
    value: &mojito_checked::declaration::ParameterizedAssociatedValue,
) -> String {
    record(
        "parameterized_associated_value",
        &[
            ("name", symbol(&value.name)),
            ("params", list(value.params.iter().map(param_decl))),
            ("value", param_expr(&value.body)),
        ],
    )
}
fn binder_ref(value: &mojito_types::param_expr::ParamRef) -> String {
    record(
        "binder",
        &[
            ("owner", quote(&value.id.owner)),
            ("slot", value.id.slot.to_string()),
            ("name", symbol(&value.name)),
        ],
    )
}
fn param_arg(value: &MirParamArg) -> String {
    record(
        "param_arg",
        &[
            ("name", option(value.name.as_ref().map(|v| symbol(v)))),
            ("value", option(value.value.map(reg_value))),
            ("expr", option(value.expr.as_ref().map(param_expr))),
        ],
    )
}
fn subscript_arg(value: &MirSubscriptArg) -> String {
    match value {
        MirSubscriptArg::Index(v) => positional("index", &reg_value(*v)),
    }
}

fn subscript_call(value: &MirSubscriptCall) -> String {
    let mut fields = vec![
        ("target", symbol(&value.target)),
        ("raises", option(value.raises.as_ref().map(raises_value))),
        ("result_type", ty_value(&value.result_ty)),
        (
            "receiver_requires_place",
            value.receiver_requires_place.to_string(),
        ),
        (
            "receiver_convention",
            option(value.receiver_convention.map(convention)),
        ),
        ("arguments", list(value.arguments.iter().map(call_argument))),
        (
            "capture_accesses",
            list(value.capture_accesses.iter().map(capture_access)),
        ),
        (
            "reference_result",
            option(value.reference_result.as_ref().map(ref_ty)),
        ),
        (
            "param_arg_regs",
            list(value.param_arg_regs.iter().map(param_arg)),
        ),
        (
            "param_decls",
            list(value.param_decls.iter().map(param_decl)),
        ),
    ];
    // The application, omitted while it is empty: an accessor declaring no
    // binder, or a call naming an instance.
    if !value.instantiated_args.is_empty() {
        fields.push((
            "instantiated_args",
            list(value.instantiated_args.iter().map(ty_arg)),
        ));
    }
    record(
        "subscript_call",
        &with_refined_bound(fields, value.refined_bound.as_deref()),
    )
}
fn call_argument(value: &CheckedCallArgument) -> String {
    let mut fields = vec![
        ("source", call_argument_source(value.source)),
        ("parameter_type", ty_value(&value.parameter_ty)),
        ("requires_place", value.requires_place.to_string()),
        ("convention", option(value.convention.map(convention))),
    ];
    if value.by_address {
        fields.push(("by_address", "true".into()));
    }
    record("call_argument", &fields)
}
fn call_argument_source(source: CheckedCallArgumentSource) -> String {
    match source {
        CheckedCallArgumentSource::Positional(v) => positional("positional", &v.to_string()),
        CheckedCallArgumentSource::Keyword(v) => positional("keyword", &v.to_string()),
        CheckedCallArgumentSource::Default => "default".into(),
    }
}
/// A `call.param`'s callee, upstream's `#kgen.get_witness<T, @Trait,
/// "name">`.
fn witness_value(value: &MirWitness) -> String {
    record(
        "get_witness",
        &[
            ("type", ty_value(&value.ty)),
            ("trait", symbol(&value.trait_name)),
            ("requirement", symbol(&value.requirement)),
        ],
    )
}
fn raises_value(value: &Raises) -> String {
    record(
        "raises",
        &[
            ("type", ty_value(&value.ty)),
            ("flag", reg_value(value.flag)),
            ("error", error_slot_value(value.error)),
        ],
    )
}
fn result_adapter_value(value: CheckedResultAdapter) -> String {
    match value {
        CheckedResultAdapter::CopyIteratorReference => "copy_iterator_reference".into(),
    }
}

fn ty_value(ty: &Ty) -> String {
    match ty.kind() {
        kind if let Some(scalar) = ScalarKind::of(kind).filter(|scalar| scalar.ty().is_some()) => {
            scalar.name().into()
        }
        TyKind::None => "None".into(),
        TyKind::Never => "Never".into(),
        TyKind::Infer => "Infer".into(),
        TyKind::TypeType => "TypeType".into(),
        TyKind::KgenString => "KgenString".into(),
        TyKind::PopIntLiteral => "PopIntLiteral".into(),
        TyKind::PopFloatLiteral => "PopFloatLiteral".into(),
        TyKind::KgenDeferred => "KgenDeferred".into(),
        TyKind::LitOriginSet => "lit_origin_set".into(),
        TyKind::KgenTarget => "KgenTarget".into(),
        TyKind::Index => "index".into(),
        TyKind::I1 => "i1".into(),
        TyKind::Ui8 => "ui8".into(),
        TyKind::KgenDtype => "kgen_dtype".into(),
        TyKind::SelfType => "Self".into(),
        TyKind::Func(func) => {
            let FuncTy {
                environment,
                params,
                names,
                ret,
                required,
                variadic,
                kw_variadic,
                positional_only,
                keyword_only,
                raises,
                error,
                conventions,
                ref_params,
                ref_return,
                transfers,
            } = &**func;
            callable_type(
                "func",
                environment,
                &[],
                params,
                names,
                ret,
                required,
                variadic.as_ref(),
                kw_variadic.as_ref(),
                *positional_only,
                *keyword_only,
                *raises,
                error.as_ref(),
                conventions,
                ref_params,
                ref_return.as_deref(),
                transfers,
            )
        }
        TyKind::GenericFunc(generic) => {
            let GenericFuncTy {
                decls,
                func:
                    FuncTy {
                        environment,
                        params,
                        names,
                        ret,
                        required,
                        variadic,
                        kw_variadic,
                        positional_only,
                        keyword_only,
                        raises,
                        error,
                        conventions,
                        ref_params,
                        ref_return,
                        transfers,
                    },
            } = &**generic;
            callable_type(
                "generic_func",
                environment,
                decls,
                params,
                names,
                ret,
                required,
                variadic.as_ref(),
                kw_variadic.as_ref(),
                *positional_only,
                *keyword_only,
                *raises,
                error.as_ref(),
                conventions,
                ref_params,
                ref_return.as_deref(),
                transfers,
            )
        }
        TyKind::Overload(values) => positional("overload", &list(values.iter().map(ty_value))),
        TyKind::Generator(generator) => record(
            "generator",
            &[
                ("params", list(generator.params.iter().map(param_decl))),
                ("result", ty_value(&generator.result)),
            ],
        ),
        TyKind::Param {
            binder,
            bounds,
            callable_bound,
            trait_param,
        } => {
            let mut entries = vec![
                ("owner", quote(&binder.id.owner)),
                ("slot", binder.id.slot.to_string()),
                ("name", symbol(&binder.name)),
                ("bounds", list(bounds.iter().map(|v| symbol(v)))),
                (
                    "callable_bound",
                    option(callable_bound.as_ref().map(ty_value)),
                ),
            ];
            // Schema 1.231 names an existential's trait-valued bound,
            // written only when it has one.
            if let Some(trait_param) = trait_param {
                entries.push(("trait_param", binder_ref(trait_param)));
            }
            record("param", &entries)
        }
        TyKind::Assoc { base, name, args } => record(
            "assoc",
            &[
                ("base", ty_value(base)),
                ("member", symbol(name)),
                ("arguments", list(args.iter().map(ty_arg))),
            ],
        ),
        TyKind::Dependent(dependent) => {
            let DependentType::Parameter(expr) = dependent;
            positional("dependent_parameter", &param_expr(expr))
        }
        // A `SIMD` application keeps its compact record. A symbolic slot is
        // spelled as its parameter expression; the verifier keeps one out of
        // every artifact, so the form only serves lossless round trips.
        kind if let Some((dtype, width)) = kind.as_simd() => record(
            "simd",
            &[
                ("dtype", simd_dtype_slot(&dtype)),
                ("width", simd_width_slot(&width)),
            ],
        ),
        // A pointer keeps its compact record: its element and its `origin`
        // and `mut` arguments, as `Pointer[mut, T, origin]` spells them.
        kind if let Some(reference) = kind.pointer_lit_ref() => record(
            "pointer",
            &with_address_space(
                vec![
                    ("element", ty_value(&reference.referent)),
                    ("origin", origin(&reference.origin)),
                    ("mutability", mutability_value(&reference.mutability)),
                ],
                &reference.address_space,
            ),
        ),
        TyKind::Struct(name, args) => record(
            "struct_type",
            &[
                ("name", symbol(name)),
                ("arguments", list(args.iter().map(ty_arg))),
            ],
        ),
        TyKind::KgenSimd { dtype, width } => record(
            "kgen_simd",
            &[
                ("dtype", simd_dtype_slot(dtype)),
                ("width", simd_width_slot(width)),
            ],
        ),
        TyKind::KgenAddressSimd { width } => {
            record("kgen_address_simd", &[("width", simd_width_slot(width))])
        }
        TyKind::ComptimeList(value) => positional("comptime_list", &ty_value(value)),
        TyKind::ParamList(value) => positional("param_list", &ty_value(value)),
        TyKind::AnyStruct(value) => positional("any_struct", &ty_value(value)),
        TyKind::AnyTrait(traits) => {
            positional("any_trait", &list(traits.iter().map(|v| symbol(v))))
        }
        TyKind::Trait(traits) => positional("trait_type", &list(traits.iter().map(|v| symbol(v)))),
        TyKind::Tuple(values) => positional("tuple", &list(values.iter().map(ty_value))),
        TyKind::PopArray { size, element } => record(
            "pop_array",
            &[
                ("size", array_size_slot(size)),
                ("element", ty_value(element)),
            ],
        ),
        TyKind::LitOrigin(mutability) => record(
            "lit_origin",
            &[("mutable", lit_origin_mut_slot(mutability))],
        ),
        TyKind::RuntimePack(values) => {
            positional("runtime_pack", &list(values.iter().map(ty_value)))
        }
        TyKind::VariadicPack(value) => positional("variadic_pack", &ty_value(value)),
        TyKind::Variant(values) => positional("variant", &list(values.iter().map(ty_value))),
        TyKind::KgenPointer {
            element,
            address_space,
        } => record(
            "kgen_pointer",
            &with_address_space(vec![("element", ty_value(element))], address_space),
        ),
        TyKind::LitRefPack {
            elements,
            origin: pack_origin,
            mutability,
        } => record(
            "lit_ref_pack",
            &[
                ("elements", list(elements.iter().map(ty_value))),
                ("origin", origin(pack_origin)),
                ("mutability", mutability_value(mutability)),
            ],
        ),
        TyKind::Ref(value) => ref_ty(value),
    }
}

#[allow(clippy::too_many_arguments)]
fn callable_type(
    tag: &str,
    environment: &CallableEnvironment,
    decls: &[ParamDecl],
    params: &[Ty],
    names: &[String],
    ret: &Ty,
    required: &[bool],
    variadic: Option<&Ty>,
    kw_variadic: Option<&Ty>,
    positional_only: Option<usize>,
    keyword_only: Option<usize>,
    raises: bool,
    error: Option<&Ty>,
    conventions: &[Option<ArgConvention>],
    ref_params: &[Option<RefSig>],
    ref_return: Option<&RefSig>,
    transfers: &mojito_checked::checked::TransferSet,
) -> String {
    record(
        tag,
        &[
            ("environment", environment_value(environment)),
            ("param_decls", list(decls.iter().map(param_decl))),
            ("params", list(params.iter().map(ty_value))),
            ("names", list(names.iter().map(|v| symbol(v)))),
            ("return_type", ty_value(ret)),
            ("required", list(required.iter().map(bool::to_string))),
            ("variadic", option(variadic.map(ty_value))),
            ("kw_variadic", option(kw_variadic.map(ty_value))),
            (
                "positional_only",
                option(positional_only.map(|v| v.to_string())),
            ),
            ("keyword_only", option(keyword_only.map(|v| v.to_string()))),
            ("raises", raises.to_string()),
            ("error_type", option(error.map(ty_value))),
            (
                "conventions",
                list(conventions.iter().map(|v| option(v.map(convention)))),
            ),
            (
                "ref_params",
                list(ref_params.iter().map(|v| option(v.as_ref().map(ref_sig)))),
            ),
            ("ref_return", option(ref_return.map(ref_sig))),
            ("transfers", transfer_set(transfers)),
        ],
    )
}

fn transfer_set(value: &mojito_checked::checked::TransferSet) -> String {
    list(value.iter().map(|effect| {
        record(
            "transfer",
            &[
                ("dest", sig_origin(&effect.dest)),
                ("src", sig_origin(&effect.src)),
                ("src_is_place", effect.src_is_place.to_string()),
                ("mutable", effect.mutable.to_string()),
            ],
        )
    }))
}

fn ty_arg(value: &TyArg) -> String {
    match value {
        TyArg::Ty(v) => positional("type_arg", &ty_value(v)),
        // A type node is written as its type, closed or not, a constant
        // its value alone spells the type of as its value, and any other
        // node, a constant keeping its declared type included, as its
        // expression.
        TyArg::Val(v) => positional(
            "value_arg",
            &match (v.as_type(), v.as_constant()) {
                (Some(ty), _) => positional("ct_type", &ty_value(ty)),
                (None, Some(constant)) if *v.meta() == MetaTy::of_value(constant) => {
                    ct_value(constant)
                }
                (None, _) => positional("ct_expr", &param_expr(v)),
            },
        ),
        TyArg::Origin(v, OriginKind::Origin) => positional("origin_arg", &origin(v)),
        TyArg::Origin(v, OriginKind::Set) => positional("origin_set_arg", &origin(v)),
    }
}
fn param_decl(value: &ParamDecl) -> String {
    match value {
        ParamDecl::Type {
            id,
            name,
            bounds,
            trait_param,
            callable_bound,
            default,
            infer_only,
            keyword_only,
            variadic,
            constraints,
        } => record(
            "type_param",
            &keyword_only_field(
                vec![
                    ("owner", quote(&id.owner)),
                    ("slot", id.slot.to_string()),
                    ("name", symbol(name)),
                    ("bounds", list(bounds.iter().map(|v| symbol(v)))),
                    ("trait_param", option(trait_param.as_ref().map(binder_ref))),
                    (
                        "callable_bound",
                        option(callable_bound.as_ref().map(ty_value)),
                    ),
                    ("default", option(default.as_ref().map(ty_value))),
                    ("infer_only", infer_only.to_string()),
                    ("variadic", variadic.to_string()),
                    ("constraints", list(constraints.iter().map(constraint))),
                ],
                *keyword_only,
            ),
        ),
        ParamDecl::Value {
            id,
            name,
            ty,
            default,
            callable_default,
            infer_only,
            keyword_only,
            variadic,
            constraints,
        } => record(
            "value_param",
            &keyword_only_field(
                vec![
                    ("owner", quote(&id.owner)),
                    ("slot", id.slot.to_string()),
                    ("name", symbol(name)),
                    ("type", ty_value(ty)),
                    ("default", option(default.as_ref().map(param_expr))),
                    (
                        "callable_default",
                        option(callable_default.as_ref().map(callable_default_value)),
                    ),
                    ("infer_only", infer_only.to_string()),
                    ("variadic", variadic.to_string()),
                    ("constraints", list(constraints.iter().map(constraint))),
                ],
                *keyword_only,
            ),
        ),
        ParamDecl::Origin {
            id,
            name,
            origin,
            mutability,
            infer_only,
            keyword_only,
            lit,
            mlir_origin,
        } => {
            let mut fields = vec![
                ("owner", quote(&id.owner)),
                ("slot", id.slot.to_string()),
                ("name", symbol(name)),
                ("origin", origin.0.to_string()),
                ("mutability", origin_mutability(mutability)),
                ("infer_only", infer_only.to_string()),
            ];
            if *lit {
                fields.push(("lit", "true".into()));
            }
            if let Some(raw) = mlir_origin {
                fields.push(("mlir_origin", raw.0.to_string()));
            }
            record("origin_binder", &keyword_only_field(fields, *keyword_only))
        }
    }
}

/// A binder record's `fields`, with `keyword_only: true` after them for a
/// binder only a keyword argument binds (schema 1.260).
fn keyword_only_field(
    mut fields: Vec<(&'static str, String)>,
    keyword_only: bool,
) -> Vec<(&'static str, String)> {
    if keyword_only {
        fields.push(("keyword_only", "true".into()));
    }
    fields
}

fn origin_mutability(value: &OriginMutability) -> String {
    match value {
        OriginMutability::Fixed(mutable) => positional("mut_fixed", &mutable.to_string()),
        OriginMutability::Binder(binder) => positional("mut_binder", &binder_ref(binder)),
        OriginMutability::Set => "origin_set".into(),
    }
}

fn comparison(tag: &str, left: &ConstraintOperand, right: &ConstraintOperand) -> String {
    record(
        tag,
        &[
            ("left", constraint_operand(left)),
            ("right", constraint_operand(right)),
        ],
    )
}

fn logical(tag: &str, left: &GenericConstraint, right: &GenericConstraint) -> String {
    record(
        tag,
        &[("left", constraint(left)), ("right", constraint(right))],
    )
}

fn constraint_operand(value: &ConstraintOperand) -> String {
    match value {
        ConstraintOperand::Param(value) => positional("operand_param", &binder_ref(value)),
        ConstraintOperand::Value(value) => positional("operand_value", &ct_value(value)),
        ConstraintOperand::Type(value) => positional("operand_type", &ty_value(value)),
        ConstraintOperand::PackLength(value) => {
            positional("operand_pack_length", &constraint_operand(value))
        }
        ConstraintOperand::Values(value) => {
            positional("operand_values", &constraint_operand(value))
        }
        ConstraintOperand::Expr(value) => positional("operand_expr", &param_expr(value)),
    }
}

fn pack_predicate(value: &PackPredicateRef) -> String {
    match value {
        PackPredicateRef::Trivial(value) => positional("predicate_trivial", lifecycle(*value)),
        PackPredicateRef::Alias(value) => positional("predicate_alias", &symbol(value)),
    }
}

const fn lifecycle(value: TrivialLifecycle) -> &'static str {
    match value {
        TrivialLifecycle::Movable => "movable",
        TrivialLifecycle::Copyable => "copyable",
        TrivialLifecycle::Deinitable => "deinitable",
    }
}

fn callable_default_value(value: &CallableDefault) -> String {
    match value {
        CallableDefault::Symbol(v) if v.is_bare() => {
            positional("default_symbol", &symbol(&v.symbol))
        }
        CallableDefault::Symbol(v) => record(
            "default_symbol",
            &[
                ("function", symbol(&v.symbol)),
                ("arguments", list(v.arguments.iter().map(ty_arg))),
            ],
        ),
        CallableDefault::Parameter(v) => positional("default_parameter", &binder_ref(v)),
        CallableDefault::If {
            condition,
            then_value,
            else_value,
        } => record(
            "default_if",
            &[
                ("condition", param_expr(condition)),
                ("then_value", callable_default_value(then_value)),
                ("else_value", callable_default_value(else_value)),
            ],
        ),
    }
}

fn const_value(value: &Const) -> String {
    match value {
        Const::Int(v) => positional("int", &v.to_string()),
        Const::Float(v) => positional("float", &format!("{:016x}", v.to_bits())),
        Const::IntLiteral(v) => positional("int_literal", &v.to_string()),
        Const::FloatLiteral(v) => positional("float_literal", &v.to_string()),
        Const::Bool(v) => positional("bool", &v.to_string()),
        Const::Str(v) => positional("string", &quote(v)),
        Const::Function(v) => positional("function", &symbol(v)),
        Const::FunctionInstance {
            function,
            arguments,
            receiver,
        } => record(
            "function_instance",
            &[
                ("function", symbol(function)),
                ("arguments", list(arguments.iter().map(ty_arg))),
                ("receiver", option(receiver.as_ref().map(ty_value))),
            ],
        ),
        Const::Dtype(v) => positional("dtype", v.name()),
        Const::None => "none".into(),
        Const::Param(v) => positional("param", &param_expr(v)),
        Const::Value(v) => positional("value", &ct_value(v)),
        Const::UninitMem => "uninitmem".into(),
    }
}
fn checked_const(value: &CheckedConst) -> String {
    match value {
        CheckedConst::Int(v) => positional("checked_int", &v.to_string()),
        CheckedConst::Float(v) => positional("checked_float", &v.to_string()),
        CheckedConst::Bool(v) => positional("checked_bool", &v.to_string()),
        CheckedConst::String(v) => positional("checked_string", &quote(v)),
        CheckedConst::None => "checked_none".into(),
        CheckedConst::Construct {
            target,
            arg,
            parameter,
            instantiated_args,
        } => {
            let mut fields = vec![("target", quote(target)), ("arg", checked_const(arg))];
            if let Some(parameter) = parameter {
                fields.push(("parameter", ty_value(parameter)));
            }
            if !instantiated_args.is_empty() {
                fields.push(("arguments", list(instantiated_args.iter().map(ty_arg))));
            }
            record("checked_construct", &fields)
        }
        CheckedConst::Evaluate {
            function,
            arguments,
        } if arguments.is_empty() => positional("checked_evaluate", &quote(function)),
        CheckedConst::Evaluate {
            function,
            arguments,
        } => record(
            "checked_evaluate",
            &[
                ("function", quote(function)),
                ("arguments", list(arguments.iter().map(ty_arg))),
            ],
        ),
    }
}
/// A parameter expression in schema 1.1's typed structural form. Operands
/// print in canonical order, references by binder owner and slot (or by
/// signature depth and index); no address or process-local key is written.
/// A vector's lane dtype: the dtype's name, or `ct_expr(...)` while the slot
/// is a parameter expression (the `simd` type record and the SIMD
/// instructions spell it alike).
fn simd_dtype_slot(dtype: &mojito_types::types::SimdDtype) -> String {
    match dtype {
        mojito_types::types::SimdDtype::Known(dtype) => dtype.name().into(),
        mojito_types::types::SimdDtype::Expr(expr) => positional("ct_expr", &param_expr(expr)),
    }
}

/// A vector's width: the lane count, or `ct_expr(...)` while symbolic.
fn simd_width_slot(width: &mojito_types::types::SimdWidth) -> String {
    match width {
        mojito_types::types::SimdWidth::Known(width) => width.to_string(),
        mojito_types::types::SimdWidth::Expr(expr) => positional("ct_expr", &param_expr(expr)),
    }
}

/// A known size is its count, a template's `ct_expr(...)`.
fn array_size_slot(size: &mojito_types::types::ArraySize) -> String {
    match size {
        mojito_types::types::ArraySize::Known(size) => size.to_string(),
        mojito_types::types::ArraySize::Expr(expr) => positional("ct_expr", &param_expr(expr)),
    }
}

/// A pointer type's fields, then its `address_space` (schema 1.216; a
/// `ref` and a `ref_sig`'s from schema 1.217): a known space's number, a
/// template's `ct_expr(...)`, omitted when generic.
fn with_address_space<'a>(
    mut fields: Vec<(&'a str, String)>,
    address_space: &mojito_types::types::AddressSpaceSlot,
) -> Vec<(&'a str, String)> {
    use mojito_types::types::AddressSpaceSlot;
    match address_space {
        AddressSpaceSlot::Known(0) => {}
        AddressSpaceSlot::Known(space) => fields.push(("address_space", space.to_string())),
        AddressSpaceSlot::Expr(expr) => {
            fields.push(("address_space", positional("ct_expr", &param_expr(expr))));
        }
    }
    fields
}

/// A known mutability is its boolean, a template's `ct_expr(...)`.
fn lit_origin_mut_slot(mutability: &mojito_types::types::LitOriginMut) -> String {
    match mutability {
        mojito_types::types::LitOriginMut::Known(mutable) => mutable.to_string(),
        mojito_types::types::LitOriginMut::Expr(expr) => positional("ct_expr", &param_expr(expr)),
    }
}

/// A known index attribute is its position, a template's `ct_expr(...)`.
fn index_attr(index: &mojito_types::types::IndexAttr) -> String {
    match index {
        mojito_types::types::IndexAttr::Known(index) => index.to_string(),
        mojito_types::types::IndexAttr::Expr(expr) => positional("ct_expr", &param_expr(expr)),
    }
}

/// A known mask is its index list; a template's keeps its method's form.
fn lane_mask(mask: &mojito_types::types::LaneMask) -> String {
    use mojito_types::types::LaneMask;
    match mask {
        LaneMask::Known(lanes) => list(lanes.iter().map(usize::to_string)),
        LaneMask::Attribute(value) => record("lane_attribute", &[("value", param_expr(value))]),
    }
}

fn param_expr(value: &ParamExpr) -> String {
    let meta = ("type", meta_ty(value.meta()));
    match value.kind() {
        // A constant whose type its value does not spell keeps the type.
        ParamKind::Constant(constant) if *value.meta() != MetaTy::of_value(constant) => {
            record("param_constant", &[("value", ct_value(constant)), meta])
        }
        ParamKind::Constant(constant) => positional("param_constant", &ct_value(constant)),
        ParamKind::DeclRef(reference) => record(
            "param_decl_ref",
            &[
                ("owner", quote(&reference.id.owner)),
                ("slot", reference.id.slot.to_string()),
                ("name", symbol(&reference.name)),
                meta,
            ],
        ),
        ParamKind::IndexRef { depth, index } => record(
            "param_index_ref",
            &[
                ("depth", depth.to_string()),
                ("index", index.to_string()),
                meta,
            ],
        ),
        ParamKind::Op { op, operands } => record(
            "param_expr",
            &[
                ("op", op.name().into()),
                meta,
                ("operands", list(operands.iter().map(param_expr))),
            ],
        ),
        ParamKind::Identical(left, right) => record(
            "param_identical",
            &[("left", param_expr(left)), ("right", param_expr(right))],
        ),
        ParamKind::Conforms {
            subject,
            trait_name,
        } => record(
            "param_conforms",
            &[
                ("subject", param_expr(subject)),
                ("trait", symbol(trait_name)),
            ],
        ),
        ParamKind::Trivial { lifecycle, subject } => record(
            "param_trivial",
            &[
                ("lifecycle", self::lifecycle(*lifecycle).into()),
                ("subject", param_expr(subject)),
            ],
        ),
        // A selected type keeps the trait that types it.
        ParamKind::TypeShape(ty) if value.meta().type_traits().is_some() => {
            record("param_type_shape", &[("shape", ty_value(ty)), meta])
        }
        ParamKind::TypeShape(ty) => positional("param_type_shape", &ty_value(ty)),
        ParamKind::Origin(value) => record("param_origin", &[("origin", origin(value)), meta]),
        ParamKind::Select { elements, index } => {
            let mut fields = vec![
                ("elements", list(elements.iter().map(ty_value))),
                ("index", param_expr(index)),
            ];
            fields.extend(value.meta().type_traits().map(|_| meta.clone()));
            record("param_select", &fields)
        }
        ParamKind::ListGet { list, index } => {
            let mut fields = vec![("list", param_expr(list)), ("index", param_expr(index))];
            fields.extend(value.meta().type_traits().map(|_| meta.clone()));
            record("param_list_get", &fields)
        }
        ParamKind::Field { base, name } => record(
            "param_field",
            &[("base", param_expr(base)), ("name", symbol(name)), meta],
        ),
        ParamKind::ListTabulate { count, element } => record(
            "param_list_tabulate",
            &[
                ("count", param_expr(count)),
                ("element", param_expr(element)),
            ],
        ),
        ParamKind::ListConcat { lists } => record(
            "param_list_concat",
            &[("lists", list(lists.iter().map(param_expr)))],
        ),
        ParamKind::ListLiteral { elements } => record(
            "param_list",
            &[("elements", list(elements.iter().map(param_expr)))],
        ),
        ParamKind::Reflect { subject, query } => record(
            "param_reflect",
            &[
                ("subject", param_expr(subject)),
                ("query", symbol(&query.to_string())),
            ],
        ),
        ParamKind::TypeMember {
            subject,
            name,
            args,
        } => {
            let mut fields = vec![("subject", param_expr(subject)), ("name", symbol(name))];
            if !args.is_empty() {
                fields.push(("args", list(args.iter().map(param_expr))));
            }
            fields.push(meta);
            record("param_type_member", &fields)
        }
        ParamKind::PackQuery { pack, query } => record(
            "param_pack_query",
            &[("pack", param_expr(pack)), ("query", pack_query(query))],
        ),
        ParamKind::Apply { function, args } => record(
            "param_apply",
            &[
                ("function", quote(function)),
                meta,
                ("args", list(args.iter().map(param_expr))),
            ],
        ),
        ParamKind::BindParams { generator, args } => record(
            "param_bind_params",
            &[
                ("generator", param_expr(generator)),
                (
                    "args",
                    list(args.iter().map(|arg| option(arg.as_ref().map(param_expr)))),
                ),
                meta,
            ],
        ),
        ParamKind::StructValue { fields, spelling } => record(
            "param_struct_value",
            &[
                (
                    "fields",
                    list(fields.iter().map(|(name, value)| {
                        record(
                            "field",
                            &[("name", symbol(name)), ("value", param_expr(value))],
                        )
                    })),
                ),
                ("spelling", param_expr(&spelling.0)),
                meta,
            ],
        ),
        // An unsolved slot never crosses into MIR either: the parser rejects
        // the form.
        ParamKind::Unsolved => record("param_unsolved", &[meta]),
        // A hole never crosses into MIR: the parser rejects the form, and the
        // token keeps the text honest if one is reached.
        ParamKind::Hole { kind, token } => record(
            "param_hole",
            &[
                ("kind", format!("{kind:?}").to_lowercase()),
                ("token", token.to_string()),
                meta,
            ],
        ),
    }
}

fn pack_query(query: &PackQuery) -> String {
    match query {
        PackQuery::Length => "pack_length".into(),
        PackQuery::Conforms(trait_name) => positional("pack_conforms", &symbol(trait_name)),
        PackQuery::Predicate { predicate, all } => record(
            "pack_predicate",
            &[
                ("predicate", pack_predicate(predicate)),
                ("all", all.to_string()),
            ],
        ),
        PackQuery::Contains(element) => positional("pack_contains", &param_expr(element)),
        PackQuery::IndexOf(element) => positional("pack_index_of", &param_expr(element)),
    }
}

fn meta_ty(meta: &MetaTy) -> String {
    let metas = |metas: &[MetaTy]| list(metas.iter().map(meta_ty));
    match meta {
        MetaTy::Value(ty) => positional("meta_value", &ty_value(ty)),
        MetaTy::Type => "meta_type".into(),
        MetaTy::Trait(ty) => positional("meta_trait", &ty_value(ty)),
        MetaTy::Tuple(elements) => positional("meta_tuple", &metas(elements)),
        MetaTy::List(elements) => positional("meta_list", &metas(elements)),
        MetaTy::Set(elements) => positional("meta_set", &metas(elements)),
        MetaTy::Dict(entries) => positional(
            "meta_dict",
            &list(entries.iter().map(|(key, value)| {
                record(
                    "meta_entry",
                    &[("key", meta_ty(key)), ("value", meta_ty(value))],
                )
            })),
        ),
        MetaTy::ParamList(element) => positional("meta_param_list", &meta_ty(element)),
    }
}

fn ct_value(value: &CtValue) -> String {
    match value {
        CtValue::Pointer { memory, offset } => record(
            "ct_pointer",
            &[
                ("offset", offset.to_string()),
                (
                    "slots",
                    memory.as_ref().map_or_else(
                        || "dangling".to_string(),
                        |slots| {
                            list(slots.iter().map(|slot| {
                                slot.as_ref().map_or_else(|| "absent".to_string(), ct_value)
                            }))
                        },
                    ),
                ),
            ],
        ),
        CtValue::StoreToMem(referent) => positional("ct_store_to_mem", &ct_value(referent)),
        CtValue::Int(v) => positional("ct_int", &v.to_string()),
        CtValue::UInt(v) => positional("ct_uint", &v.to_string()),
        CtValue::Index(v) => positional("ct_index", &v.to_string()),
        CtValue::Float(v) => positional("ct_float_bits", &format!("{v:016x}")),
        CtValue::IntLiteral(v) => positional("ct_int_literal", &v.to_string()),
        CtValue::FloatLiteral(v) => positional("ct_float_literal", &v.to_string()),
        CtValue::Bool(v) => positional("ct_bool", &v.to_string()),
        CtValue::Str(v) => positional("ct_string", &quote(v)),
        CtValue::FuncSymbol(v) if v.is_bare() => positional("ct_func_symbol", &quote(&v.symbol)),
        CtValue::FuncSymbol(v) => record(
            "ct_func_symbol",
            &[
                ("function", quote(&v.symbol)),
                ("arguments", list(v.arguments.iter().map(ty_arg))),
            ],
        ),
        CtValue::Tuple(v) => positional("ct_tuple", &list(v.iter().map(ct_value))),
        CtValue::List(v) => positional("ct_list", &list(v.iter().map(ct_value))),
        CtValue::Dtype(v) => positional("ct_dtype", v.name()),
        CtValue::Simd { dtype, lanes } => record(
            "ct_simd",
            &[
                ("dtype", dtype.name().into()),
                (
                    "lanes",
                    list(lanes.iter().map(|lane| match lane {
                        mojito_types::ct::CtLane::Int(v) => positional("lane_int", &v.to_string()),
                        mojito_types::ct::CtLane::Float(v) => {
                            positional("lane_float_bits", &format!("{v:016x}"))
                        }
                        mojito_types::ct::CtLane::Bool(v) => {
                            positional("lane_bool", &v.to_string())
                        }
                    })),
                ),
            ],
        ),
        CtValue::Struct { name, fields } => record(
            "ct_struct",
            &[
                ("name", symbol(name)),
                (
                    "fields",
                    list(fields.iter().map(|(name, value)| {
                        record(
                            "ct_field",
                            &[("name", symbol(name)), ("value", ct_value(value))],
                        )
                    })),
                ),
            ],
        ),
        CtValue::Variant {
            alternatives,
            index,
            payload,
        } => {
            let mut fields = vec![
                ("alternatives", list(alternatives.iter().map(ty_value))),
                ("index", index.to_string()),
            ];
            if let Some(payload) = payload {
                fields.push(("payload", ct_value(payload)));
            }
            record("ct_variant", &fields)
        }
        CtValue::Dict { spelling, entries } => {
            let mut fields = Vec::new();
            if let Some(ty) = spelling {
                fields.push(("spelling", ty_value(ty)));
            }
            fields.push((
                "entries",
                list(entries.iter().map(|(key, value)| {
                    record(
                        "ct_entry",
                        &[("key", ct_value(key)), ("value", ct_value(value))],
                    )
                })),
            ));
            record("ct_dict", &fields)
        }
        CtValue::Set { spelling, elements } => {
            let mut fields = Vec::new();
            if let Some(ty) = spelling {
                fields.push(("spelling", ty_value(ty)));
            }
            fields.push(("elements", list(elements.iter().map(ct_value))));
            record("ct_set", &fields)
        }
        CtValue::Type(v) => positional("ct_type", &ty_value(v)),
        CtValue::Trait(traits) => positional("ct_trait", &list(traits.iter().map(|v| symbol(v)))),
        CtValue::KgenString(v) => positional("ct_kgen_string", &quote(v)),
        CtValue::PopIntLiteral(v) => positional("ct_pop_int_literal", &v.to_string()),
        CtValue::PopFloatLiteral(v) => positional("ct_pop_float_literal", &v.to_string()),
        CtValue::MlirAttr(v) => positional("ct_mlir_attr", &quote(v)),
        CtValue::KgenTarget(target) => positional("ct_kgen_target", &quote(&target.to_string())),
        CtValue::PopArray { element, elements } => record(
            "ct_pop_array",
            &[
                ("element", ty_value(element)),
                ("elements", list(elements.iter().map(ct_value))),
            ],
        ),
        CtValue::Generator(generator) => record(
            "ct_generator",
            &[
                ("params", list(generator.params.iter().map(param_decl))),
                ("body", param_expr(&generator.body)),
            ],
        ),
        CtValue::RemovedArg => "ct_removed_arg".into(),
        CtValue::None => "ct_none".into(),
    }
}

fn origin_seg(value: &OriginSeg) -> String {
    match value {
        OriginSeg::Field(v) => positional("field", &symbol(v)),
        OriginSeg::AnyIndex => "any_index".into(),
        OriginSeg::Interior(tag) => interior_tag(tag),
        OriginSeg::Element(index) => element_index(index),
        OriginSeg::Subtree => "subtree".into(),
    }
}
/// A closed index is `element(n)`, a template's `element_expr(...)`, and a
/// contract's binder `element_binder(index)` (schema 1.266).
fn element_index(index: &mojito_types::origin::ElementIndex) -> String {
    use mojito_types::origin::ElementIndex;
    match index {
        ElementIndex::Known(value) => positional("element", &value.to_string()),
        ElementIndex::Expr(expr) => positional("element_expr", &param_expr(expr)),
        ElementIndex::Binder(binder) => positional("element_binder", &binder.to_string()),
    }
}
/// A closed tag is `interior(symbol)`, a template's `interior_expr(...)`,
/// and a contract's binder `interior_binder(index)`.
fn interior_tag(tag: &mojito_types::origin::InteriorTag) -> String {
    use mojito_types::origin::InteriorTag;
    match tag {
        InteriorTag::Known(text) => positional("interior", &symbol(text)),
        InteriorTag::Expr(expr) => positional("interior_expr", &param_expr(expr)),
        InteriorTag::Binder(index) => positional("interior_binder", &index.to_string()),
    }
}
fn origin(value: &Origin) -> String {
    match value {
        Origin::Param(v) => positional("origin_param", &v.0.to_string()),
        Origin::Of(v) => positional("origin_of_param", &v.0.to_string()),
        Origin::SelfParam => "origin_self".into(),
        Origin::Place(v) => record(
            "origin_place",
            &[
                ("root", format!("$v{}", v.root.0)),
                ("path", list(v.path.iter().map(origin_seg))),
            ],
        ),
        Origin::Union(v) => positional("origin_union", &list(v.iter().map(origin))),
        Origin::Static => "origin_static".into(),
        Origin::Untracked { mutable } => {
            record("origin_untracked", &[("mutable", mutable.to_string())])
        }
        Origin::Unbound => "origin_unbound".into(),
        Origin::MutCast(inner, mojito_types::types::LitOriginMut::Known(false)) => {
            positional("origin_immutable", &origin(inner))
        }
        Origin::MutCast(base, mutability) => record(
            "origin_mut_cast",
            &[
                ("base", origin(base)),
                ("mutable", lit_origin_mut_slot(mutability)),
            ],
        ),
        Origin::Projected(base, path) => record(
            "origin_projected",
            &[
                ("base", origin(base)),
                ("path", list(path.iter().map(origin_seg))),
            ],
        ),
        Origin::UnsafeAny { mutable } => {
            record("origin_unsafe_any", &[("mutable", mutable.to_string())])
        }
    }
}
fn ref_ty(value: &RefTy) -> String {
    record(
        "ref",
        &with_address_space(
            vec![
                ("referent", ty_value(&value.referent)),
                ("origin", origin(&value.origin)),
                ("mutability", mutability_value(&value.mutability)),
            ],
            &value.address_space,
        ),
    )
}
fn mutability_value(value: &Mutability) -> String {
    match value {
        Mutability::Immutable => "immutable".into(),
        Mutability::Mutable => "mutable".into(),
        Mutability::Param(binder) => positional("mutability_param", &binder_ref(binder)),
    }
}
fn ref_sig(value: &RefSig) -> String {
    record(
        "ref_sig",
        &with_address_space(
            vec![
                ("origin", sig_origin(&value.origin)),
                ("mutability", sig_mutability(&value.mutability)),
            ],
            &value.address_space,
        ),
    )
}
fn sig_origin(value: &SigOrigin) -> String {
    match value {
        SigOrigin::Self_ => "sig_self".into(),
        SigOrigin::Param(v) => positional("sig_param", &v.to_string()),
        SigOrigin::Bound(v) => positional("sig_bound", &origin(v)),
        SigOrigin::Static => "sig_static".into(),
        SigOrigin::Untracked { mutable } => {
            record("sig_untracked", &[("mutable", mutable.to_string())])
        }
        SigOrigin::UnsafeAny { mutable } => {
            record("sig_unsafe_any", &[("mutable", mutable.to_string())])
        }
        SigOrigin::Projected(base, path) => record(
            "sig_projected",
            &[
                ("base", sig_origin(base)),
                ("path", list(path.iter().map(origin_seg))),
            ],
        ),
        SigOrigin::Union(v) => positional("sig_union", &list(v.iter().map(sig_origin))),
        SigOrigin::Infer => "sig_infer".into(),
        SigOrigin::Carried(ty) => positional("sig_carried", &ty_value(ty)),
    }
}
fn sig_mutability(value: &SigMutability) -> String {
    match value {
        SigMutability::Immutable => "sig_immutable".into(),
        SigMutability::Mutable => "sig_mutable".into(),
        SigMutability::BoolParam(v) => positional("sig_bool_param", &v.to_string()),
        SigMutability::Infer => "sig_infer".into(),
    }
}
fn environment_value(value: &CallableEnvironment) -> String {
    match value {
        CallableEnvironment::Default => "default".into(),
        CallableEnvironment::Thin => "thin".into(),
        CallableEnvironment::Capturing(v) => positional("capturing", &capture_set(v)),
        // A closure's checked type never reaches verified MIR; an
        // unverified dump spells its captures.
    }
}
fn capture_set(value: &CaptureOriginSet) -> String {
    positional(
        "capture_set",
        &list(value.0.iter().map(|capture| {
            record(
                "capture_origin",
                &[
                    ("origin", origin(&capture.origin)),
                    ("access", capture_access_kind(capture.access).into()),
                ],
            )
        })),
    )
}
const fn capture_access_kind(value: CaptureAccess) -> &'static str {
    match value {
        CaptureAccess::Read => "read",
        CaptureAccess::Write => "write",
    }
}

fn convention(value: ArgConvention) -> String {
    match value {
        ArgConvention::Imm => "imm",
        ArgConvention::Var => "var",
        ArgConvention::Mut => "mut",
        ArgConvention::Out => "out",
        ArgConvention::Ref => "ref",
        ArgConvention::Deinit => "deinit",
    }
    .into()
}
const fn prefix(value: PrefixOp) -> &'static str {
    match value {
        PrefixOp::Neg => "neg",
        PrefixOp::Not => "not",
        PrefixOp::Invert => "invert",
        PrefixOp::Pos => "pos",
    }
}
const fn infix(value: InfixOp) -> &'static str {
    match value {
        InfixOp::Add => "add",
        InfixOp::Sub => "sub",
        InfixOp::Mul => "mul",
        InfixOp::Div => "div",
        InfixOp::FloorDiv => "floor_div",
        InfixOp::Mod => "mod",
        InfixOp::MatMul => "mat_mul",
        InfixOp::Shl => "shl",
        InfixOp::Shr => "shr",
        InfixOp::BitAnd => "bit_and",
        InfixOp::BitOr => "bit_or",
        InfixOp::BitXor => "bit_xor",
        InfixOp::Pow => "pow",
        InfixOp::Eq => "eq",
        InfixOp::Ne => "ne",
        InfixOp::Lt => "lt",
        InfixOp::Gt => "gt",
        InfixOp::Le => "le",
        InfixOp::Ge => "ge",
        InfixOp::And => "and",
        InfixOp::Or => "or",
        InfixOp::In => "in",
        InfixOp::NotIn => "not_in",
        InfixOp::Is => "is",
        InfixOp::IsNot => "is_not",
    }
}

fn symbol(value: &str) -> String {
    if super::is_bare_identifier(value) {
        value.into()
    } else {
        quote(value)
    }
}
fn reg_value(value: Reg) -> String {
    format!("%r{}", value.0)
}
/// An error slot: its `$v` slot, or the `%r` register holding its
/// allocation's address.
fn error_slot_value(slot: ErrorSlot) -> String {
    match slot {
        ErrorSlot::Var(var) => var_value(var),
        ErrorSlot::Address(reg) => reg_value(reg),
    }
}

fn var_value(value: mojito_hir::hir::VarId) -> String {
    format!("$v{value}")
}
fn regs(values: &[Reg]) -> String {
    list(values.iter().map(|v| reg_value(*v)))
}
/// A call site of a `kgen.source_loc` chain, its file spelled as a path
/// rather than an index of the file table, which only register locations
/// fill.
fn site_value(site: &SourceSpan) -> String {
    record(
        "site",
        &[
            ("path", option(site.source.as_deref().map(quote))),
            ("start", site.span.0.to_string()),
            ("end", site.span.1.to_string()),
        ],
    )
}
fn option(value: Option<String>) -> String {
    value.map_or_else(|| "absent".into(), |value| format!("present({value})"))
}
fn positional(tag: &str, value: &str) -> String {
    format!("{tag}({value})")
}
fn record(tag: &str, fields: &[(&str, String)]) -> String {
    if fields.is_empty() {
        format!("{tag} {{}}")
    } else {
        format!(
            "{tag} {{ {} }}",
            fields
                .iter()
                .map(|(name, value)| format!("{name}: {value}"))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}
fn list(values: impl IntoIterator<Item = String>) -> String {
    format!("[{}]", values.into_iter().collect::<Vec<_>>().join(", "))
}
