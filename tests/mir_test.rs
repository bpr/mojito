//! The emitted bodies, read as the MIR they export to: what the emitter builds
//! of iteration, operands, closures, and callables, and what the ownership
//! pass and the elaborator make of them. New assertions on what is emitted go
//! to `tests/emission/`, on the ops' text.

use mojito::dialect;
use mojito::dialect::export::export_program;
use mojito::dialect::import::import_parametric_program;
use mojito::dialect::pliron::context::Context;
use mojito::dialect::pliron::printable::Printable;
use mojito::dialect::transforms::check_lifetimes::elaborate_drops;
use mojito::dialect::transforms::lower_semantic_cf::lower_semantic_cf;
use mojito::dialect::types::ExportContext;
use mojito::hir::Cfg;
use mojito::lang_items::LangItem;
use mojito::mir::BodySignature;
use mojito::mir::{
    MirFunction, MirInstr, MirProgram, Proj, Reg, UseMode, lower_program, nested_instructions,
    trim_registers,
};
use mojito::symbol_ref::SymbolRef;
use mojito::types::TyKind;
use mojito::{Compiler, Ty};
use std::path::Path;

/// Parse `source` with the bundled library linked and elaborated, since
/// `print`, `Bool`, and `StringLiteral` are its declarations, as upstream's
/// prelude's are.
fn parse(source: &str) -> Result<Vec<mojito::ast::Stmt>, String> {
    let linked = mojito::link_source(source, std::path::Path::new("snippet.mojo"))
        .map_err(|error| format!("{error:?}"))?;
    mojito::elaborate(linked).map_err(|error| format!("{error:?}"))
}

/// `source` linked against the bundled standard library and elaborated:
/// `Int`'s operators are `SIMD`'s library dunders, which only a linked
/// program declares.
fn linked(source: &str) -> Vec<mojito::Stmt> {
    let linked =
        mojito::link_source(source, std::path::Path::new("mir_test.mojo")).expect("link error");
    mojito::elaborate(linked).expect("elaborate")
}

/// Compile `source` and return its checked program's MIR, lowered as the
/// driver lowers it: beside the imported std package's declarations, which
/// declare `SIMD` and `Bool` for its `struct.create`s.
fn checked_program_mir(source: &str) -> mojito::mir::MirProgram {
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let mir = compiled.mir().clone();
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    mir
}

/// Compile `source` and return the driver's verified MIR, which checks the
/// program against the imported std package's declarations, structured as
/// drop elaboration leaves it.
fn driver_mir(source: &str) -> mojito::mir::MirProgram {
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let mir = compiled.mir().clone();
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    mir
}

/// `compiled`'s own MIR with its drops elaborated on the dialects and
/// exported, as `lower-lit` takes it: its slots, places, and value uses
/// are still MIR's, which
/// [`mojito::compiler::CompiledProgram::elaborated_mir`] has lowered to
/// stack allocations, loads, and stores.
fn drop_elaborated(compiled: &mojito::compiler::CompiledProgram) -> MirProgram {
    let mut program = compiled.mir().clone();
    for (_, function) in &mut program.functions {
        trim_registers(function);
    }
    let ctx = &mut Context::new();
    dialect::register(ctx).expect("the dialects register");
    let module = import_parametric_program(ctx, &program, &|_| None)
        .unwrap_or_else(|error| panic!("import: {}", error.disp(ctx)));
    lower_semantic_cf(ctx, module);
    elaborate_drops(ctx, module, &program.declarations)
        .unwrap_or_else(|error| panic!("drop elaboration: {}", error.disp(ctx)));
    let imported = program.declarations.imported.clone();
    let mut elaborated = export_program(ctx, &ExportContext::default(), module, &|_| {
        imported.clone()
    })
    .unwrap_or_else(|error| panic!("export: {}", error.disp(ctx)));
    for (_, function) in &mut elaborated.functions {
        trim_registers(function);
    }
    let findings = mojito::mir::verify::verify(&elaborated);
    assert!(findings.is_empty(), "{findings:?}");
    elaborated
}

/// The MIR function `mir` lowers for `name`.
fn mir_function<'a>(mir: &'a mojito::mir::MirProgram, name: &str) -> &'a MirFunction {
    &mir.functions
        .iter()
        .find(|(lowered, _)| lowered == name)
        .unwrap_or_else(|| panic!("{name} MIR"))
        .1
}

/// A method call one instruction makes: a `call.method`, the `call` of a
/// method, which passes its receiver as operand 0, or the `call.param` of
/// a requirement through a bound.
struct CalledMethod<'i> {
    dest: Reg,
    recv: Reg,
    /// The member called, without its overload spelling (`__gt__`).
    method: &'i str,
    resolved: Option<&'i str>,
    args: &'i [Reg],
    /// The error type of a raising call.
    raises: Option<&'i Ty>,
}

/// The method call `instruction` makes, if it makes one. A `call` of a
/// symbol `Owner.member` is one; a test looking for a member by name never
/// names an initializer or a static method.
fn called_method(instruction: &MirInstr) -> Option<CalledMethod<'_>> {
    match instruction {
        MirInstr::MethodCall {
            dest,
            recv,
            method,
            resolved,
            args,
            raises,
            ..
        } => Some(CalledMethod {
            dest: *dest,
            recv: *recv,
            method,
            resolved: resolved.as_deref(),
            args,
            raises: raises.as_ref().map(|raises| &raises.ty),
        }),
        MirInstr::Call {
            dest,
            func,
            args,
            raises,
            ..
        } => {
            let (_, member) = mojito::symbol::split_method_symbol(&func.0)?;
            let (recv, args) = args.split_first()?;
            Some(CalledMethod {
                dest: *dest,
                recv: *recv,
                method: member.split('$').next()?,
                resolved: Some(&func.0),
                args,
                raises: raises.as_ref().map(|raises| &raises.ty),
            })
        }
        MirInstr::CallParam {
            dest,
            callee,
            recv: Some(recv),
            args,
            raises,
            ..
        } => Some(CalledMethod {
            dest: *dest,
            recv: *recv,
            method: callee.method(),
            resolved: Some(&callee.requirement),
            args,
            raises: raises.as_ref().map(|raises| &raises.ty),
        }),
        _ => None,
    }
}

/// The call `instruction` makes of an accessor whose symbol starts with
/// `prefix` (`Counter.__getitem__`), as a subscript lowers to one.
fn accessor_call<'i>(instruction: &'i MirInstr, prefix: &str) -> Option<CalledMethod<'i>> {
    called_method(instruction).filter(|call| {
        call.resolved
            .is_some_and(|symbol| symbol.starts_with(prefix))
    })
}

/// The operator dunder calls in `function` of `mir`, in program order,
/// each with its resolved target, or the requirement a bound's witness
/// names.
fn bound_operator_calls<'m>(
    mir: &'m mojito::mir::MirProgram,
    function: &str,
) -> Vec<(&'m str, Option<&'m str>)> {
    nested_instructions(&mir_function(mir, function).body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::BinOp { .. } => Some(("binary", None)),
            MirInstr::CallParam {
                callee,
                recv: Some(_),
                ..
            } => Some((callee.method(), Some(&*callee.requirement))),
            instruction => called_method(instruction)
                .filter(|call| call.method.starts_with("__"))
                .map(|call| (call.method, call.resolved)),
        })
        .collect()
}

/// Compile `src` and lower its `main`'s checked CFG to MIR.
fn checked_main(src: &str) -> (Cfg, MirFunction) {
    checked_function(src, "main")
}

/// Compile `src`: the checked CFG of its module function `name`, and the
/// body the emitter built of it, as MIR.
fn checked_function(src: &str, name: &str) -> (Cfg, MirFunction) {
    let compiled = Compiler::default()
        .compile_source(src, Path::new("mir_test.mojo"))
        .expect("compile");
    let checked = compiled.checked();
    let tables = checked.tables();
    let (params, body) = tables
        .roots()
        .iter()
        .find_map(|root| match &tables.statement(*root)?.op {
            mojito::checked::CheckedStmtOp::Def(def) if def.name == name => Some((
                def.params
                    .iter()
                    .map(|param| param.name.clone())
                    .collect::<Vec<_>>(),
                def.body.clone(),
            )),
            _ => None,
        })
        .expect("the named function");
    let cfg = Cfg::build_checked_fn(checked, &params, &body);
    let (_, mir) = compiled
        .mir()
        .functions
        .iter()
        .find(|(function, _)| function == name)
        .expect("the named function's body");
    (cfg, mir.clone())
}

/// Lower a program whose `main` is one straight-line block and return that
/// block's instructions.
fn instrs(src: &str) -> Vec<MirInstr> {
    let (_, mir) = checked_main(src);
    mir.body.instrs.into_iter().map(|op| op.instr).collect()
}

#[test]
fn borrowed_list_iteration_lowers_a_reference_bind_and_interior_loan() {
    use mojito::OriginSeg;

    let source = include_str!("../conformance/fixtures/borrowed_iteration_mutation.mojo");
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile borrowed List iteration");
    let mir = compiled.mir().clone();
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let values = main
        .var_names
        .iter()
        .position(|name| name == "values")
        .expect("values slot") as u32;
    let source_slot = main
        .var_names
        .iter()
        .position(|name| name.starts_with("$iter") && !name.starts_with("$iterobj"))
        .expect("retained-source slot") as u32;
    let iterator = main
        .var_names
        .iter()
        .position(|name| name.starts_with("$iterobj"))
        .expect("iterator-object slot") as u32;
    let instructions = mojito::mir::nested_instructions(&main.body);

    // The retained source is a genuine reference to the whole collection place
    // (never a value copy); interior granularity lives only in the loan.
    assert!(instructions.iter().any(|instruction| matches!(
        instruction,
        MirInstr::MakeRef { place, .. } if place.root == values && place.proj.is_empty()
    )));
    assert!(matches!(
        main.var_tys.get(&source_slot).map(Ty::kind),
        Some(TyKind::Ref(_))
    ));
    let interior_loan = |reference: u32| {
        instructions.iter().any(|instruction| {
            matches!(
                instruction,
                MirInstr::EstablishLoans { reference: r, loans, .. }
                    if *r == reference
                        && loans.iter().any(|loan| {
                            loan.place.root == values
                                && loan.interior.as_ref().is_some_and(|origin| {
                                    origin.path.iter().any(|segment| matches!(
                                        segment,
                                        OriginSeg::Interior(name) if name.known().map(String::as_str) == Some("element")
                                    ))
                                })
                        })
            )
        })
    };
    // The loan is established on the retained-source slot and re-established on
    // the long-lived iterator-object slot.
    assert!(interior_loan(source_slot));
    assert!(interior_loan(iterator));
    // The element store writes through `List.__getitem__`'s reference at the
    // list's `element` interior: it stales the generations below that
    // interior, not the interior's own generation the loop borrows.
    assert!(instructions.iter().any(|instruction| matches!(
        instruction,
        MirInstr::InvalidateInteriors { base, include_base_generation: false, .. }
            if base.root == values
                && matches!(
                    base.path.as_slice(),
                    [OriginSeg::Interior(name)] if name.known().map(String::as_str) == Some("element")
                )
    )));
    assert!(!instructions.iter().any(|instruction| matches!(
        instruction,
        MirInstr::InvalidateInteriors { base, .. }
            if base.root == values && base.path.is_empty()
    )));
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn borrowed_named_user_source_lowers_a_reference_bind_and_element_loan() {
    use mojito::OriginSeg;

    let source =
        include_str!("../assets/ok/pointer_field_reference_yielding_iteration_named_source.mojo");
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile borrowed named user-source iteration");
    let mir = compiled.mir().clone();
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let nums = main
        .var_names
        .iter()
        .position(|name| name == "nums")
        .expect("nums slot") as u32;
    let source_slot = main
        .var_names
        .iter()
        .position(|name| name.starts_with("$iter") && !name.starts_with("$iterobj"))
        .expect("retained-source slot") as u32;
    let iterator = main
        .var_names
        .iter()
        .position(|name| name.starts_with("$iterobj"))
        .expect("iterator-object slot") as u32;
    let instructions = main.body.instrs.iter().collect::<Vec<_>>();

    // Uniform shape with the collection case: `MakeRef` into a `TyKind::Ref`-typed
    // retained-source slot, and, since the iterator yields references at the
    // source list's element interior, a loan of the whole source at that
    // `element` generation.
    assert!(instructions.iter().any(|instruction| matches!(
        &***instruction,
        MirInstr::MakeRef { place, .. } if place.root == nums && place.proj.is_empty()
    )));
    assert!(matches!(
        main.var_tys.get(&source_slot).map(Ty::kind),
        Some(TyKind::Ref(_))
    ));
    let element_loan = |reference: u32| {
        instructions.iter().any(|instruction| {
            matches!(
                &***instruction,
                MirInstr::EstablishLoans { reference: r, loans, .. }
                    if *r == reference
                        && loans.iter().any(|loan| {
                            loan.place.root == nums
                                && loan.place.proj.is_empty()
                                && loan.interior.as_ref().is_some_and(|origin| {
                                    origin.path.iter().any(|segment| matches!(
                                        segment,
                                        OriginSeg::Interior(name) if name.known().map(String::as_str) == Some("element")
                                    ))
                                })
                        })
            )
        })
    };
    assert!(element_loan(source_slot));
    assert!(element_loan(iterator));
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn borrowed_comprehension_sources_lower_like_statement_loops() {
    use mojito::OriginSeg;

    // Interior granularity: a comprehension over a named List binds the same
    // `MakeRef` retained-source slot and `element` interior loan as a `for`
    // statement, re-established on the iterator-object slot.
    let source = "def main():\n    var values: List[Int] = [1, 2, 3]\n    var doubled = [x * 2 for x in values]\n    print(len(doubled))\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile borrowed List comprehension");
    let mir = compiled.mir().clone();
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let values = main
        .var_names
        .iter()
        .position(|name| name == "values")
        .expect("values slot") as u32;
    let source_slot = main
        .var_names
        .iter()
        .position(|name| name.starts_with("$compiter") && !name.starts_with("$compiterobj"))
        .expect("retained-source slot") as u32;
    let iterator = main
        .var_names
        .iter()
        .position(|name| name.starts_with("$compiterobj"))
        .expect("iterator-object slot") as u32;
    let instructions = main.body.instrs.iter().collect::<Vec<_>>();
    assert!(instructions.iter().any(|instruction| matches!(
        &***instruction,
        MirInstr::MakeRef { place, .. } if place.root == values && place.proj.is_empty()
    )));
    assert!(matches!(
        main.var_tys.get(&source_slot).map(Ty::kind),
        Some(TyKind::Ref(_))
    ));
    let interior_loan = |reference: u32| {
        instructions.iter().any(|instruction| {
            matches!(
                &***instruction,
                MirInstr::EstablishLoans { reference: r, loans, .. }
                    if *r == reference
                        && loans.iter().any(|loan| {
                            loan.place.root == values
                                && loan.interior.as_ref().is_some_and(|origin| {
                                    origin.path.iter().any(|segment| matches!(
                                        segment,
                                        OriginSeg::Interior(name) if name.known().map(String::as_str) == Some("element")
                                    ))
                                })
                        })
            )
        })
    };
    assert!(interior_loan(source_slot));
    assert!(interior_loan(iterator));
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );

    // A comprehension over a named user iterable borrows the source instead
    // of copying it, at the `element` interior its iterator's references
    // name.
    let source =
        include_str!("../assets/ok/pointer_field_comprehension_borrowed_named_source.mojo");
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile borrowed named-source comprehension");
    let mir = compiled.mir().clone();
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let nums = main
        .var_names
        .iter()
        .position(|name| name == "nums")
        .expect("nums slot") as u32;
    let source_slot = main
        .var_names
        .iter()
        .position(|name| name.starts_with("$compiter") && !name.starts_with("$compiterobj"))
        .expect("retained-source slot") as u32;
    let iterator = main
        .var_names
        .iter()
        .position(|name| name.starts_with("$compiterobj"))
        .expect("iterator-object slot") as u32;
    let instructions = main.body.instrs.iter().collect::<Vec<_>>();
    assert!(instructions.iter().any(|instruction| matches!(
        &***instruction,
        MirInstr::MakeRef { place, .. } if place.root == nums && place.proj.is_empty()
    )));
    assert!(matches!(
        main.var_tys.get(&source_slot).map(Ty::kind),
        Some(TyKind::Ref(_))
    ));
    let element_loan = |reference: u32| {
        instructions.iter().any(|instruction| {
            matches!(
                &***instruction,
                MirInstr::EstablishLoans { reference: r, loans, .. }
                    if *r == reference
                        && loans.iter().any(|loan| {
                            loan.place.root == nums
                                && loan.place.proj.is_empty()
                                && loan.interior.as_ref().is_some_and(|origin| {
                                    origin.path.iter().any(|segment| matches!(
                                        segment,
                                        OriginSeg::Interior(name) if name.known().map(String::as_str) == Some("element")
                                    ))
                                })
                        })
            )
        })
    };
    assert!(element_loan(source_slot));
    assert!(element_loan(iterator));
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn reference_row_iteration_loans_keep_the_invalidation_owner_domain() {
    use mojito::OriginSeg;

    // Iterating a `ref` row binding borrows elements whose checked provenance
    // roots at the outer container. The loan must keep that canonical owner
    // root — the domain `InvalidateInteriors` facts resolve through — and
    // record the reference hop as its place's `through`, or a mutation of the
    // row could never retire the element borrow.
    let source = "def main():\n    var rows: List[List[Int]] = [[1, 2], [3, 4]]\n    for ref row in rows:\n        for x in row:\n            print(x)\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile nested reference-row iteration");
    let mir = compiled.mir().clone();
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let rows = main
        .var_names
        .iter()
        .position(|name| name == "rows")
        .expect("rows slot") as u32;
    let inner_loans: Vec<_> = mojito::mir::nested_instructions(&main.body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::EstablishLoans { loans, .. } => Some(loans),
            _ => None,
        })
        .flatten()
        .filter(|loan| {
            loan.interior.as_ref().is_some_and(|origin| {
                origin
                    .path
                    .iter()
                    .filter(
                        |segment| matches!(segment, OriginSeg::Interior(name) if name.known().map(String::as_str) == Some("element")),
                    )
                    .count()
                    == 2
            })
        })
        .collect();
    assert!(
        !inner_loans.is_empty(),
        "no element-of-element loan lowered"
    );
    for loan in &inner_loans {
        let origin = loan.interior.as_ref().expect("interior origin");
        assert_eq!(origin.root, rows, "loan origin must root at the owner");
        if loan.place.root != rows {
            assert_eq!(
                loan.place.through,
                Some(loan.place.root),
                "a reference-hop loan must record its through reference"
            );
        }
    }
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn reference_list_iteration_lowers_through_the_generic_protocol() {
    use mojito::OriginSeg;

    // `for ref value in values` over a bundled List runs the ordinary
    // reference-yielding protocol: a mutable `ref` binding fed by
    // `_ListIter.__next__`'s reference result, with the `element` interior
    // loan re-established on the binding — no synthesized `__len__`/`Index`
    // accessor pair remains. The list is annotated: an unannotated display
    // is an `Array`, as at the pin.
    let source = "def main():\n    var values: List[Int] = [1, 2, 3]\n    for ref value in values:\n        value += 10\n    print(values[0], values[1], values[2])\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile List reference iteration");
    let mir = compiled.mir().clone();
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let value = main
        .var_names
        .iter()
        .position(|name| name == "value")
        .expect("reference loop binding") as u32;
    match main.var_tys.get(&value).map(Ty::kind) {
        Some(TyKind::Ref(reference)) => {
            assert_eq!(reference.mutability, mojito::Mutability::Mutable);
        }
        other => panic!("loop binding is a mutable reference, got {other:?}"),
    }

    let instructions = nested_instructions(&main.body);
    assert!(
        instructions
            .iter()
            .filter_map(|instruction| called_method(instruction))
            .any(|call| call.method == "__next__"
                && matches!(
                    main.reg_types.get(&call.dest.0).map(Ty::kind),
                    Some(TyKind::Ref(reference))
                        if reference.mutability == mojito::Mutability::Mutable
                ))
    );
    assert!(
        !main
            .var_names
            .iter()
            .any(|name| name.starts_with("$refindex")),
        "the bridge's synthesized index counter is gone"
    );
    assert!(instructions.iter().any(|instruction| matches!(
        instruction,
        MirInstr::EstablishLoans { reference, loans, .. }
            if *reference == value
                && loans.iter().any(|loan| loan.interior.as_ref().is_some_and(|origin| {
                    origin.path.iter().any(|segment| matches!(
                        segment,
                        OriginSeg::Interior(name) if name.known().map(String::as_str) == Some("element")
                    ))
                }))
    )));
}

#[test]
fn ref_returning_subscript_retains_a_typed_receiver_place() {
    let src = "@fieldwise_init\nstruct Box:\n    var value: Int\n    def __getitem__(ref self, index: Int) -> ref[origin_of(self.value)] Int:\n        return self.value\n\ndef main():\n    var box = Box(40)\n    print(box[0])\n";
    let checked = mojito::check_program(&parse(src).expect("parse")).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let addresses = mojito::mir::operand_addresses(main, &mir.declarations);
    let (receiver, call) = main
        .body
        .instrs
        .iter()
        .filter_map(|instruction| called_method(instruction))
        .filter(|call| call.method == "__getitem__")
        .find_map(|call| addresses.made(call.recv).map(|place| (place, call)))
        .expect("nominal subscript retained its receiver place");
    assert!(receiver.is_typed(), "receiver place must cross typed MIR");
    assert_eq!(call.resolved, Some("Box.__getitem__"));
    assert!(
        matches!(
            main.reg_types.get(&call.dest.0).map(Ty::kind),
            Some(TyKind::Ref(_))
        ),
        "the getter's reference result types its destination: {main:#?}"
    );
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn chained_reference_subscript_materializes_a_retained_handle() {
    let src = "@fieldwise_init\nstruct Item(Copyable, Movable):\n    var value: Int\n    def bump(mut self):\n        self.value += 1\n\n@fieldwise_init\nstruct Shelf(Copyable, Movable):\n    var item: Item\n    def __getitem__(\n        ref self, index: Int\n    ) -> ref[origin_of(self.item)] Item:\n        return self.item\n\ndef main():\n    var shelf = Shelf(Item(41))\n    shelf[0].bump()\n    print(shelf.item.value)\n";
    let checked = mojito::check_program(&linked(src)).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let reference_slot = main
        .var_names
        .iter()
        .position(|name| name.starts_with("$call_ref"))
        .expect("synthetic subscript reference slot") as u32;
    assert!(matches!(
        main.var_tys.get(&reference_slot).map(Ty::kind),
        Some(TyKind::Ref(_))
    ));
    let instructions = main.body.instrs.iter().collect::<Vec<_>>();
    let addresses = mojito::mir::operand_addresses(main, &mir.declarations);
    assert!(instructions.iter().any(|instruction| matches!(
        &***instruction,
        MirInstr::EstablishLoans { reference, .. } if *reference == reference_slot
    )));
    assert!(
        instructions
            .iter()
            .filter_map(|instruction| called_method(instruction))
            .any(|call| call.method == "bump"
                && addresses
                    .made(call.recv)
                    .is_some_and(|place| place.root == reference_slot
                        && place.through == Some(reference_slot)))
    );
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn memory_only_read_argument_retains_its_place_and_register_passable_does_not() {
    // Upstream passes a memory-only `read` argument by address and a
    // register-passable one by value: only the first retains its caller
    // place, which the VM binds as the callee's parameter.
    let src = "@fieldwise_init\nstruct Pt(Copyable, Movable):\n    var x: Int\n\n@fieldwise_init\nstruct Q(TrivialRegisterPassable):\n    var x: Int\n\ndef pt(a: Pt, b: Pt) -> Int:\n    return a.x + b.x\n\ndef q(a: Q, b: Q) -> Int:\n    return a.x + b.x\n\ndef main():\n    var p = Pt(1)\n    var r = Q(2)\n    print(pt(p, p) + q(r, r))\n";
    let linked = mojito::link_source(src, Path::new("mir_test.mojo")).expect("link");
    let checked =
        mojito::check_program(&mojito::elaborate(linked).expect("elaborate")).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let addresses = mojito::mir::operand_addresses(main, &mir.declarations);
    let places = |callee: &str| {
        nested_instructions(&main.body)
            .into_iter()
            .find_map(|instruction| match instruction {
                MirInstr::Call { func, args, .. } if func.0 == callee => Some(
                    args.iter()
                        .map(|arg| addresses.made(*arg))
                        .collect::<Vec<_>>(),
                ),
                _ => None,
            })
            .unwrap_or_else(|| panic!("call of {callee}"))
    };
    let p = main
        .var_names
        .iter()
        .position(|name| name == "p")
        .expect("slot p") as u32;
    assert!(
        places("pt")
            .iter()
            .all(|place| place.as_ref().map(|place| place.root) == Some(p)),
        "{:?}",
        places("pt")
    );
    assert!(places("q").iter().all(Option::is_none), "{:?}", places("q"));
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn method_call_passes_by_address_operands_as_references() {
    // Upstream's one call operation takes a method's receiver like any
    // other operand: a `mut` receiver or argument and a memory-only `read`
    // one pass as a reference to the caller's storage, while a
    // register-passable `read` receiver and an owned `var` one are loaded.
    let src = "struct Big(Copyable, Movable):\n    var a: Int\n    var b: String\n    def __init__(out self, a: Int, b: String):\n        self.a = a\n        self.b = b\n    def show(self) -> Int:\n        return self.a\n    def bump(mut self, other: Big):\n        self.a += other.a\n    def take(var self) -> Int:\n        return self.a\n\n@fieldwise_init\nstruct Q(TrivialRegisterPassable):\n    var x: Int\n    def get(self) -> Int:\n        return self.x\n\ndef main():\n    var p = Big(1, \"x\")\n    var q = Big(2, \"y\")\n    p.bump(q)\n    print(p.show())\n    var r = Q(3)\n    print(r.get())\n    print(p^.take())\n";
    let linked = mojito::link_source(src, Path::new("mir_test.mojo")).expect("link");
    let checked =
        mojito::check_program(&mojito::elaborate(linked).expect("elaborate")).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let instructions = nested_instructions(&main.body);
    let operands = |method: &str| {
        instructions
            .iter()
            .filter_map(|instruction| called_method(instruction))
            .find(|call| call.method == method)
            .map(|call| (call.recv, call.args.to_vec()))
            .unwrap_or_else(|| panic!("call of {method}"))
    };
    let addressed = |register: Reg| {
        instructions
            .iter()
            .any(|instruction| matches!(instruction, MirInstr::MakeRef { dest, .. } if *dest == register))
    };
    let loaded = |register: Reg| {
        instructions
            .iter()
            .any(|instruction| matches!(instruction, MirInstr::LoadPlace { dest, .. } if *dest == register))
    };
    let (receiver, arguments) = operands("bump");
    assert!(addressed(receiver) && addressed(arguments[0]), "{main:#?}");
    assert!(addressed(operands("show").0), "{main:#?}");
    assert!(loaded(operands("get").0), "{main:#?}");
    assert!(!addressed(operands("take").0), "{main:#?}");
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn requirement_and_temporary_receiver_calls_pass_by_address_operands() {
    // A call through a trait bound binds the requirement's conventions, as
    // upstream's call of a requirement reads its signature, and a
    // memory-only temporary `read` receiver passes its call-result slot.
    // A receiver over a parameter a pointer may instantiate (`T: Intable`)
    // passes by address too: a reference to a whole pointer slot is the
    // pointer.
    let src = "trait Shower:\n    def show(self) -> Int: ...\n    def take(self, other: Self) -> Int: ...\n    def bump(mut self): ...\n\nstruct Big(Shower, Copyable, Movable):\n    var a: Int\n    var b: String\n    def __init__(out self, a: Int):\n        self.a = a\n        self.b = \"x\"\n    def show(self) -> Int:\n        return self.a\n    def take(self, other: Self) -> Int:\n        return other.a\n    def bump(mut self):\n        self.a += 1\n\ndef use[T: Shower](mut x: T, y: T) -> Int:\n    x.bump()\n    return x.show() + x.take(y)\n\ndef conv[T: Intable](x: T) -> Int:\n    return x.__int__()\n\ndef main():\n    print(Big(5).show())\n";
    let linked = mojito::link_source(src, Path::new("mir_test.mojo")).expect("link");
    let checked =
        mojito::check_program(&mojito::elaborate(linked).expect("elaborate")).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    let body = |name: &str| {
        let (_, function) = mir
            .functions
            .iter()
            .find(|(lowered, _)| lowered == name)
            .unwrap_or_else(|| panic!("{name} lowered"));
        nested_instructions(&function.body)
    };
    let operands = |instructions: &[&MirInstr], method: &str| {
        instructions
            .iter()
            .filter_map(|instruction| called_method(instruction))
            .find(|call| call.method == method)
            .map(|call| (call.recv, call.args.to_vec()))
            .unwrap_or_else(|| panic!("call of {method}"))
    };
    let addressed = |instructions: &[&MirInstr], register: Reg| {
        instructions.iter().any(
            |instruction| matches!(instruction, MirInstr::MakeRef { dest, .. } if *dest == register),
        )
    };
    let generic = body("use");
    let (receiver, arguments) = operands(&generic, "take");
    assert!(addressed(&generic, receiver), "{generic:#?}");
    assert!(addressed(&generic, arguments[0]), "{generic:#?}");
    assert!(
        addressed(&generic, operands(&generic, "bump").0),
        "{generic:#?}"
    );
    assert!(
        addressed(&generic, operands(&generic, "show").0),
        "{generic:#?}"
    );
    let pointer_bound = body("conv");
    assert!(
        addressed(&pointer_bound, operands(&pointer_bound, "__int__").0),
        "{pointer_bound:#?}"
    );
    let main = body("main");
    assert!(addressed(&main, operands(&main, "show").0), "{main:#?}");
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn lifecycle_bound_copy_passes_its_receiver_by_address() {
    // `Copyable` declares `copy(self) -> Self` upstream, so `x.copy()`
    // through a lifecycle bound, directly or through a refining trait,
    // binds that requirement's `read` receiver as a reference.
    let src = "trait Named(Copyable):\n    pass\n\ndef cp[T: Copyable](a: T) -> T:\n    return a.copy()\n\ndef icp[T: ImplicitlyCopyable](a: T) -> T:\n    return a.copy()\n\ndef ncp[T: Named](a: T) -> T:\n    return a.copy()\n\ndef main():\n    print(cp(1))\n";
    let linked = mojito::link_source(src, Path::new("mir_test.mojo")).expect("link");
    let checked =
        mojito::check_program(&mojito::elaborate(linked).expect("elaborate")).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    for name in ["cp", "icp", "ncp"] {
        let (_, function) = mir
            .functions
            .iter()
            .find(|(lowered, _)| lowered == name)
            .unwrap_or_else(|| panic!("{name} lowered"));
        let instructions = nested_instructions(&function.body);
        let receiver = instructions
            .iter()
            .find_map(|instruction| {
                called_method(instruction)
                    .filter(|call| call.method == "copy")
                    .map(|call| call.recv)
            })
            .unwrap_or_else(|| panic!("{name} calls copy"));
        assert!(
            instructions.iter().any(|instruction| matches!(
                instruction,
                MirInstr::MakeRef { dest, .. } if *dest == receiver
            )),
            "{name}: {instructions:#?}"
        );
    }
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn subscript_store_value_binds_its_slot_before_a_keyword_only_index() {
    // `c[1, off=Key(1)] = 9` passes its value by the first setter's last
    // parameter name, `v`, which the selected overload declares before its
    // keyword-only `off`: the setter call passes `(1, 9, Key(1))` after its
    // receiver, its value at operand 1, as upstream's call binds it.
    let src = "struct Key(Copyable, Movable):\n    var k: Int\n    def __init__(out self, k: Int):\n        self.k = k\n\nstruct C:\n    var n: Int\n    def __init__(out self):\n        self.n = 0\n    def __getitem__(self, k: Key) -> Int:\n        return self.n\n    def __getitem__(self, i: Int, *, off: Key) -> Int:\n        return self.n\n    def __setitem__(mut self, k: Key, v: Int):\n        self.n = v\n    def __setitem__(mut self, i: Int, v: Int, *, off: Key):\n        self.n = i + v + off.k\n\ndef main():\n    var c = C()\n    c[1, off=Key(1)] = 9\n    c[Key(0)] = 4\n";
    let linked = mojito::link_source(src, Path::new("mir_test.mojo")).expect("link");
    let checked =
        mojito::check_program(&mojito::elaborate(linked).expect("elaborate")).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let instructions = nested_instructions(&main.body);
    let stores: Vec<_> = instructions
        .iter()
        .filter_map(|instruction| accessor_call(instruction, "C.__setitem__"))
        .map(|call| {
            call.args
                .iter()
                .map(|operand| int_literal(&instructions, *operand))
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(
        stores,
        [vec![Some(1), Some(9), None], vec![None, Some(4)]],
        "{main:#?}"
    );
}

/// The integer literal `reg` of `instructions` holds: its constant, or the
/// `Int` made of the constant's materialization.
fn int_literal(instructions: &[&MirInstr], reg: Reg) -> Option<i64> {
    instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstr::Const {
                dest,
                k: mojito::mir::Const::IntLiteral(value),
            } if *dest == reg => value.to_string().parse().ok(),
            MirInstr::Const {
                dest,
                k: mojito::mir::Const::Int(value),
            } if *dest == reg => Some(*value),
            MirInstr::MaterializeLiteral { dest, value, .. } if *dest == reg => {
                int_literal(instructions, *value)
            }
            MirInstr::MakeStruct { dest, fields } if *dest == reg => match fields.as_slice() {
                [field] => int_literal(instructions, *field),
                _ => None,
            },
            _ => None,
        })
}

#[test]
fn subscript_passes_by_address_operands_as_references() {
    // A subscript is its accessor's call on the base: a memory-only base,
    // index, or stored value passes as a reference to the caller's storage,
    // while a register-passable index is loaded.
    let src = "struct Key(Copyable, Movable):\n    var s: String\n    def __init__(out self, s: String):\n        self.s = s\n\nstruct Table(Movable):\n    var n: Int\n    def __init__(out self, n: Int):\n        self.n = n\n    def __getitem__(self, k: Key) -> Int:\n        return self.n\n    def __getitem__(self, k: Key, i: Int) -> Key:\n        return k.copy()\n    def __setitem__(mut self, k: Key, i: Int, value: Key):\n        self.n = i\n\ndef main():\n    var t = Table(1)\n    var a = Key(\"x\")\n    var b = Key(\"y\")\n    var i = 2\n    print(t[a])\n    print(t[a, i].s)\n    t[a, i] = b\n";
    let linked = mojito::link_source(src, Path::new("mir_test.mojo")).expect("link");
    let checked =
        mojito::check_program(&mojito::elaborate(linked).expect("elaborate")).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let instructions = nested_instructions(&main.body);
    let addressed = |register: Reg| {
        instructions
            .iter()
            .any(|instruction| matches!(instruction, MirInstr::MakeRef { dest, .. } if *dest == register))
    };
    // Each accessor call's receiver, then its operands, as passed by address.
    let calls: Vec<_> = instructions
        .iter()
        .filter_map(|instruction| called_method(instruction))
        .filter(|call| matches!(call.method, "__getitem__" | "__setitem__"))
        .map(|call| {
            (
                call.method,
                addressed(call.recv),
                call.args
                    .iter()
                    .map(|operand| addressed(*operand))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(
        calls,
        [
            ("__getitem__", true, vec![true]),
            ("__getitem__", true, vec![true, false]),
            ("__setitem__", true, vec![true, false, true]),
        ],
        "{main:#?}"
    );
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn indirect_and_callable_bound_calls_pass_by_address_operands() {
    // A call through a function value or a `def(...)` bound reads its
    // operands' conventions off the function type: a memory-only `read`
    // or `mut` argument passes as a reference to the caller's storage,
    // while a register-passable one is loaded. A function value callee is
    // loaded too; a `def(...)` bound does not refine `RegisterPassable`, so
    // its `read f: F` callee is a reference, as upstream's `!lit.ref` is.
    let src = "struct Big(Copyable):\n    var a: Int\n    var s: String\n    def __init__(out self, a: Int):\n        self.a = a\n        self.s = \"x\"\n\ndef apply(f: def(Big, Int) thin -> Int, b: Big, n: Int) -> Int:\n    return f(b, n)\n\ndef apply_mut(f: def(mut Big) thin -> Int, mut b: Big) -> Int:\n    return f(b)\n\ndef apply_bound[F: def(Big) -> Int](f: F, b: Big) -> Int:\n    return f(b)\n";
    let linked = mojito::link_source(src, Path::new("mir_test.mojo")).expect("link");
    let checked =
        mojito::check_program(&mojito::elaborate(linked).expect("elaborate")).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    for (name, addressed_count, callee_addressed) in [
        ("apply", 1, false),
        ("apply_mut", 1, false),
        ("apply_bound", 1, true),
    ] {
        let (_, function) = mir
            .functions
            .iter()
            .find(|(candidate, _)| candidate == name)
            .expect("function lowered");
        let instructions = nested_instructions(&function.body);
        let addressed = |register: Reg| {
            instructions
                .iter()
                .any(|instruction| matches!(instruction, MirInstr::MakeRef { dest, .. } if *dest == register))
        };
        let (callee, args) = instructions
            .iter()
            .find_map(|instruction| match instruction {
                MirInstr::CallIndirect { callee, args, .. } => Some((*callee, args.clone())),
                MirInstr::MethodCall { recv, args, .. } => Some((*recv, args.clone())),
                _ => None,
            })
            .expect("call through the value");
        assert_eq!(addressed(callee), callee_addressed, "{function:#?}");
        assert!(addressed(args[0]), "{function:#?}");
        assert_eq!(
            args.iter().filter(|register| addressed(**register)).count(),
            addressed_count,
            "{function:#?}"
        );
    }
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn type_parameter_copy_construction_passes_its_source_by_address() {
    // `T(copy=x)` calls the copy initializer's `read copy: Self`, so a
    // memory-only `T` passes the source as a reference to its storage, a
    // `T` a pointer may bind included: a reference to a whole pointer slot
    // is the pointer.
    let src = "trait Valued(Copyable, Movable):\n    def value(self) -> Int: ...\n\ndef make[T: Valued](x: T) -> T:\n    return T(copy=x)\n\ndef plain[T: Copyable & Movable](x: T) -> T:\n    return T(copy=x)\n";
    let linked = mojito::link_source(src, Path::new("mir_test.mojo")).expect("link");
    let checked =
        mojito::check_program(&mojito::elaborate(linked).expect("elaborate")).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    for (name, expected) in [("make", true), ("plain", true)] {
        let (_, function) = mir
            .functions
            .iter()
            .find(|(candidate, _)| candidate == name)
            .expect("function lowered");
        let instructions = nested_instructions(&function.body);
        let source = instructions
            .iter()
            .find_map(|instruction| match instruction {
                MirInstr::CallParam {
                    recv: None, args, ..
                } => args.first().copied(),
                _ => None,
            })
            .expect("copy construction");
        let addressed = instructions.iter().any(
            |instruction| matches!(instruction, MirInstr::MakeRef { dest, .. } if *dest == source),
        );
        assert_eq!(addressed, expected, "{function:#?}");
    }
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn pack_element_read_argument_retains_its_place() {
    // A pack element `Ts[i]` is one more type known only per instance:
    // `print` and an ordinary `read` parameter read it where it lies, as
    // upstream passes a memory-only value by address, and nothing copies or
    // moves its slot.
    let src = "def show[T: Writable](x: T):\n    print(x)\n\ndef build[*Ts: Writable & Defaultable & Deinitable]():\n    comptime for i in range(len(Ts)):\n        comptime T = Ts[i]\n        var value: T = T()\n        print(value)\n        show(value)\n\ndef main():\n    build[Int, String]()\n";
    let compiled = Compiler::default()
        .compile_source(src, Path::new("mir_test.mojo"))
        .expect("compile");
    let mir = drop_elaborated(&compiled);
    let build = mir_function(&mir, "build");
    let value = build
        .var_names
        .iter()
        .position(|name| name == "value")
        .expect("slot value") as u32;
    let instructions = nested_instructions(&build.body);
    let addresses = mojito::mir::operand_addresses(build, &mir.declarations);
    let places = instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0 == "show" => Some(
                args.iter()
                    .map(|arg| addresses.made(*arg))
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .expect("call of show");
    assert!(
        places
            .iter()
            .all(|place| place.as_ref().map(|place| place.root) == Some(value)),
        "show: {places:?}"
    );
    // `print`'s read pack `*values: *Ts` is upstream's `VariadicPack` over
    // its arguments' references: the element refers to the slot where it
    // lies. The pack is the `lit.ref.pack.create` of those references,
    // which `lower-lit` later makes their `struct.create`.
    let elements = instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstr::MakeRefPack { elems, .. } => Some(elems.clone()),
            _ => None,
        })
        .expect("print's reference pack");
    assert!(
        !elements.is_empty()
            && elements
                .iter()
                .all(|element| instructions.iter().any(|instruction| matches!(
                    instruction,
                    MirInstr::MakeRef { dest, place } if dest == element && place.root == value
                ))),
        "print: {elements:?}"
    );
    assert!(
        !instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstr::UseVar { var, mode: UseMode::Copy | UseMode::Move, .. } if *var == value
        )),
        "the pack element's slot is copied or moved"
    );
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn dynamic_reference_returning_call_actual_retains_one_hidden_place() {
    let src = "@fieldwise_init\nstruct Box:\n    var value: Int\n    def __getitem__(ref self, index: Int) -> ref[origin_of(self.value)] Int:\n        return self.value\n\ndef index() -> Int:\n    return 0\n\ndef bump(mut value: Int):\n    value += 2\n\ndef main():\n    var box = Box(40)\n    bump(box[index()])\n";
    let checked = mojito::check_program(&linked(src)).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let instructions = main.body.instrs.iter().collect::<Vec<_>>();
    assert_eq!(
        instructions
            .iter()
            .filter(|instruction| {
                // The entry's `index` is qualified beside the library's.
                matches!(&****instruction, MirInstr::Call { func, .. }
                    if func.0 == "index" || func.0.ends_with("$$$index"))
            })
            .count(),
        1,
        "the dynamic index expression must be evaluated once"
    );
    let addresses = mojito::mir::operand_addresses(main, &mir.declarations);
    let retained = instructions
        .iter()
        .find_map(|instruction| match &***instruction {
            MirInstr::Call { func, args, .. } if func.0 == "bump" => {
                args.first().and_then(|arg| addresses.made(*arg))
            }
            _ => None,
        })
        .expect("mut actual retains a caller place");
    assert_eq!(retained.through, Some(retained.root));
    assert!(matches!(
        main.var_tys.get(&retained.root).map(Ty::kind),
        Some(TyKind::Ref(_))
    ));
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn nominal_setter_mir_orders_receiver_index_and_rhs_evaluation() {
    let src = "@fieldwise_init\nstruct Box(Copyable, Movable):\n    var value: Int\n    def __getitem__(self, index: Int) -> Int:\n        return self.value\n    def __setitem__(mut self, index: Int, value: Int):\n        self.value = value + index\n\n@fieldwise_init\nstruct Outer(Copyable, Movable):\n    var box: Box\n    def __getitem__(ref self, index: Int) -> ref[origin_of(self.box)] Box:\n        return self.box\n\ndef rhs() -> Int:\n    return 40\n\ndef receiver_index() -> Int:\n    return 0\n\ndef index() -> Int:\n    return 2\n\ndef main():\n    var outer = Outer(Box(0))\n    outer[receiver_index()][index()] = rhs()\n";
    let checked = mojito::check_program(&linked(src)).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let instructions = main.body.instrs.iter().collect::<Vec<_>>();
    let call_position = |name: &str| {
        instructions
            .iter()
            .position(|instruction| {
                // An entry name beside a library one is module-qualified.
                matches!(&***instruction, MirInstr::Call { func, .. }
                    if func.0 == name || func.0.ends_with(&format!("$$${name}")))
            })
            .unwrap_or_else(|| panic!("call to {name} lowered"))
    };
    let rhs = call_position("rhs");
    let receiver = call_position("receiver_index");
    let index = call_position("index");
    let setter = instructions
        .iter()
        .position(|instruction| accessor_call(instruction, "Box.__setitem__").is_some())
        .expect("nominal setter lowered");
    assert!(receiver < index && index < rhs && rhs < setter);
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn union_interior_return_keeps_every_possible_generation() {
    use mojito::{OriginSeg, check_program};

    let src = "def choose(ref left: List[Int], ref right: List[Int], flag: Bool) -> ref[origin_of(left)._get_owned_interior[\"element\"], origin_of(right)._get_owned_interior[\"element\"]] Int:\n    if flag:\n        return left[0]\n    return right[0]\n\ndef main():\n    var left: List[Int] = [1]\n    var right: List[Int] = [2]\n    ref selected = choose(left, right, True)\n    print(len(left), len(right))\n    print(selected)\n";
    let program = parse(src).expect("parse");
    let checked = check_program(&program).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");

    let loans = nested_instructions(&main.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::EstablishLoans {
                reference, loans, ..
            } if main.var_names[*reference as usize] == "selected" => Some(loans),
            _ => None,
        })
        .expect("the union-valued reference establishes a grouped generation");
    let mut roots: Vec<_> = loans
        .iter()
        .filter_map(|loan| {
            let origin = loan.interior.as_ref()?;
            origin
                .path
                .iter()
                .any(|segment| matches!(segment, OriginSeg::Interior(name) if name.known().map(String::as_str) == Some("element")))
                .then_some(origin.root)
        })
        .collect();
    roots.sort_unstable();
    roots.dedup();
    assert_eq!(roots.len(), 2, "both union members must survive lowering");
}

#[test]
fn checked_lowering_records_declaration_contracts() {
    use mojito::check_program;
    let src = "@fieldwise_init\nstruct Box:\n    var value: Int\n    def get(ref self) -> ref[self.value] Int:\n        return self.value\n\ndef plain() -> Int:\n    return 1\n\ndef failing() raises:\n    raise Error(\"boom\")\n\ndef main():\n    print(plain())\n    try:\n        failing()\n    except err:\n        print(err)\n";
    let program = parse(src).expect("parse");
    let checked = check_program(&program).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let signature = |name: &str| mir.declarations.signature(name);
    assert_eq!(signature("main").ret_ty(), Ty::none());
    assert!(!signature("main").raises());
    assert_eq!(signature("plain").ret_ty(), Ty::int());
    assert!(signature("failing").raises());
    assert_eq!(signature("__toplevel__").ret_ty(), Ty::none());
    // The ref-returning method records the checked fact without reading
    // source return syntax.
    assert!(signature("Box.get").returns_reference());
    let declaration = |name: &str| {
        mir.declarations
            .functions
            .iter()
            .find(|declaration| declaration.lowered_name == name)
            .unwrap_or_else(|| panic!("declaration '{name}' recorded"))
    };
    assert_eq!(declaration("plain").ret_ty, Ty::int());
    assert!(declaration("failing").raises);
    assert!(!declaration("plain").raises);
}

#[test]
fn recursively_lifted_declarations_preserve_checked_call_abis() {
    // `inner`'s body, a method of its storage struct nested in `middle`'s.
    const DEEP: &str = "outer$middle$__storage.middle$inner$__storage.inner";
    let src = "def outer() raises -> Int:\n    var base = 40\n    def middle() raises {base} -> Int:\n        def inner(head: Int, /, tail: Int = 0, *, bump: Int = 0) raises {base} -> Int:\n            return base + head + tail + bump\n        return inner(1, bump=1)\n    return middle()\n\ndef main():\n    try:\n        print(outer())\n    except error:\n        print(error)\n";
    let mir = lower_program(&linked(src)).expect("checked lowering");
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let declaration = mir
        .declarations
        .functions
        .iter()
        .find(|declaration| declaration.lowered_name == DEEP)
        .expect("deep declaration");
    // The closure's body is a method of its storage struct: the receiver is
    // the storage, and the lists name the source's own parameters.
    assert!(declaration.has_receiver);
    assert_eq!(declaration.param_names, ["head", "tail", "bump"]);
    assert_eq!(declaration.param_types.len(), 3);
    assert_eq!(declaration.defaults.len(), 3);
    assert!(declaration.defaults[1].is_some());
    assert!(declaration.defaults[2].is_some());
    assert_eq!(declaration.required, [true, false, false]);
    assert_eq!(declaration.positional_only, Some(1));
    assert_eq!(declaration.keyword_only, Some(2));
    assert!(declaration.raises);
    assert_eq!(declaration.ret_ty, Ty::int());
    assert_eq!(declaration.ref_params, [false, false, false]);
    let function = &mir
        .functions
        .iter()
        .find(|(name, _)| name == DEEP)
        .expect("deep function")
        .1;
    assert_eq!(
        mojito::mir::signature_findings(DEEP, function, mir.declarations.signature(DEEP)),
        Vec::<String>::new()
    );
}

#[test]
fn recursively_lifted_reference_return_keeps_its_checked_contract() {
    let src = "def main():\n    var value = 40\n    def middle(mut middle_item: Int):\n        def inner(ref inner_item: Int) -> ref[inner_item] Int:\n            return inner_item\n        ref alias = inner(middle_item)\n        alias += 2\n    middle(value)\n";
    let mir = lower_program(&linked(src)).expect("checked lowering");
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let declaration = mir
        .declarations
        .functions
        .iter()
        .find(|declaration| declaration.lowered_name == "main$middle$inner")
        .expect("deep reference-returning declaration");
    assert_eq!(declaration.ret_ty, Ty::int());
    assert_eq!(declaration.ref_params, [true]);
}

#[test]
fn by_value_operands_name_no_storage() {
    // Upstream passes a register-passable `read` operand as a value naming
    // no storage: a builtin `Pointer` method's receiver, a pointer
    // getter's receiver, a register-passable copy source, a value getter's
    // `SIMD` receiver, and the setter's updated value.
    let source = "from std.memory.alloc import unsafe_alloc\n\nstruct C(Copyable, RegisterPassable):\n    var v: Int\n\n    def __init__(out self, v: Int):\n        self.v = v\n\n    def __init__(out self, *, copy: Self):\n        self.v = copy.v + 1\n\ndef main():\n    var p: Pointer[Int, MutUntrackedOrigin] = unsafe_alloc[Int](2)\n    p[0] = 1\n    print(p[0], p.__int__() != 0)\n    p.unsafe_free()\n    var c = C(1)\n    var d = C(copy=c)\n    print(c.v, d.v)\n    var v = SIMD[DType.int32, 4](1, 2, 3, 4)\n    v[2] += 5\n    print(v[2])\n";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile by-value operands");
    let mir = compiled.mir().clone();
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main MIR")
        .1;
    let instructions = nested_instructions(&main.body);
    let addresses = mojito::mir::operand_addresses(main, &mir.declarations);
    let receivers: Vec<_> = instructions
        .iter()
        .filter_map(|instruction| called_method(instruction))
        .filter(|call| call.method == "unsafe_free" || call.method == "__int__")
        .map(|call| addresses.made(call.recv))
        .collect();
    assert_eq!(receivers.len(), 2, "{instructions:#?}");
    assert!(receivers.iter().all(Option::is_none), "{receivers:#?}");
    let pointer_reads: Vec<_> = instructions
        .iter()
        .filter_map(|instruction| accessor_call(instruction, "Pointer.__getitem__"))
        .map(|call| addresses.made(call.recv))
        .collect();
    assert!(!pointer_reads.is_empty(), "{instructions:#?}");
    assert!(pointer_reads.iter().all(Option::is_none));
    let copies: Vec<_> = instructions
        .iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0.contains("__copyinit__") => Some(
                args.iter()
                    .map(|reg| addresses.made(*reg))
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .collect();
    assert_eq!(copies.len(), 1, "{instructions:#?}");
    assert!(copies[0].iter().all(Option::is_none));
    let getters: Vec<_> = instructions
        .iter()
        .filter_map(|instruction| called_method(instruction))
        .filter(|call| {
            call.method.starts_with("__getitem")
                && !call
                    .resolved
                    .is_some_and(|symbol| symbol.starts_with("Pointer."))
        })
        .map(|call| addresses.made(call.recv))
        .collect();
    assert_eq!(getters.len(), 2, "{instructions:#?}");
    assert!(getters.iter().all(Option::is_none), "{getters:#?}");
    let stored: Vec<_> = instructions
        .iter()
        .filter_map(|instruction| called_method(instruction))
        .filter(|call| call.method == "__setitem__")
        .map(|call| call.args.last().and_then(|value| addresses.made(*value)))
        .collect();
    assert_eq!(stored.len(), 1, "{instructions:#?}");
    assert!(stored[0].is_none());
}

#[test]
fn nested_def_statement_materializes_explicit_capture_modes_once() {
    use mojito::mir::UseMode;

    // Each declaration builds its closure's storage struct once, by its
    // captures' modes (`{var copied}` read once from its slot and passed to
    // the storage's `__init__` by value, naming no storage, `{var moved^}`
    // moved into it), and a call of the nested
    // `def` by name calls the storage's method on it: by value when it is
    // register-passable, by address when it is memory-only.
    let src = "def main():\n    var copied = 40\n    var moved: List[Int] = [40]\n    def snapshot() {var copied} -> Int:\n        return copied\n    def take() {var moved^} -> Int:\n        return moved[0]\n    print(snapshot(), take())\n";
    let mir = lower_program(&parse(src).expect("parse")).expect("checked lowering");
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    let instructions: Vec<_> = main.body.instrs.iter().collect();
    let addresses = mojito::mir::operand_addresses(main, &mir.declarations);
    let slot = |name: &str| {
        main.var_names
            .iter()
            .position(|candidate| candidate == name)
            .unwrap_or_else(|| panic!("slot '{name}'")) as u32
    };
    let call = |callee: &str| {
        let calls: Vec<_> = instructions
            .iter()
            .filter_map(|instruction| match &***instruction {
                MirInstr::Call { func, args, .. } if func.0 == callee => Some((
                    args,
                    args.iter()
                        .map(|arg| addresses.made(*arg))
                        .collect::<Vec<_>>(),
                )),
                _ => None,
            })
            .collect();
        assert_eq!(calls.len(), 1, "one call of {callee}");
        calls.into_iter().next().expect("one call")
    };
    let (init_args, init_places) = call("main$snapshot$__storage.__init__");
    assert!(
        init_places[0].is_none(),
        "a by-value capture names no storage"
    );
    assert!(
        instructions.iter().any(|instruction| matches!(
            &***instruction,
            MirInstr::LoadPlace { dest, place }
                if *dest == init_args[0] && place.root == slot("copied")
        )),
        "the capture is read from its slot"
    );
    assert_eq!(
        instructions
            .iter()
            .filter(
                |instruction| matches!(&****instruction, MirInstr::UseVar { var, mode, .. }
                if *var == slot("moved") && matches!(mode, UseMode::Move | UseMode::Forward))
            )
            .count(),
        1
    );
    let method_call = |callee: &str| {
        let calls: Vec<_> = instructions
            .iter()
            .filter_map(|instruction| called_method(instruction))
            .filter(|call| call.resolved == Some(callee))
            .map(|call| (call.args, addresses.made(call.recv)))
            .collect();
        assert_eq!(calls.len(), 1, "one call of {callee}");
        calls[0]
    };
    let (args, place) = method_call("main$snapshot$__storage.snapshot");
    assert!(args.is_empty());
    assert!(place.is_none(), "a register-passable storage is a value");
    let (args, place) = method_call("main$take$__storage.take");
    assert!(args.is_empty());
    assert_eq!(
        place.as_ref().map(|place| place.root),
        Some(slot("take")),
        "a memory-only storage is passed by address"
    );
    assert!(
        !instructions
            .iter()
            .any(|instruction| matches!(&***instruction, MirInstr::MakeClosure { .. })),
        "a call by name materializes no closure"
    );
}

#[test]
fn sibling_capture_holds_a_reference_to_the_sibling_storage() {
    // `helper` copies its capture, so its statement builds its storage
    // struct through the storage's `__init__` and keeps it in its slot;
    // `caller`'s storage holds a reference to that slot, never to `x`,
    // and `caller`'s body calls `helper`'s method on the storage it
    // reaches through that reference.
    let src = "def main():\n    var x = 1\n    def helper() {var x} -> Int:\n        return x\n    x = 2\n    def caller() {helper} -> Int:\n        return helper()\n    print(caller())\n";
    let mir = lower_program(&parse(src).expect("parse")).expect("checked lowering");
    let function = |name: &str| {
        &mir.functions
            .iter()
            .find(|(candidate, _)| candidate == name)
            .unwrap_or_else(|| panic!("{name} lowered"))
            .1
    };
    let main = function("main");
    let slot = |function: &MirFunction, name: &str| {
        function
            .var_names
            .iter()
            .position(|candidate| candidate == name)
            .unwrap_or_else(|| panic!("{name} slot")) as u32
    };
    let helper_slot = slot(main, "helper");
    let instructions: Vec<_> = main.body.instrs.iter().collect();
    assert!(
        !instructions
            .iter()
            .any(|instruction| matches!(&***instruction, MirInstr::MakeClosure { .. }))
    );
    let storage = instructions
        .iter()
        .find_map(|instruction| match &***instruction {
            MirInstr::Call { dest, func, .. } if func.0 == "main$helper$__storage.__init__" => {
                Some(*dest)
            }
            _ => None,
        })
        .expect("the declaration builds helper's storage");
    assert!(instructions.iter().any(|instruction| matches!(
        &***instruction,
        MirInstr::DefVar { var, src, .. } if *var == helper_slot && *src == storage
    )));
    let addresses = mojito::mir::operand_addresses(main, &mir.declarations);
    let captured = instructions
        .iter()
        .find_map(|instruction| match &***instruction {
            MirInstr::Call { func, args, .. } if func.0 == "main$caller$__storage.__init__" => {
                args.first().and_then(|arg| addresses.made(*arg))
            }
            _ => None,
        })
        .expect("caller's storage lends helper's slot");
    assert_eq!(captured.root, helper_slot);
    let caller_storage = mir
        .declarations
        .structure("main$caller$__storage")
        .expect("caller's storage is declared");
    assert!(matches!(
        caller_storage.fields.as_slice(),
        [(field, ty)] if field == "helper" && matches!(ty.kind(), TyKind::Ref(reference)
            if matches!(reference.referent.kind(), TyKind::Struct(name, _) if name == "main$helper$__storage"))
    ));
    let caller = function("main$caller$__storage.caller");
    let caller_instructions: Vec<_> = caller.body.instrs.iter().collect();
    let argument = caller_instructions
        .iter()
        .filter_map(|instruction| called_method(instruction))
        .find(|call| call.resolved == Some("main$helper$__storage.helper"))
        .map(|call| call.recv)
        .expect("caller calls helper directly");
    assert!(caller_instructions.iter().any(|instruction| matches!(
        &***instruction,
        MirInstr::LoadPlace { dest, place } if *dest == argument
            && place.root == slot(caller, "helper") && place.proj.is_empty()
    )));
}

#[test]
fn lifted_body_takes_its_storage_and_reads_captures_through_its_fields() {
    // `get` captures `k` by reference, so its storage's field is a `ref`
    // to `k`. Its lifted body is the storage's method, taking it as its
    // `read` receiver, and binds `k` to the reference that field stores,
    // and `twice`'s direct call of `get` calls the method on the storage
    // it reaches through its own capture of `get`.
    let src = "def main():\n    var k = 1\n    def get() {imm k} -> Int:\n        return k\n    def twice() {get} -> Int:\n        return get() + get()\n    k = 2\n    print(twice())\n";
    let mir = lower_program(&linked(src)).expect("checked lowering");
    let storage = mir
        .declarations
        .structure("main$get$__storage")
        .expect("get's storage is declared");
    assert!(matches!(
        storage.fields.as_slice(),
        [(field, ty)] if field == "k" && matches!(ty.kind(), TyKind::Ref(_))
    ));
    let declaration = mir
        .declarations
        .functions
        .iter()
        .find(|declaration| declaration.lowered_name == "main$get$__storage.get")
        .expect("get declared");
    assert!(declaration.has_receiver);
    assert_eq!(declaration.receiver_convention, None);
    assert!(declaration.param_names.is_empty());
    assert!(declaration.ref_params.is_empty());
    assert_eq!(declaration.enclosing, None);
    let get = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main$get$__storage.get")
        .expect("get lifted")
        .1;
    assert_eq!(get.n_params, 1);
    assert!(get.body.instrs.iter().any(|instruction| matches!(
        &**instruction,
        MirInstr::MakeRef { place, .. } if place.root == 0
            && matches!(place.proj.as_slice(), [Proj::Field(name)] if name == "k")
    )));
    let twice = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main$twice$__storage.twice")
        .expect("twice lifted")
        .1;
    let calls = twice
        .body
        .instrs
        .iter()
        .filter_map(|op| called_method(op))
        .filter(|call| call.resolved == Some("main$get$__storage.get") && call.args.is_empty())
        .count();
    assert_eq!(calls, 2, "twice calls get's method on its storage");
}

#[test]
fn forwarded_sibling_capture_parameter_keeps_its_storage_type() {
    let src = "def outer() -> Int:\n    var base = 40\n    def helper() {base} -> Int:\n        return base + 2\n    def middle() {helper} -> Int:\n        def inner() {helper} -> Int:\n            return helper()\n        return inner()\n    return middle()\n";
    let mir = lower_program(&linked(src)).expect("checked lowering");
    let middle = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "outer$middle$__storage.middle")
        .expect("middle lifted")
        .1;
    let helper_slot = middle
        .var_names
        .iter()
        .position(|name| name == "helper")
        .expect("forwarded helper slot") as u32;
    let storage = |ty: Option<&Ty>| {
        matches!(
            ty.map(Ty::kind),
            Some(TyKind::Ref(reference)) if matches!(reference.referent.kind(),
                TyKind::Struct(name, _) if name == "outer$helper$__storage")
        )
    };
    assert!(storage(middle.var_tys.get(&helper_slot)));
    let addresses = mojito::mir::operand_addresses(middle, &mir.declarations);
    let capture = middle
        .body
        .instrs
        .iter()
        .find_map(|instruction| match &**instruction {
            MirInstr::Call { func, args, .. }
                if func.0 == "outer$middle$__storage.middle$inner$__storage.__init__" =>
            {
                args.first().and_then(|arg| addresses.made(*arg))
            }
            _ => None,
        })
        .expect("inner's storage lends the forwarded helper");
    assert_eq!(capture.root, helper_slot);
    assert!(storage(capture.root_ty.as_ref()));
}

#[test]
fn same_named_block_defs_call_distinct_lifted_bodies() {
    // Nested `def`s share their function's scope, as at the pin: two in
    // different blocks are one overload set, so an identical signature is a
    // redefinition, and two signatures lift to two bodies.
    let identical = "def main():\n    if True:\n        def choose() -> Int:\n            return 1\n        print(choose())\n    if True:\n        def choose() -> Int:\n            return 42\n        print(choose())\n";
    assert!(
        lower_program(&parse(identical).expect("parse")).is_err(),
        "a redefinition with an identical signature is rejected"
    );
    let src = "def main():\n    if True:\n        def choose() -> Int:\n            return 1\n        print(choose())\n    if True:\n        def choose(x: Int) -> Int:\n            return x\n        print(choose(42))\n";
    let mir = lower_program(&parse(src).expect("parse")).expect("checked lowering");
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    let callees: std::collections::HashSet<_> = nested_instructions(&main.body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call { func, .. } if func.0.starts_with("main$choose") => Some(&func.0),
            _ => None,
        })
        .collect();
    assert_eq!(callees.len(), 2, "{callees:?}");
}

#[test]
fn nested_call_by_name_passes_its_closure_storage() {
    // A call of a nested `def` by name is a direct call of its lifted
    // body, the method of its closure's storage, on the declaration's
    // slot; no closure is made for it. The storage is a `read` receiver:
    // a `mut` capture writes its referent, not the storage.
    let src = "def outer(k: Int) -> Int:\n    var m = k\n    def cap(x: Int) {imm k} -> Int:\n        return k + x\n    def bump(x: Int) {mut m} -> Int:\n        m += x\n        return m\n    return cap(5) + bump(1)\n";
    let mir = lower_program(&linked(src)).expect("checked lowering");
    let outer = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "outer")
        .expect("outer lowered")
        .1;
    let slot = |name: &str| {
        outer
            .var_names
            .iter()
            .position(|candidate| candidate == name)
            .unwrap_or_else(|| panic!("slot {name}")) as u32
    };
    let instructions: Vec<_> = nested_instructions(&outer.body).into_iter().collect();
    assert!(
        !instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstr::MakeClosure { .. } | MirInstr::CallIndirect { .. }
        )),
        "no closure stands between the caller and the body"
    );
    for (callee, storage) in [
        ("outer$cap$__storage.cap", slot("cap")),
        ("outer$bump$__storage.bump", slot("bump")),
    ] {
        let (recv, args) = instructions
            .iter()
            .filter_map(|instruction| called_method(instruction))
            .find(|call| call.resolved == Some(callee))
            .map(|call| (call.recv, call.args))
            .unwrap_or_else(|| panic!("direct call of {callee}"));
        assert_eq!(args.len(), 1);
        assert!(instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstr::LoadPlace { dest, place } if *dest == recv && place.root == storage
        )));
    }
    let declaration = |name: &str| {
        mir.declarations
            .functions
            .iter()
            .find(|declaration| declaration.lowered_name == name)
            .unwrap_or_else(|| panic!("declaration {name}"))
    };
    assert_eq!(declaration("outer$cap$__storage.cap").ref_params, [false]);
    assert!(!declaration("outer$cap$__storage.cap").writes(0));
    assert!(!declaration("outer$bump$__storage.bump").writes(0));
    for storage in ["outer$cap$__storage", "outer$bump$__storage"] {
        assert!(
            mir.declarations
                .functions
                .iter()
                .filter(|declaration| declaration.lowered_name.starts_with(&format!("{storage}.")))
                .all(|declaration| !matches!(
                    declaration.receiver_convention,
                    Some(
                        mojito::ast::ArgConvention::Mut
                            | mojito::ast::ArgConvention::Var
                            | mojito::ast::ArgConvention::Deinit
                    )
                )),
            "{storage}'s methods write no `self`"
        );
    }
}

#[test]
fn closure_storage_carries_the_binders_its_body_names() {
    // The storage's parameters are the enclosing binders the closure
    // names, in its body as in its fields, as upstream's
    // `emitClosureInstance` collects them: `body` reads `n`, `sig` names
    // no enclosing binder. They are the struct's own, as upstream's
    // `liftClosure` declares them, reusing their spellings, and its
    // method reads `n` as the struct's, as `frame` names its storage at
    // its own `n`. The closure's own parameter `m` stays its method's,
    // which is nested in no other declaration.
    let src = "def frame[n: Int](v: Int) -> Int:\n    var x = v\n    def body() {var x} -> Int:\n        return x + n\n    def sig[m: Int](y: Int) {var x} -> Int:\n        return x + m + y\n    return body() + sig[7](1)\n";
    let mir = lower_program(&linked(src)).expect("checked lowering");
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let storage_parameters = |name: &str| {
        mir.declarations
            .structure(name)
            .unwrap_or_else(|| panic!("{name} declared"))
            .param_decls
            .iter()
            .map(|decl| decl.name().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(storage_parameters("frame$body$__storage"), ["n"]);
    assert!(storage_parameters("frame$sig$__storage").is_empty());
    let storage = mir
        .declarations
        .structure("frame$body$__storage")
        .expect("body's storage declared");
    assert!(
        storage
            .param_decls
            .iter()
            .all(|decl| &*decl.id().owner == "frame$body$__storage"),
        "{:?}",
        storage.param_decls
    );
    let body = mir
        .functions
        .iter()
        .find(|(name, _)| name == "frame$body$__storage.body")
        .expect("body is its storage's method");
    // `n` as the receiver's argument and as the body's read of it.
    let receiver = mir
        .declarations
        .signature(&body.0)
        .param_ty(0, &body.1)
        .expect("a typed receiver");
    let Some((_, arguments)) = receiver.kind().as_non_simd_struct() else {
        panic!("body's receiver is its storage")
    };
    let mut references: Vec<_> = arguments
        .iter()
        .filter_map(|argument| {
            argument
                .as_residual()
                .and_then(|expr| expr.as_decl_ref())
                .map(|reference| reference.id.clone())
        })
        .collect();
    references.extend(
        body.1
            .body
            .instrs
            .iter()
            .filter_map(|instruction| match &**instruction {
                MirInstr::Const {
                    k: mojito::mir::Const::Param(expr),
                    ..
                } => expr.as_decl_ref().map(|reference| reference.id.clone()),
                _ => None,
            }),
    );
    assert_eq!(references.len(), 2, "{references:?}");
    assert!(
        references
            .iter()
            .all(|id| &*id.owner == "frame$body$__storage"),
        "the method reads `n` as its storage's: {references:?}"
    );
    let method = mir
        .declarations
        .function("frame$sig$__storage.sig")
        .expect("sig is its storage's method");
    assert!(method.has_receiver);
    assert_eq!(method.enclosing, None);
    assert!(method.region_binders.is_empty());
    assert_eq!(
        method
            .param_decls
            .iter()
            .map(mojito::ParamDecl::name)
            .collect::<Vec<_>>(),
        ["m"]
    );
    assert_eq!(method.param_names, ["y"]);
    assert!(mojito::mir::verify::verify(&mir).is_empty());
}

#[test]
fn nested_def_closure_is_made_at_its_first_class_use() {
    // A nested `def` with reference captures only has no closure slot: a
    // function value of it is made where it is used, and a call by name
    // beside that use is still direct.
    let src = "def apply(f: def(Int) thin -> Int) -> Int:\n    return f(4)\n\ndef esc(k: Int) -> Int:\n    def ign(x: Int) -> Int:\n        return 3\n    return apply(ign) + ign(9)\n";
    let mir = lower_program(&linked(src)).expect("checked lowering");
    let esc = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "esc")
        .expect("esc lowered")
        .1;
    let instructions: Vec<_> = esc.body.instrs.iter().collect();
    let made = instructions
        .iter()
        .filter(|instruction| {
            matches!(&****instruction, MirInstr::MakeClosure { function, .. } if function == "esc$ign")
        })
        .count();
    assert_eq!(made, 1, "one closure, the argument of `apply`");
    assert!(!esc.var_names.iter().any(|name| name == "ign"));
    assert!(instructions.iter().any(|instruction| matches!(
        &***instruction,
        MirInstr::Call { func, .. } if func.0 == "esc$ign"
    )));
}

#[test]
fn nested_generic_bracket_value_makes_the_instance_closure() {
    // A bracket binding a generic nested `def`'s own parameters read as a
    // value makes the closure of that instance: the closure carries the
    // bracket's arguments for the elaborator to name it.
    let src = "def outer(x: Int) -> Int:\n    def inner[m: Int](y: Int) -> Int:\n        return y + m\n    var f = inner[1]\n    return f(x)\n";
    let mir = lower_program(&linked(src)).expect("checked lowering");
    let outer = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "outer")
        .expect("outer lowered")
        .1;
    let arguments: Vec<_> = outer
        .body
        .instrs
        .iter()
        .filter_map(|instruction| match &**instruction {
            MirInstr::MakeClosure {
                function,
                arguments,
                ..
            } if function == "outer$inner" => Some(arguments.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(arguments.len(), 1, "one closure, the bracket's");
    assert_eq!(arguments[0].len(), 1, "it binds `m`: {:?}", arguments[0]);
    assert!(mojito::mir::verify::verify(&mir).is_empty());
}

#[test]
fn copied_capture_lives_in_the_storage_slot() {
    // A call of a nested `def` by name is a direct call of its lifted body,
    // the storage's method, which takes its `var` capture's copy from the
    // storage the declaration builds in its slot.
    let src = "def outer(k: Int) -> Int:\n    var m = k\n    def vc(x: Int) {var m} -> Int:\n        return m + x\n    return vc(2)\n";
    let mir = lower_program(&linked(src)).expect("checked lowering");
    let outer = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "outer")
        .expect("outer lowered")
        .1;
    let instructions: Vec<_> = outer.body.instrs.iter().collect();
    let storage = outer
        .var_names
        .iter()
        .position(|name| name == "vc")
        .expect("the storage slot") as u32;
    assert!(instructions.iter().any(|instruction| matches!(
        &***instruction,
        MirInstr::DefVar { var, .. } if *var == storage
    )));
    assert!(!outer.var_names.iter().any(|name| name == "vc$m"));
    assert!(instructions.iter().any(|instruction| {
        called_method(instruction)
            .is_some_and(|call| call.resolved == Some("outer$vc$__storage.vc"))
    }));
    assert!(
        !instructions
            .iter()
            .any(|instruction| matches!(&***instruction, MirInstr::CallIndirect { .. }))
    );
}

#[test]
fn closure_value_is_its_storage_struct() {
    // A capture-list closure's value is its storage: a binding of it is a
    // slot of the storage struct, which the check named by the closure's
    // site, and the storage declares the `__call__` witness a call through
    // the value devirtualizes to.
    let src = "def outer(k: Int) -> Int:\n    var m = k\n    def vc(x: Int) {var m} -> Int:\n        return m + x\n    var g = vc\n    return g(2)\n";
    let mir = lower_program(&linked(src)).expect("checked lowering");
    let outer = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "outer")
        .expect("outer lowered")
        .1;
    let slot = outer
        .var_names
        .iter()
        .position(|name| name == "g")
        .expect("the binding's slot") as u32;
    assert!(matches!(
        outer.var_tys.get(&slot).map(Ty::kind),
        Some(TyKind::Struct(name, _)) if name == "outer$vc$__storage"
    ));
    assert!(outer.body.instrs.iter().any(|instruction| {
        called_method(instruction)
            .is_some_and(|call| call.resolved == Some("outer$vc$__storage.__call__"))
    }));
    assert!(
        mir.functions
            .iter()
            .any(|(name, _)| name == "outer$vc$__storage.__call__")
    );
}

#[test]
fn closure_storage_reference_fields_refer_through_its_origin_parameters() {
    // As upstream's `outlineAndPromoteOrigins`: the `imm k` capture's field
    // refers through the storage's own origin parameter, which the closure's
    // value applies to `k`'s place; the `var m` capture is owned and
    // promotes none.
    use mojito::TyArg;
    use mojito::origin::{Mutability, Origin, OriginParamId};
    let src = "def outer(v: Int) -> Int:\n    var k = v\n    var m = v\n    def f() {imm k, var m} -> Int:\n        return k + m\n    var g = f\n    return g()\n";
    let mir = lower_program(&linked(src)).expect("checked lowering");
    let storage = mir
        .declarations
        .structs
        .iter()
        .find(|declaration| declaration.name == "outer$f$__storage")
        .expect("the storage struct");
    assert!(matches!(
        storage.fields.as_slice(),
        [(k, reference), (m, owned)]
            if k == "k"
                && m == "m"
                && matches!(
                    reference.kind(),
                    TyKind::Ref(reference)
                        if reference.origin == Origin::Param(OriginParamId(0))
                            && reference.mutability == Mutability::Immutable
                )
                && !matches!(owned.kind(), TyKind::Ref(_))
    ));
    let outer = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "outer")
        .expect("outer lowered")
        .1;
    let slot = outer
        .var_names
        .iter()
        .position(|name| name == "g")
        .expect("the binding's slot") as u32;
    assert!(matches!(
        outer.var_tys.get(&slot).map(Ty::kind),
        Some(TyKind::Struct(_, arguments))
            if matches!(arguments.as_slice(), [TyArg::Origin(Origin::Place(_), ..)])
    ));
}

#[test]
fn closure_storage_holds_reference_captures_as_reference_values() {
    // As upstream's `ClosureEmitter`: a by-reference capture's field is an
    // ordinary `!lit.ref` field, which the storage's `__init__` stores with a
    // plain `lit.ref.store`. No field is declared `ref`.
    let src = "def outer(v: Int) -> Int:\n    var k = v\n    var m = v\n    def f() {imm k, var m} -> Int:\n        return k + m\n    var g = f\n    return g()\n";
    let mir = lower_program(&linked(src)).expect("checked lowering");
    let storage = mir
        .declarations
        .structs
        .iter()
        .find(|declaration| declaration.name == "outer$f$__storage")
        .expect("the storage struct");
    assert!(
        storage
            .fields
            .iter()
            .any(|(field, ty)| field == "k" && matches!(ty.kind(), TyKind::Ref(_)))
    );
    let members: Vec<_> = mir
        .functions
        .iter()
        .filter(|(name, _)| name.starts_with("outer$f$__storage."))
        .collect();
    let init = &members
        .iter()
        .find(|(name, _)| name == "outer$f$__storage.__init__")
        .expect("the storage initializer")
        .1;
    assert!(init.body.instrs.iter().any(|instr| matches!(
        &**instr,
        MirInstr::Store { place, src }
            if matches!(place.proj.as_slice(), [Proj::Field(field)] if field == "k")
                && matches!(init.reg_types.get(&src.0).map(Ty::kind), Some(TyKind::Ref(_)))
    )));
    assert!(!members.iter().any(|(_, function)| {
        function
            .body
            .instrs
            .iter()
            .any(|instr| matches!(&**instr, MirInstr::StoreRef { .. }))
    }));
}

#[test]
fn origin_specialized_function_values_use_indirect_call_mir() {
    let src = "def borrow[origin: Origin[mut=True]](ref[origin] value: Int) -> ref[origin] Int:\n    return value\n\ndef main():\n    var value = 40\n    var function = borrow[origin_of(value)]\n    ref result = function(value)\n    result += 2\n";
    let program = linked(src);
    let checked = mojito::check_program(&program).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    let addresses = mojito::mir::operand_addresses(main, &mir.declarations);
    // The bracket binds `origin` and its implicit `_mlir_origin` binder, so
    // the value is the constant of that instance of `borrow`.
    let mut instructions = main.body.instrs.iter();
    assert!(instructions.clone().any(|instruction| matches!(
        &**instruction,
        MirInstr::Const {
            k: mojito::mir::Const::FunctionInstance { function, .. },
            ..
        } if function == "borrow"
    )));
    assert!(instructions.any(|instruction| matches!(
        &**instruction,
        MirInstr::CallIndirect { args, .. }
            if matches!(args.as_slice(), [arg] if addresses.made(*arg).is_some())
    )));
}

#[test]
fn call_through_bound_applies_bracket_argument_as_attribute() {
    let source = "trait Pick:\n    def pick[k: Int](self) -> Int: ...\n\n@fieldwise_init\nstruct B(Copyable, Pick):\n    def pick[k: Int](self) -> Int:\n        return k\n\ndef through[T: Pick](t: T) -> Int:\n    return t.pick[2]()\n\ndef main():\n    print(through(B()))\n";
    let mir = driver_mir(source);
    let pick = nested_instructions(&mir_function(&mir, "through").body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::CallParam {
                callee,
                param_arg_regs,
                instantiated_args,
                ..
            } if callee.method() == "pick" => Some((param_arg_regs, instantiated_args)),
            _ => None,
        })
        .expect("a `pick` call through the bound");
    assert!(
        pick.0.iter().all(|argument| argument.value.is_none()),
        "{pick:?}"
    );
    assert!(
        matches!(pick.1.as_slice(), [mojito::types::TyArg::Val(_)]),
        "{pick:?}"
    );
}

#[test]
fn explicit_origin_selection_erases_semantic_arguments_and_types_function_constants() {
    let direct = "def choose[origin: Origin[mut=True]](ref[origin] value: Int) -> ref[origin] Int:\n    return value\n\ndef choose[origin: Origin[mut=True]](ref[origin] value: Float64) -> ref[origin] Float64:\n    return value\n\ndef main():\n    var value = 40\n    ref selected = choose[origin_of(value)](value)\n    selected += 2\n";
    let checked = mojito::check_program(&linked(direct)).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    assert!(main.body.instrs.iter().any(|instruction| matches!(
        &**instruction,
        MirInstr::Call {
            func,
            param_arg_regs,
            ..
        } if func.0.contains("choose")
            && param_arg_regs.iter().all(|argument| argument.value.is_none())
    )));
    assert!(!main.body.instrs.iter().any(
        |instruction| matches!(&**instruction, MirInstr::Call { func, .. } if func.0 == "origin_of")
    ));

    let contextual = "def choose[origin: Origin[mut=True]](ref[origin] value: Int) -> ref[origin] Int:\n    return value\n\ndef choose[origin: Origin[mut=True]](ref[origin] value: Float64) -> ref[origin] Float64:\n    return value\n\ndef main():\n    var value = 40\n    var function: def(ref[origin_of(value)] Int) thin -> ref[origin_of(value)] Int = choose[origin_of(value)]\n    ref selected = function(value)\n";
    let checked = mojito::check_program(&linked(contextual)).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    let function_register = main
        .body
        .instrs
        .iter()
        .find_map(|instruction| match &**instruction {
            MirInstr::Const {
                dest,
                k: mojito::mir::Const::FunctionInstance { function, .. },
            } if function.contains("choose") => Some(dest),
            _ => None,
        })
        .expect("selected function instance constant");
    assert!(matches!(
        main.reg_types.get(&function_register.0).map(Ty::kind),
        Some(mojito::TyKind::Func(_))
    ));
}

#[test]
fn callable_type_bound_is_retained_and_verifies_its_requirement_calls() {
    let src = "def apply[F: def(Int) -> Int](callback: F, value: Int) -> Int:\n    return callback(value)\n\ndef increment(value: Int) -> Int:\n    return value + 1\n\ndef main():\n    print(apply(increment, 41))\n";
    let mut mir = lower_program(&linked(src)).expect("checked lowering");
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    assert!(mojito::mir::verify::verify(&mir).is_empty());
    let apply = &mut mir
        .functions
        .iter_mut()
        .find(|(name, _)| name == "apply")
        .expect("generic apply lowered")
        .1;
    // A call through the bound is its `__call__` requirement's call.
    let (dest, callee, argument, target) = apply
        .body
        .instrs
        .iter()
        .find_map(|instruction| match &**instruction {
            MirInstr::MethodCall {
                dest,
                recv,
                method,
                args,
                resolved,
                ..
            } if method == "__call__" => Some((*dest, *recv, args[0], resolved.clone())),
            _ => None,
        })
        .expect("bounded callback calls its requirement");
    // A `def(...)` bound does not refine `RegisterPassable`, so the callee
    // is a reference to the parameter, as upstream's `read` argument is.
    let callee_ty = apply.reg_types.get(&callee.0).map(|ty| match ty.kind() {
        mojito::TyKind::Ref(reference) => reference.referent.kind(),
        kind => kind,
    });
    let Some(mojito::TyKind::Param {
        callable_bound: Some(contract),
        ..
    }) = callee_ty
    else {
        panic!("callee register must retain its bounded type parameter")
    };
    assert!(
        contract
            .as_func()
            .is_some_and(|func| func.params == [Ty::int()] && func.ret.is_int())
    );
    assert!(
        target
            .as_deref()
            .is_some_and(|target| target.contains("__trait_dispatch.__call__")),
        "bounded call retains an abstract checked dispatch target: {target:?}"
    );
    assert_eq!(apply.reg_types.get(&dest.0), Some(&Ty::int()));
    apply.reg_types.insert(argument.0, Ty::bool());
    let errors = mojito::mir::verify::verify(&mir);
    assert!(
        errors.iter().any(|error| error.contains("argument 0 of")),
        "the requirement's contract must independently verify argument types: {errors:?}"
    );
}

#[test]
fn nominal_indirect_call_mir_retains_and_verifies_the_selected_overload() {
    /// The selected target of `main`'s `__call__` method call: a call on a
    /// struct value is the call of that method, as upstream's `CallNode`
    /// resolves it; only the `def(...)` value goes indirect.
    fn nominal(program: &mut mojito::mir::MirProgram) -> &mut SymbolRef {
        program
            .functions
            .iter_mut()
            .find(|(name, _)| name == "main")
            .expect("main lowered")
            .1
            .body
            .instrs
            .iter_mut()
            .find_map(|instruction| match &mut **instruction {
                MirInstr::Call { func, .. } if func.0.starts_with("Choose.__call__") => {
                    Some(&mut func.0)
                }
                _ => None,
            })
            .expect("nominal __call__ method call lowered")
    }

    /// The selected target of `function_name`'s call through its
    /// `def(Int) -> Int` bound: its requirement's `__call__` method call, as
    /// `callable_type_bound_is_retained_and_verifies_its_requirement_calls`
    /// pins.
    fn bounded_target<'a>(
        program: &'a mut mojito::mir::MirProgram,
        function_name: &str,
    ) -> &'a mut Option<SymbolRef> {
        program
            .functions
            .iter_mut()
            .find(|(name, _)| name == function_name)
            .expect("function lowered")
            .1
            .body
            .instrs
            .iter_mut()
            .find_map(|instruction| match &mut **instruction {
                MirInstr::MethodCall {
                    method, resolved, ..
                } if method == "__call__" => Some(resolved),
                _ => None,
            })
            .expect("bounded call lowered")
    }

    let src = "@fieldwise_init\nstruct Choose(def(Int) -> Int):\n    def __call__(self, value: Bool) -> Int:\n        return 0\n\n    def __call__(self, value: Int) -> Int:\n        return value + 1\n\ndef invoke[F: def(Int) -> Int](callback: F) -> Int:\n    return callback(41)\n\ndef direct(callback: def(Int) thin -> Int) -> Int:\n    return callback(41)\n\ndef increment(value: Int) -> Int:\n    return value + 1\n\ndef main():\n    print(Choose()(41))\n    print(invoke(increment))\n    print(direct(increment))\n";
    let mut mir = lower_program(&linked(src)).expect("checked lowering");
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    assert_eq!(&**nominal(&mut mir), "Choose.__call__$ov$Int");
    assert_eq!(
        bounded_target(&mut mir, "invoke").as_deref(),
        Some("__trait_dispatch.__call__$ov$Int")
    );

    *bounded_target(&mut mir, "invoke") = Some(SymbolRef::new("__trait_dispatch.__call__$ov$Bool"));
    let errors = mojito::mir::verify::verify(&mir);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("does not match callable contract")),
        "the verifier must reject a stale abstract callable target: {errors:?}"
    );
    *bounded_target(&mut mir, "invoke") = Some(SymbolRef::new("__trait_dispatch.__call__$ov$Int"));

    *nominal(&mut mir) = SymbolRef::new("Choose.__call__$ov$Bool");
    let errors = mojito::mir::verify::verify(&mir);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("argument 0 of") && error.contains("declared Bool")),
        "the verifier must reject a stale/wrong nominal overload target: {errors:?}"
    );
    *nominal(&mut mir) = SymbolRef::new("Choose.__call__$ov$Int");

    // A struct value's call is its `__call__` method call: an indirect call
    // on one is no checked program's. Only the `def(...)` value's call in
    // `direct` goes indirect.
    let choose = {
        let main = &mir
            .functions
            .iter()
            .find(|(name, _)| name == "main")
            .expect("main lowered")
            .1;
        main.body
            .instrs
            .iter()
            .filter_map(|instruction| called_method(instruction))
            .find(|call| call.method == "__call__")
            .and_then(|call| main.reg_types.get(&call.recv.0).cloned())
            .expect("the receiver is typed")
    };
    let direct = &mut mir
        .functions
        .iter_mut()
        .find(|(name, _)| name == "direct")
        .expect("direct lowered")
        .1;
    let callee = direct
        .body
        .instrs
        .iter()
        .find_map(|instruction| match &**instruction {
            MirInstr::CallIndirect { callee, .. } => Some(*callee),
            _ => None,
        })
        .expect("indirect call lowered");
    direct.reg_types.insert(callee.0, choose);
    let errors = mojito::mir::verify::verify(&mir);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("is its `__call__` method call, not an indirect call")),
        "the verifier must reject a struct-typed indirect callee: {errors:?}"
    );
}

#[test]
fn nested_origin_specialization_loads_materialized_closure_with_bound_type() {
    use mojito::Origin;
    use mojito::origin::SigOrigin;

    let src = include_str!("../conformance/fixtures/nested_origin_specialized_function_value.mojo");
    let mir = lower_program(&linked(src)).expect("checked lowering");
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    // `borrow` captures nothing, so it has no closure slot: the type
    // application makes the closure where it stands, typed by the
    // checker's specialized callable type.
    assert!(!main.var_names.iter().any(|name| name == "borrow"));
    let specialized = main
        .body
        .instrs
        .iter()
        .find_map(|instruction| match &**instruction {
            MirInstr::MakeClosure { dest, function, .. } if function == "main$borrow" => {
                main.reg_types.get(&dest.0)
            }
            _ => None,
        })
        .expect("the bracket application makes the nested closure");
    assert!(
        specialized
            .as_func()
            .and_then(|func| func.ref_return.as_deref())
            .is_some_and(|signature| matches!(
                signature.origin,
                SigOrigin::Bound(Origin::Place(_))
            ))
    );
    assert!(main.body.instrs.iter().all(|instruction| !matches!(
        &**instruction,
        MirInstr::Const {
            k: mojito::mir::Const::Function(name),
            ..
        } if name == "borrow"
    )));
}

#[test]
fn pack_keyed_def_is_template_served_without_the_runtime_pack_marker() {
    use mojito::{TyKind, check_program};

    // A pack-keyed `def` that reads its collector is served by its template:
    // its declaration keeps the symbolic pack, and the ABI-only
    // `RuntimePack` marker a per-call clone used to carry never appears.
    let src = "def count[*Types: Copyable](*args: *Types) -> Int:\n    return len(args)\n\ndef main():\n    print(count(1, \"two\"))\n";
    let program = parse(src).expect("parse");
    let checked = check_program(&program).expect("check template");
    let mir = mojito::mir::emitted_program(&checked);
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    assert!(
        !mir.declarations
            .functions
            .iter()
            .any(|declaration| matches!(
                declaration.variadic.as_ref().map(Ty::kind),
                Some(TyKind::RuntimePack(_))
            )),
        "no clone carries the heterogeneous ABI marker"
    );
    assert!(
        mir.functions.iter().any(|(name, _)| name == "count"),
        "the template body is lowered"
    );
    assert!(
        mojito::mir::verify::verify(&mir).is_empty(),
        "verified body types must not leak the ABI-only RuntimePack marker"
    );
}

/// The authoritative compiler pipeline's MIR — includes the iterated
/// discover→elaborate→check fixpoint that monomorphizes inferred
/// bound-generic applications, which the raw `check_program` seam skips.
fn compiled_mir(src: &str) -> mojito::mir::MirProgram {
    let compiler = Compiler::default().with_snippet_module_scope();
    let program = compiler
        .compile_source(src, Path::new("mir_test.mojo"))
        .expect("compile");
    program.mir().clone()
}

fn function_names(mir: &mojito::mir::MirProgram) -> Vec<&str> {
    mir.functions
        .iter()
        .map(|(name, _)| name.as_str())
        .collect()
}

#[test]
fn inferred_bound_generic_call_is_served_by_its_template() {
    let mir = compiled_mir(
        "def ident[T: ImplicitlyCopyable & Movable](x: T) -> T:\n    return x\n\ndef main():\n    print(ident(2))\n",
    );
    let names = function_names(&mir);
    assert!(names.contains(&"ident"), "{names:?}");
    assert!(
        !names.iter().any(|name| name.starts_with("ident$")),
        "{names:?}"
    );
}

#[test]
fn inferred_iteration_def_is_served_by_its_template() {
    // An inferred `first(xs, -1)` over a trait-bound iterable is served by
    // the template; the elaborator instantiates it below MIR.
    let mir = compiled_mir(
        "from std.iter import Iterable\n\ndef first[C: Iterable](items: C, default: C.Element) -> C.Element:\n    for item in items:\n        return item.copy()\n    return default.copy()\n\ndef main():\n    var xs: List[Int] = [3, 4, 5]\n    print(first(xs, -1))\n",
    );
    let names = function_names(&mir);
    assert!(names.contains(&"first"), "{names:?}");
    assert!(
        !names.iter().any(|name| name.starts_with("first$")),
        "{names:?}"
    );
}

#[test]
fn chained_inferred_calls_are_served_by_their_templates() {
    // `outer` calls `inner` with its own binder; both templates serve every
    // call, so discovery mints no clone of either.
    let mir = compiled_mir(
        "def inner[T: ImplicitlyCopyable & Movable](x: T) -> T:\n    return x\n\ndef outer[T: ImplicitlyCopyable & Movable](x: T) -> T:\n    return inner(x)\n\ndef main():\n    print(outer(7))\n",
    );
    let names = function_names(&mir);
    assert!(names.contains(&"outer"), "{names:?}");
    assert!(names.contains(&"inner"), "{names:?}");
    assert!(
        !names
            .iter()
            .any(|name| name.starts_with("outer$") || name.starts_with("inner$")),
        "{names:?}"
    );
}

#[test]
fn conflicting_unrolled_occurrences_stay_on_the_abstract_path() {
    // `comptime for` unrolling duplicates one source occurrence with two
    // incompatible instantiations; the one check keeps the template, and the
    // elaborator below MIR instantiates each call.
    let mir = compiled_mir(
        "def ident[T: ImplicitlyCopyable & Movable](x: T) -> T:\n    return x\n\ndef walk[*Ts: ImplicitlyCopyable & Writable & Deinitable](*args: *Ts):\n    comptime for i in range(Ts.length):\n        print(ident(args[i]))\n\ndef main():\n    walk(1, \"s\")\n",
    );
    let names = function_names(&mir);
    assert!(names.contains(&"ident"), "{names:?}");
    assert!(
        !names.iter().any(|name| name.starts_with("ident$")),
        "{names:?}"
    );
}

#[test]
fn conflict_retained_template_keeps_dispatch_and_adapter_under_the_compiler() {
    // The `comptime for` unrolling records conflicting closed instantiations
    // at one source occurrence; the one check keeps the template, whose body
    // carries the `Iterator.__next__` requirement's dispatch and its
    // `CopyIteratorReference` adapter for the elaborator to resolve per
    // instance.
    let mir = compiled_mir(
        "from std.iter import Iterable\n\ndef first[C: Iterable](items: C, default: C.Element) -> C.Element:\n    for item in items:\n        return item.copy()\n    return default.copy()\n\ndef walk[*Ts: ImplicitlyCopyable & Writable & Deinitable](*args: *Ts):\n    comptime for i in range(Ts.length):\n        print(first([args[i], args[i]], args[i]))\n\ndef main():\n    walk(1, True)\n",
    );
    let names = function_names(&mir);
    assert!(names.contains(&"first"), "{names:?}");
    assert!(
        !names.iter().any(|name| name.starts_with("first$")),
        "{names:?}"
    );
    let template = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "first")
        .expect("retained template")
        .1;
    let rendered = format!("{template:?}");
    assert!(rendered.contains("__trait_dispatch.__next__"), "{rendered}");
    assert!(rendered.contains("CopyIteratorReference"), "{rendered}");
}

#[test]
fn generic_function_value_does_not_convert_to_a_concrete_callable() {
    // A generic template has no application to instantiate against, so
    // passing it where a concrete callable is expected is rejected at the
    // call, as at the pin.
    let error = Compiler::default()
        .with_snippet_module_scope()
        .compile_source(
            "def ident[T: ImplicitlyCopyable & Movable](x: T) -> T:\n    return x\n\ndef apply(cb: def(Int) thin -> Int, x: Int) -> Int:\n    return (cb)(x)\n\ndef main():\n    print(apply(ident, 41))\n",
            Path::new("mir_test.mojo"),
        )
        .expect_err("a generic function value is not a concrete callable");
    assert!(
        matches!(
            &error,
            mojito::CompilerError::Type(mojito::TypeError::BadCall { func, reason })
                if func == "apply" && reason.contains("value passed to 'cb' cannot be converted")
        ),
        "{error}"
    );
}

#[test]
fn subtree_loan_shapes_verify_terminal_only() {
    fn establish_loans(program: &mut mojito::mir::MirProgram) -> &mut mojito::mir::MirInstr {
        program
            .functions
            .iter_mut()
            .find(|(name, _)| name == "main")
            .expect("main lowered")
            .1
            .body
            .instrs
            .iter_mut()
            .find(|instruction| matches!(&***instruction, MirInstr::EstablishLoans { .. }))
            .expect("subtree binding establishes loans")
    }

    // A subtree-origin pointer binding establishes a loan whose interior
    // path may end in — but never continue past — the subtree segment, and
    // transfer destination domains never carry one.
    let src = "@fieldwise_init\nstruct Buf:\n    var value: Int\n\n    def view(ref self) -> Pointer[Int, origin_of(self)._subtree]:\n        return Pointer(to=self.value).unsafe_origin_cast[\n            origin_of(self)._subtree\n        ]()\n\ndef main():\n    var b = Buf(3)\n    var p = b.view()\n    print(p[])\n";
    let mut mir = lower_program(&parse(src).expect("parse")).expect("checked lowering");
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    assert!(mojito::mir::verify::verify(&mir).is_empty());

    // A non-terminal subtree segment is a malformed origin path.
    {
        let MirInstr::EstablishLoans { loans, .. } = establish_loans(&mut mir) else {
            unreachable!("filtered to EstablishLoans")
        };
        let loan = loans.first_mut().expect("subtree loan present");
        let interior = loan
            .interior
            .get_or_insert_with(|| mojito::mir::MirInteriorOrigin {
                root: loan.place.root,
                path: vec![mojito::origin::OriginSeg::Subtree],
            });
        interior.path = vec![
            mojito::origin::OriginSeg::Subtree,
            mojito::origin::OriginSeg::Interior("element".into()),
        ];
    }
    let errors = mojito::mir::verify::verify(&mir);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("non-terminal subtree segment")),
        "the verifier must reject a non-terminal subtree segment: {errors:?}"
    );

    // A terminal subtree segment is the accepted conservative shape.
    {
        let MirInstr::EstablishLoans { loans, .. } = establish_loans(&mut mir) else {
            unreachable!("filtered to EstablishLoans")
        };
        let interior = loans
            .first_mut()
            .and_then(|loan| loan.interior.as_mut())
            .expect("interior installed above");
        interior.path = vec![mojito::origin::OriginSeg::Subtree];
    }
    assert!(mojito::mir::verify::verify(&mir).is_empty());

    // Transfer destination domains name exact generations, never subtree.
    {
        let MirInstr::EstablishLoans {
            reference,
            dest_interior,
            ..
        } = establish_loans(&mut mir)
        else {
            unreachable!("filtered to EstablishLoans")
        };
        *dest_interior = Some(mojito::mir::MirInteriorOrigin {
            root: *reference,
            path: vec![mojito::origin::OriginSeg::Subtree],
        });
    }
    let errors = mojito::mir::verify::verify(&mir);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("destination domain contains a subtree segment")),
        "the verifier must reject a subtree transfer destination: {errors:?}"
    );
}

#[test]
fn bare_element_call_lowers_getter_call_then_call_method() {
    fn collect_instructions<'mir>(
        block: &'mir mojito::mir::MirBlock,
        out: &mut Vec<&'mir MirInstr>,
    ) {
        for instruction in &block.instrs {
            if let MirInstr::Try {
                body,
                handlers,
                orelse,
                ..
            } = &**instruction
            {
                collect_instructions(body, out);
                for handler in handlers {
                    collect_instructions(&handler.block, out);
                }
                if let Some(orelse) = orelse {
                    collect_instructions(orelse, out);
                }
            }
            out.push(instruction);
        }
    }

    // One source Call node yields the getter call feeding the element's
    // `__call__` method call, as upstream resolves `c[0](3)` as
    // `c[0].__call__(3)`; a raising getter keeps its raise on the getter
    // call while the non-raising __call__ stays clean.
    let source = "@fieldwise_init\nstruct Doubler(def(Int) -> Int, ImplicitlyCopyable):\n    var gain: Int\n    def __call__(self, x: Int) -> Int:\n        return x * self.gain\n\n@fieldwise_init\nstruct Container(Copyable):\n    var first: Doubler\n    def __getitem__(self, index: Int) raises -> Doubler:\n        if index != 0:\n            raise Error(\"index out of range\")\n        return self.first\n\ndef main():\n    var c: Container = Container(Doubler(2))\n    try:\n        print(c[0](3))\n    except e:\n        print(\"caught\")\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile bare element call");
    let mir = compiled.mir().clone();
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let mut instructions = Vec::new();
    collect_instructions(&main.body, &mut instructions);
    let getter = instructions
        .iter()
        .filter_map(|instruction| called_method(instruction))
        .find(|call| call.resolved == Some("Container.__getitem__"))
        .expect("the subscript calls its getter");
    assert!(
        getter.raises.is_some(),
        "getter raise stays on the getter call"
    );
    let call = instructions
        .iter()
        .filter_map(|instruction| called_method(instruction))
        .find(|call| call.method == "__call__" && call.resolved == Some("Doubler.__call__"))
        .map(|call| call.raises)
        .expect("the element's call is its __call__ method call");
    assert!(call.is_none(), "__call__ carries no raise of its own");
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn multi_index_element_call_lowers_getter_call_then_call_method() {
    let source = "@fieldwise_init\nstruct Doubler(def(Int) -> Int, ImplicitlyCopyable):\n    var gain: Int\n    def __call__(self, x: Int) -> Int:\n        return x * self.gain\n\n@fieldwise_init\nstruct Grid(Copyable):\n    var first: Doubler\n    def __getitem__(self, row: Int, column: Int) -> Doubler:\n        return self.first\n\ndef main():\n    var g: Grid = Grid(Doubler(3))\n    print(g[1, 1](4))\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile multi-index element call");
    let mir = compiled.mir().clone();
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let instructions = main.body.instrs.iter().collect::<Vec<_>>();
    let getter = instructions
        .iter()
        .filter_map(|instruction| called_method(instruction))
        .find(|call| call.resolved == Some("Grid.__getitem__"))
        .expect("the two-index subscript calls its getter");
    assert_eq!(getter.args.len(), 2, "{instructions:#?}");
    assert!(
        instructions
            .iter()
            .filter_map(|instruction| called_method(instruction))
            .any(|call| call.method == "__call__" && call.resolved == Some("Doubler.__call__"))
    );
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn stored_span_iterator_lends_the_span_place() {
    // A view-returning method on a named view receiver lends the receiver
    // place itself (the Span local) beside the storage the view borrows (the
    // List), so the stored iterator keeps its source view alive.
    let source = "def main():\n    var xs: List[Int] = [1, 2, 3]\n    var sp = Span(xs)\n    var it = sp.__iter__()\n    print(it.__len__())\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile the stored Span iterator");
    let mir = compiled.mir().clone();
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main MIR")
        .1;
    let var = |name: &str| {
        main.var_names
            .iter()
            .position(|candidate| candidate == name)
            .expect("named variable")
    };
    let (xs, sp, it) = (var("xs"), var("sp"), var("it"));
    let loans = main
        .body
        .instrs
        .iter()
        .find_map(|instruction| match &**instruction {
            MirInstr::EstablishLoans {
                reference, loans, ..
            } if *reference as usize == it => Some(loans),
            _ => None,
        })
        .expect("the stored iterator establishes loans");
    assert!(
        loans.iter().any(|loan| {
            loan.place.root as usize == sp
                && loan.place.proj.is_empty()
                && !loan.mutable
                && loan.interior.is_none()
        }),
        "the iterator lends the Span place itself: {loans:#?}"
    );
    assert!(
        loans.iter().any(|loan| loan.place.root as usize == xs),
        "and still the List the Span borrows: {loans:#?}"
    );
}

#[test]
fn closed_aggregate_parameter_argument_has_no_runtime_form() {
    // `tup[(1, Q(8))]()`: the tuple is the application of its constructors,
    // which the elaborator evaluates, so the caller builds no `Q` or `Tuple`
    // and passes the application as the parameter's attribute.
    let source = "@fieldwise_init\nstruct Q(ImplicitlyCopyable):\n    var a: Int\n\ndef tup[p: Tuple[Int, Q]]():\n    print(p[1].a)\n\ndef main():\n    tup[(1, Q(8))]()\n";
    let linked = mojito::link_source(source, Path::new("mir_test.mojo")).expect("link error");
    let program = mojito::elaborate(linked).expect("elaborate");
    let checked = mojito::check_program(&program).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    assert!(!main.body.instrs.iter().any(
        |instruction| matches!(&**instruction, MirInstr::Call { func, .. } if func.0 == "Tuple" || func.0 == "Q")
    ));
    let (slots, arguments) = main
        .body
        .instrs
        .iter()
        .find_map(|instruction| match &**instruction {
            MirInstr::Call {
                func,
                param_arg_regs,
                instantiated_args,
                ..
            } if func.0 == "tup" => Some((param_arg_regs, instantiated_args)),
            _ => None,
        })
        .expect("tup call");
    assert!(
        matches!(slots.as_slice(), [slot] if slot.value.is_none() && slot.expr.is_none()),
        "{slots:?}"
    );
    assert!(
        matches!(arguments.as_slice(), [argument] if argument.as_residual().is_some()),
        "{arguments:?}"
    );
}

#[test]
fn forwarded_callable_binder_has_no_runtime_form() {
    // `g[f]()` forwards the enclosing callable binder as the call's
    // attribute alone, as Mojo's does. A call through a generic callable
    // binder (`F[f]()`) carries the check's solution as its instantiated
    // arguments, as `#kgen.bind_params` does, so it forwards `f` the same
    // way.
    let source = "def seven() -> Int:\n    return 7\n\ndef g[f: def() thin -> Int]() -> Int:\n    return f()\n\ndef fwd[f: def() thin -> Int]() -> Int:\n    return g[f]()\n\ndef ap[F: def[f: def() thin -> Int]() thin -> Int, f: def() thin -> Int]() -> Int:\n    return F[f]()\n\ndef main():\n    print(fwd[seven]())\n    print(ap[g, seven]())\n";
    let linked = mojito::link_source(source, Path::new("mir_test.mojo")).expect("link error");
    let program = mojito::elaborate(linked).expect("elaborate");
    let checked = mojito::check_program(&program).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let body = |name: &str| {
        &mir.functions
            .iter()
            .find(|(function, _)| function == name)
            .expect("function lowered")
            .1
            .body
            .instrs
    };
    let forwarded = body("fwd")
        .iter()
        .find_map(|instruction| match &**instruction {
            MirInstr::Call {
                func,
                param_arg_regs,
                ..
            } if func.0 == "g" => Some(param_arg_regs),
            _ => None,
        })
        .expect("g call");
    assert!(
        matches!(forwarded.as_slice(), [argument] if argument.value.is_none()),
        "{forwarded:?}"
    );
    let (indirect, instantiated) = body("ap")
        .iter()
        .find_map(|instruction| match &**instruction {
            MirInstr::CallIndirect {
                param_arg_regs,
                instantiated_args,
                ..
            } => Some((param_arg_regs, instantiated_args)),
            _ => None,
        })
        .expect("F call");
    assert!(
        matches!(indirect.as_slice(), [argument] if argument.value.is_none())
            && instantiated.len() == 1,
        "{indirect:?} {instantiated:?}"
    );
}

#[test]
fn lone_struct_dunder_operator_names_its_method() {
    // A struct operator is its dunder call: the checker names the selected
    // dunder even when it is the struct's only declaration, and a scalar
    // operator names `SIMD`'s library dunder.
    let instructions = instrs(
        "struct S(Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __add__(self, o: Int) -> Int:\n        return self.v + o\n\ndef main():\n    var s = S(4)\n    var n = 1\n    print(s + 1)\n    print(n + 2)\n",
    );
    let resolved = instructions
        .iter()
        .filter_map(called_method)
        .filter(|call| call.method == "__add__")
        .map(|call| call.resolved)
        .collect::<Vec<_>>();
    assert_eq!(
        resolved,
        [Some("S.__add__"), Some("SIMD.__add__")],
        "{instructions:#?}"
    );
}

#[test]
fn owned_receiver_struct_operators_are_method_calls() {
    // `N(3) - 1` over `__sub__(deinit self, ...)` and `-(n^)` over
    // `__neg__(deinit self)` are their dunders' calls, as the spelled calls
    // are, passing the storage the callee consumes by address.
    let instructions = instrs(
        "struct N(Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __sub__(deinit self, o: Int) -> Int:\n        return self.v - o\n    def __neg__(deinit self) -> Int:\n        return -self.v\n\ndef main():\n    print(N(3) - 1)\n    var n = N(3)\n    print(-(n^))\n",
    );
    let calls = instructions
        .iter()
        .filter_map(called_method)
        .filter(|call| call.method == "__sub__" || call.method == "__neg__")
        .map(|call| {
            let addressed = instructions.iter().any(|instruction| {
                matches!(instruction, MirInstr::MakeRef { dest, .. } if *dest == call.recv)
            });
            (call.method, addressed)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        calls,
        [("__sub__", true), ("__neg__", true)],
        "{instructions:#?}"
    );
    assert!(
        !instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstr::BinOp {
                resolved: Some(_),
                ..
            }
        )),
        "{instructions:#?}"
    );
}

#[test]
fn chained_comparison_links_name_their_dunders() {
    // Each link of a chain is its dunder's call, as a lone operator is: a
    // struct's own, and a scalar's `SIMD` library dunder. The program is
    // lowered from source, so the library's declarations type the links.
    let checked = mojito::check_program(&linked(
        "struct S(ImplicitlyCopyable, Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __lt__(self, o: Self) -> Bool:\n        return self.v < o.v\n\ndef main():\n    var a = S(1)\n    var b = S(2)\n    var c = S(3)\n    print(a < b < c)\n    var n = 1\n    print(0 < n < 2)\n",
    ))
    .expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    // A later link runs in the `if` on the one before it.
    let mut resolved = mojito::mir::nested_instructions(&mir_function(&mir, "main").body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::BinOp { resolved, .. } => Some(resolved.as_deref()),
            instruction => called_method(instruction)
                .filter(|call| call.method == "__lt__")
                .map(|call| call.resolved),
        })
        .collect::<Vec<_>>();
    resolved.sort_unstable();
    assert_eq!(
        resolved,
        [
            Some("S.__lt__"),
            Some("S.__lt__"),
            Some("SIMD.__lt__"),
            Some("SIMD.__lt__")
        ]
    );
}

#[test]
fn bound_arithmetic_operator_calls_a_user_trait_requirement() {
    // `a + b` over a user trait declaring `__add__` is the requirement's
    // call, as `a.__add__(b)` is; `-a` is `a.__neg__()`.
    let mir = checked_program_mir(
        "trait Addy:\n    def __add__(self, other: Self) -> Self:\n        ...\n    def __neg__(self) -> Self:\n        ...\n\ndef add2[T: Addy & Deinitable](a: T, b: T) -> T:\n    return -(a + b)\n\ndef main():\n    pass\n",
    );
    assert_eq!(
        bound_operator_calls(&mir, "add2"),
        [
            ("__add__", Some("__trait_dispatch.__add__$ov$Self")),
            ("__neg__", Some("__trait_dispatch.__neg__$ov$"))
        ]
    );
}

#[test]
fn bound_comparison_names_its_requirement() {
    // A comparison through a `Comparable` bound is its requirement's call,
    // and the bound finds `__eq__` on the `Equatable` it refines, both
    // declared by the bundled library, whose declarations the driver's MIR
    // imports.
    let source = "def f[T: Comparable](a: T, b: T) -> Bool:\n    return a < b and a == b\n\ndef main():\n    print(f(1, 2))\n";
    let mir = checked_program_mir(source);
    assert_eq!(
        bound_operator_calls(&mir, "f"),
        [
            ("__lt__", Some("__trait_dispatch.__lt__$ov$Self")),
            ("__eq__", Some("__trait_dispatch.__eq__$ov$Self"))
        ]
    );
    let bounds = ["Comparable".to_string()];
    let mir = driver_mir(source);
    let equal = mir
        .declarations
        .bound_requirement(&bounds, "__trait_dispatch.__eq__$ov$Self")
        .expect("Equatable.__eq__");
    assert_eq!(
        (equal.name.as_str(), equal.param_conventions.as_slice()),
        ("__eq__", &[None][..])
    );
    assert!(
        mir.declarations
            .bound_requirement(&bounds, "__trait_dispatch.__hash__$ov$Self")
            .is_none()
    );
}

#[test]
fn bound_chain_links_call_their_requirement() {
    // A chained comparison's link through a bound is its requirement's
    // call, as the lone `a < b` is, never a `binary`.
    let mir = checked_program_mir(
        "def f[T: Comparable & ImplicitlyCopyable & Deinitable](a: T, b: T, c: T) -> Bool:\n    return a < b < c\n\ndef main():\n    print(f(1, 2, 3))\n",
    );
    assert_eq!(
        bound_operator_calls(&mir, "f"),
        [("__lt__", Some("__trait_dispatch.__lt__$ov$Self")); 2]
    );
}

#[test]
fn chained_comparison_operands_pass_their_address_unread() {
    // Each operand a link's dunder takes by address passes its place's
    // address in its read's stead, as a lone operator's does; the one read
    // is the first middle's, copied for the second link.
    let mir = checked_program_mir(
        "def f(a: String, b: String, c: String) -> Bool:\n    return a < b <= c\n\ndef main():\n    print(f(\"a\", \"b\", \"c\"))\n",
    );
    let instructions = nested_instructions(&mir_function(&mir, "f").body);
    let addresses = instructions
        .iter()
        .filter(|instruction| matches!(instruction, MirInstr::MakeRef { .. }))
        .count();
    assert_eq!(addresses, 4, "{instructions:#?}");
    let reads = instructions
        .iter()
        .enumerate()
        .filter_map(|(at, instruction)| match instruction {
            MirInstr::LoadPlace { dest, .. } => Some((at, *dest)),
            _ => None,
        })
        .collect::<Vec<_>>();
    let [(at, read)] = reads.as_slice() else {
        panic!("one read expected: {instructions:#?}");
    };
    assert!(
        matches!(instructions.get(at + 1), Some(MirInstr::CopyValue { value, .. }) if value == read),
        "{instructions:#?}"
    );
}

#[test]
fn chained_comparison_computed_middle_passes_by_value() {
    // A register-passable middle no place holds is its next link's receiver
    // by value, as a lone operator's is, never the address of a slot.
    let mir = checked_program_mir(
        "def side(n: Int) -> Int:\n    return n\n\ndef f(m: Int, k: Int) -> Bool:\n    return m > k + 50 < side(9) < 1000\n\ndef main():\n    print(f(100, 3))\n",
    );
    let function = mir_function(&mir, "f");
    let instructions = nested_instructions(&function.body);
    assert!(
        !instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstr::MakeRef { .. } | MirInstr::DefVar { .. }
        )),
        "{instructions:#?}"
    );
}

#[test]
fn a_concatenation_holds_a_value_parameter_in_its_own_slot() {
    // A register-passable `read` parameter among a concatenation's operands
    // lies in a slot of the call's, as one of a pack without unpacks does,
    // never at the parameter's address.
    let mir = checked_program_mir(
        "def show[*Ts: Writable](*args: *Ts) -> Int:\n    return args.__len__()\n\ndef f[*Ts: Writable](n: Int, *args: *Ts) -> Int:\n    return show(n, *args)\n\ndef main():\n    print(f(4, \"s\"))\n",
    );
    let function = mir_function(&mir, "f");
    assert_eq!(
        function
            .var_names
            .iter()
            .filter(|name| name.starts_with("$pack_element_r"))
            .count(),
        1,
        "{:?}",
        function.var_names
    );
}

#[test]
fn static_call_operand_interns_no_receiver_slot() {
    let mir = driver_mir(
        r"
struct Plain:
    @staticmethod
    def pick(count: Int) -> Int:
        return count * 10


struct Box[T: Copyable & Movable & Deinitable]:
    @staticmethod
    def pick(count: Int) -> Int:
        return count * 10


def main():
    print(Plain.pick(4))
    print(Box[String].pick(5))
    print(Plain.pick(1) + 1)
",
    );
    let names = &mir_function(&mir, "main").var_names;
    assert!(
        !names.iter().any(|name| name == "Plain" || name == "Box"),
        "{names:?}"
    );
}

#[test]
fn method_static_and_constructor_calls_evaluate_omitted_defaults() {
    let mir = driver_mir(
        r"
struct Box[n: Int]:
    var v: Int

    def __init__(out self, v: Int, scale: Int = Self.n * 2):
        self.v = v * scale

    def get[m: Int](self, x: Int = Self.n + m) -> Int:
        return self.v + x

    @staticmethod
    def make(k: Int = Self.n * 10) -> Int:
        return k


def main():
    var b = Box[2](1)
    print(b.get[5]())
    print(b.get[5](100))
    print(Box[4].make())
",
    );
    let main = mir_function(&mir, "main");
    // `print`'s own omitted `file` default is the library's, not `Box`'s.
    let defaults: Vec<(&str, usize)> = main
        .body
        .instrs
        .iter()
        .filter_map(|instruction| match &**instruction {
            MirInstr::Const {
                k: mojito::mir::Const::Param(application),
                ..
            } => match application.kind() {
                mojito::param_expr::ParamKind::Apply { function, args }
                    if function.starts_with("$default$Box.") =>
                {
                    Some((function.as_str(), args.len()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(
        defaults,
        [
            ("$default$Box.__init__$scale", 1),
            ("$default$Box.get$x", 2),
            ("$default$Box.make$k", 1),
        ]
    );
    let get_arities: Vec<usize> = main
        .body
        .instrs
        .iter()
        .filter_map(|op| called_method(op))
        .filter(|call| call.method == "get")
        .map(|call| call.args.len())
        .collect();
    assert_eq!(get_arities, [1, 1]);
}

#[test]
fn nested_and_bundled_calls_evaluate_omitted_defaults() {
    let mir = driver_mir(
        r#"
def outer[n: Int](k: Int) -> Int:
    var base = k

    def inner(x: Int, y: Int = n * 3) {imm base} -> Int:
        return base + x + y

    return inner(1) + inner(1, 2)


def main() raises:
    print(outer[2](10))
    with open("/dev/null", "r") as f:
        print(f.seek(0))
"#,
    );
    let calls = |name: &str| -> Vec<MirInstr> {
        mojito::mir::nested_instructions(&mir_function(&mir, name).body)
            .into_iter()
            .cloned()
            .collect()
    };
    let defaults = |instructions: &[MirInstr]| -> Vec<(String, usize)> {
        instructions
            .iter()
            .filter_map(|instruction| match instruction {
                MirInstr::Const {
                    k: mojito::mir::Const::Param(application),
                    ..
                } => match application.kind() {
                    mojito::param_expr::ParamKind::Apply { function, args }
                        if function.starts_with("$default$") =>
                    {
                        Some((function.to_string(), args.len()))
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect()
    };
    let outer = calls("outer");
    assert_eq!(
        defaults(&outer),
        [("$default$outer$inner$__storage.inner$y".to_string(), 1)]
    );
    // A call of the nested `def` by name is a call of its body, a method of
    // its closure's storage: the storage is the receiver, then `x`, then
    // `y`, filled or written.
    let inner_arities: Vec<usize> = outer
        .iter()
        .filter_map(|op| called_method(op))
        .filter(|call| call.resolved == Some("outer$inner$__storage.inner"))
        .map(|call| call.args.len())
        .collect();
    assert_eq!(inner_arities, [2, 2]);
    let main = calls("main");
    assert!(
        defaults(&main)
            .iter()
            .any(|(name, _)| name.ends_with("FileHandle.seek$whence")),
        "{:?}",
        defaults(&main)
    );
    let seek_arities: Vec<usize> = main
        .iter()
        .filter_map(|op| called_method(op))
        .filter(|call| call.method == "seek")
        .map(|call| call.args.len())
        .collect();
    assert_eq!(seek_arities, [2]);
}

#[test]
fn augmented_reference_getter_store_calls_the_dunder_in_place() {
    // `l[0] += x` through `List`'s reference getter calls `__iadd__` on the
    // element through the getter's handle and reads `x` where it lies; a
    // value getter's result goes to a `read` setter value in place.
    let source = "struct C(Copyable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __iadd__(mut self, rhs: Self):\n        self.v += rhs.v\n\nstruct Lent(Movable):\n    var first: C\n    def __init__(out self, var first: C):\n        self.first = first^\n    def __getitem__(self, i: Int) -> C:\n        return self.first.copy()\n    def __setitem__(mut self, i: Int, value: C):\n        self.first = value.copy()\n\ndef bump(mut l: List[C], x: C):\n    l[0] += x\n\ndef store(mut r: Lent, x: C):\n    r[0] += x\n\ndef main():\n    var l = List[C]()\n    l.append(C(3))\n    var x = C(4)\n    bump(l, x)\n    var r = Lent(C(2))\n    store(r, x)\n";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let drops = drop_elaborated(&compiled);
    let instrs = |name| {
        let function = mir_function(&drops, name);
        let addresses = mojito::mir::operand_addresses(function, &drops.declarations);
        (function.body.instrs.iter().collect::<Vec<_>>(), addresses)
    };
    let (bump, addresses) = instrs("bump");
    assert!(
        !bump.iter().any(|instr| match &***instr {
            MirInstr::ReadRef { .. } | MirInstr::WriteRef { .. } => true,
            MirInstr::UseVar { mode, .. } => *mode == UseMode::Move,
            MirInstr::Call { func, .. } => {
                func.0.contains("__copyinit__") || func.0.contains("__moveinit__")
            }
            _ => false,
        }),
        "{bump:#?}"
    );
    assert!(
        bump.iter()
            .filter_map(|instr| called_method(instr))
            .any(|call| {
                call.method == "__iadd__"
                    && addresses
                        .made(call.recv)
                        .is_some_and(|place| place.through.is_some())
                    && call
                        .args
                        .first()
                        .is_some_and(|arg| addresses.made(*arg).is_some())
            }),
        "{bump:#?}"
    );
    let (store, addresses) = instrs("store");
    assert!(
        store
            .iter()
            .filter_map(|instr| accessor_call(instr, "Lent.__setitem__"))
            .any(|call| call
                .args
                .last()
                .is_some_and(|value| addresses.made(*value).is_some())),
        "{store:#?}"
    );
}

#[test]
fn literal_conversion_binds_the_storage_it_names() {
    // `#pop.int_literal_convert<v> : T._mlir_type` is an attribute of the
    // `!kgen.simd` storage it names, so the binding's slot is that storage,
    // as upstream allocates it.
    let source = "def five() -> Int32:\n    \
                  var s = __mlir_attr[`#pop.int_literal_convert<`, (5).value, `> : `, Int32._mlir_type]\n    \
                  return Int32(mlir_value=s)\n\n\
                  def main():\n    print(five())\n";
    let checked = mojito::check_program(&linked(source)).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let five = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "five")
        .expect("five MIR")
        .1;
    let slot = five
        .var_names
        .iter()
        .position(|name| name == "s")
        .expect("s slot") as u32;
    assert!(
        matches!(
            five.var_tys.get(&slot).map(Ty::kind),
            Some(TyKind::KgenSimd { .. })
        ),
        "{five:#?}"
    );
}

#[test]
fn a_store_through_a_runtime_pointer_handle_destroys_its_droppable_pointee() {
    let source = r#"
struct Inner(Movable):
    var v: Int
    def __init__(out self, v: Int):
        self.v = v
    def __del__(deinit self):
        print("del", self.v)

def main():
    var b = Inner(1)
    var q = Pointer(to=b)
    q = Pointer(to=b)
    q[] = Inner(2)
    var n = 1
    var m = Pointer(to=n)
    m = Pointer(to=n)
    m[] = 2
    print(b.v, n)
"#;
    let compiled = Compiler::default()
        .compile_source(source, Path::new("store_through_handle.mojo"))
        .expect("compile store through handle");
    let mir = compiled.mir();
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main MIR")
        .1;
    let instructions = main.body.instrs.iter().collect::<Vec<_>>();
    let writes = instructions
        .iter()
        .enumerate()
        .filter_map(|(at, instruction)| match &***instruction {
            MirInstr::WriteRef { reference, .. } => Some((at, *reference)),
            _ => None,
        })
        .collect::<Vec<_>>();
    let [(inner_at, inner), (int_at, _)] = writes.as_slice() else {
        panic!("two writes through handles: {instructions:#?}");
    };
    assert!(
        matches!(
            &**instructions[inner_at - 1],
            MirInstr::PointerStorageDestroy { pointer, element, .. }
                if pointer == inner && element.to_string() == "Inner"
        ),
        "the droppable pointee is destroyed before the write: {instructions:#?}"
    );
    assert!(
        !matches!(
            &**instructions[int_at - 1],
            MirInstr::PointerStorageDestroy { .. }
        ),
        "a trivial pointee destroys nothing: {instructions:#?}"
    );
    assert!(mojito::mir::verify::verify(mir).is_empty());
}

#[test]
fn spread_pack_and_external_call_operands_are_values() {
    // Upstream passes a register-passable `read` pack by value, its
    // elements borrowed through the pack type's origin, and
    // `external_call` hands the C function its loaded operands: neither
    // keeps a place-table entry.
    let src = "from std.ffi import c_size_t, external_call\n\ndef show[*Ts: Writable](*args: *Ts):\n    comptime for i in range(args.__len__()):\n        print(args[i])\n\ndef fwd[*Ts: Writable](*args: *Ts):\n    show(*args)\n\ndef main():\n    fwd(1, \"two\")\n    var text = String(\"hello\")\n    var view = text.as_c_string_span()\n    print(external_call[\"strlen\", c_size_t](view))\n";
    let compiled = Compiler::default()
        .compile_source(src, Path::new("mir_test.mojo"))
        .expect("compile");
    let mir = compiled.mir();
    let fwd = mir_function(mir, "fwd");
    let fwd_addresses = mojito::mir::operand_addresses(fwd, &mir.declarations);
    let spreads = nested_instructions(&fwd.body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call {
                func,
                spread: Some(spread),
                args,
                ..
            } if func.0 == "show" => {
                Some(args.get(*spread).and_then(|arg| fwd_addresses.made(*arg)))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(
        matches!(spreads.as_slice(), [None]),
        "fwd's spread of show: {spreads:?}"
    );
    let main = mir_function(mir, "main");
    let main_addresses = mojito::mir::operand_addresses(main, &mir.declarations);
    let external = nested_instructions(&main.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::ExternalCall { symbol, args, .. } if symbol == "strlen" => Some(
                args.iter()
                    .map(|arg| main_addresses.made(*arg))
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .expect("external_call");
    assert!(external.iter().all(Option::is_none), "{external:?}");
}

/// An op that yields nothing has no destination, as upstream's op has no
/// result: a fence and a `void` external call, while a value-returning
/// external call keeps its own.
#[test]
fn an_op_yielding_nothing_lowers_with_no_destination() {
    let src = "from std.atomic import fence\nfrom std.ffi import c_size_t, external_call\n\ndef main():\n    fence()\n    var text = String(\"hello\")\n    print(external_call[\"strlen\", c_size_t](text.as_c_string_span()))\n";
    let compiled = Compiler::default()
        .compile_source(src, Path::new("mir_test.mojo"))
        .expect("compile");
    let mut fences = Vec::new();
    let mut calls = Vec::new();
    for (_, function) in &compiled.elaborated_mir().functions {
        for instruction in nested_instructions(&function.body) {
            match instruction {
                MirInstr::Atomic { op, dest, .. } if op.name() == "pop.fence" => fences.push(*dest),
                MirInstr::ExternalCall { symbol, dest, .. } => {
                    calls.push((symbol.clone(), dest.is_some()));
                }
                _ => {}
            }
        }
    }
    assert!(
        !fences.is_empty() && fences.iter().all(Option::is_none),
        "{fences:?}"
    );
    assert!(calls.contains(&("strlen".to_string(), true)), "{calls:?}");
    assert!(
        calls
            .iter()
            .all(|(symbol, defined)| *defined
                != matches!(symbol.as_str(), "mjrt_free" | "mjrt_abort")),
        "{calls:?}"
    );
}

#[test]
fn read_builtin_operand_is_its_storage_reference_or_a_value() {
    // Upstream's `input(prompt: String)` takes its memory-only `read` as a
    // `!lit.ref` of its storage: a named `String`'s slot, and a literal's
    // converted `String` temporary's.
    let src = "def main():\n    var prompt = String(\"name? \")\n    try:\n        print(input(prompt))\n        print(input(\"again? \"))\n    except e:\n        print(e)\n";
    let compiled = Compiler::default()
        .compile_source(src, Path::new("mir_test.mojo"))
        .expect("compile");
    let main = mir_function(compiled.mir(), "main");
    let instructions = nested_instructions(&main.body);
    let made = instructions
        .iter()
        .filter_map(|instruction| match instruction {
            MirInstr::MakeRef { dest, .. } => Some(*dest),
            _ => None,
        })
        .collect::<Vec<_>>();
    let addresses = mojito::mir::operand_addresses(main, &compiled.mir().declarations);
    let operands = instructions
        .iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0 == LangItem::Input.linked() => {
                Some((args[0], addresses.made(args[0]).is_some()))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    let [(named, _), (literal, literal_place)] = operands.as_slice() else {
        panic!("two input calls: {operands:?}");
    };
    assert!(made.contains(named), "the String prompt is a ref.make");
    assert!(
        made.contains(literal) && *literal_place,
        "the converted literal is a ref.make of its temporary"
    );
}

#[test]
fn a_generic_loop_binds_the_iter_requirements_implicit_pair() {
    // A `for` loop over a generic `Iterable` calls `__iter__(ref self)`
    // through the bound, binding its implicit `self_is_mut` and
    // `self_is_origin` from the iterable as `a.__iter__()` does; inlined
    // at a concrete struct, the call names the witness with the pair.
    let source = "@fieldwise_init\nstruct CellIter[mut: Bool, //, origin: Origin[mut=mut]](Iterator):\n    comptime Element = Int\n    var src: Pointer[Cell, Self.origin]\n    var done: Bool\n\n    def __next__(mut self) raises StopIteration -> Int:\n        if self.done:\n            raise StopIteration()\n        self.done = True\n        return self.src[].x\n\n\n@fieldwise_init\nstruct Cell(Iterable, Movable):\n    comptime IteratorType[\n        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]\n    ]: Iterator = CellIter[iterable_origin]\n    comptime Element = Int\n    var x: Int\n\n    def __iter__(ref self) -> Self.IteratorType[origin_of(self)]:\n        return CellIter(Pointer(to=self), False)\n\n\ndef count[T: Iterable](a: T) -> Int:\n    var n = 0\n    for _ in a:\n        n += 1\n    return n\n\n\n@always_inline(\"nodebug\")\ndef count_inline[T: Iterable](a: T) -> Int:\n    var n = 0\n    for _ in a:\n        n += 1\n    return n\n\n\ndef main():\n    var c = Cell(7)\n    print(count(c), count_inline(c))\n";
    let compiler = Compiler::default();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile a generic loop over a ref-self iterable");
    let count = &compiled
        .mir()
        .functions
        .iter()
        .find(|(name, _)| name == "count")
        .expect("count lowered")
        .1;
    let (decls, arguments) = count
        .body
        .instrs
        .iter()
        .find_map(|instruction| match &**instruction {
            MirInstr::CallParam {
                callee,
                param_decls,
                instantiated_args,
                ..
            } if callee.method() == "__iter__" => Some((param_decls, instantiated_args)),
            _ => None,
        })
        .expect("count calls __iter__");
    let names: Vec<&str> = decls.iter().map(mojito::ParamDecl::name).collect();
    assert_eq!(names, ["$self_is_mut", "$self_is_origin"]);
    assert_eq!(arguments.len(), 2, "{arguments:?}");
    assert_eq!(compiler.execute(&compiled).unwrap().output, "1 1\n");
}

#[test]
fn comptime_name_operand_declares_no_slot() {
    // `k` denotes a parameter expression, which each read materializes: an
    // operator's receiver and a call's by-value argument read no slot of it
    // but the one its binding declares.
    let mir = driver_mir(
        "def f[w: SIMDLength](x: SIMD[DType.int32, w]) -> Int:\n    comptime n: Int = w\n    \
         return n - 1\n\ndef main():\n    print(f(SIMD[DType.int32, 4](1)))\n",
    );
    let (_, function) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "f")
        .expect("f lowered");
    assert!(
        !function.var_names.iter().any(|name| name == "n"),
        "{:?}",
        function.var_names
    );
}

#[test]
fn materialized_accessor_root_is_built_once_per_read() {
    // `t` is a value the check materialized, so each `t[i]` builds it where
    // the read is written, and the setup's probe of the chain's root builds
    // none of its own.
    let mir = driver_mir(
        "def twice[n: Int]() -> Int:\n    comptime t: Tuple[Int, Int] = {n, n * 2}\n    \
         return t[0] + t[1]\n\ndef main():\n    print(twice[5]())\n",
    );
    let twice = mir_function(&mir, "twice");
    let binding = twice.var_names.iter().position(|name| name == "t");
    let reads = nested_instructions(&twice.body)
        .into_iter()
        .filter(
            |instr| matches!(instr, MirInstr::UseVar { var, .. } if Some(*var as usize) == binding),
        )
        .count();
    assert_eq!(reads, 2, "{twice:#?}");
}
