//! Phase 2 (HIR/CFG → flattened MIR) tests. They check that expressions flatten to
//! A-Normal Form, that writes lower through places, and that the program driver
//! produces one function per `def` / method.

use mojito::checked::{CheckedOp, ImplicitOp};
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
    LoopLabel, MirBlock, MirDeclarations, MirFunction, MirInstr, MirPlace, MirProgram, MirTerm,
    Proj, Reg, SpanTable, UseMode, lower_cfg, lower_program, nested_instructions, trim_registers,
};
use mojito::symbol_ref::SymbolRef;
use mojito::types::TyKind;
use mojito::{Compiler, Ty};
use std::collections::HashMap;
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

#[test]
fn free_function_union_reference_result_retains_a_typed_handle_slot() {
    let source = include_str!("../assets/origin_ok/returned_union.mojo");
    let syntax = parse(source).expect("parse union-origin reference result");
    let checked = mojito::check_program(&syntax).expect("check union-origin reference result");
    let mir = mojito::mir::lower_checked_program(&checked);
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main MIR")
        .1;
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let selected = main
        .var_names
        .iter()
        .position(|name| name == "selected")
        .expect("selected slot") as u32;
    assert!(
        matches!(
            main.var_tys.get(&selected).map(Ty::kind),
            Some(TyKind::Ref(_))
        ),
        "reference assignment must not overwrite its handle slot type: {main:#?}"
    );
}

#[test]
fn value_binder_has_no_slot_and_every_used_slot_is_typed() {
    let source = "def plain[n: Int]() -> Int:\n    return n\n\n\
                  def gt[T: Copyable & ImplicitlyCopyable, v: T]() -> T:\n    return v\n\n\
                  def main():\n    print(plain[3]())\n    print(gt[Int, 4]())\n";
    let mir = checked_program_mir(source);
    // A value binder's read is its `kgen.param.constant`: no slot is named
    // after it.
    let plain = mir_function(&mir, "plain");
    assert!(binder_slot_ty(plain, "n").is_none(), "{plain:#?}");
    for var in nested_instructions(&plain.body)
        .into_iter()
        .filter_map(|instr| match instr {
            MirInstr::UseVar { var, .. } | MirInstr::DropVar { var, .. } => Some(*var),
            _ => None,
        })
    {
        assert!(
            plain.var_tys.contains_key(&var),
            "untyped slot ${var}: {plain:#?}"
        );
    }
    let gt = mir_function(&mir, "gt");
    assert!(binder_slot_ty(gt, "v").is_none(), "{gt:#?}");
}

#[test]
fn uninitialized_declaration_defines_nothing_before_its_first_assignment() {
    let source = "def main():\n    var a: Int\n    a = 1\n    print(a)\n";
    let mir = checked_program_mir(source);
    let main = mir_function(&mir, "main");
    assert!(
        binder_slot_ty(main, "a").is_some_and(TyKind::is_int),
        "{main:#?}"
    );
    let slot = main
        .var_names
        .iter()
        .position(|name| name == "a")
        .expect("a slot") as u32;
    let instrs: Vec<_> = main.body.instrs.iter().collect();
    assert!(
        !instrs.iter().any(|instr| matches!(
            &***instr,
            MirInstr::Const {
                k: mojito::mir::Const::None,
                ..
            }
        )),
        "{main:#?}"
    );
    let defs = instrs
        .iter()
        .filter(|instr| matches!(&****instr, MirInstr::DefVar { var, .. } if *var == slot))
        .count();
    assert_eq!(defs, 1, "{main:#?}");
    let declare = instrs
        .iter()
        .position(|instr| matches!(&***instr, MirInstr::DeclareVar { var } if *var == slot));
    let def = instrs
        .iter()
        .position(|instr| matches!(&***instr, MirInstr::DefVar { var, .. } if *var == slot));
    assert!(
        declare.is_some_and(|declare| Some(declare) < def),
        "{main:#?}"
    );
}

#[test]
fn transfer_into_owned_parameter_forwards_and_binding_moves() {
    // `take(x^)` hands `x`'s storage to the owned parameter; `var b = a^`
    // moves `a` into new storage.
    let source = "struct M(Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n\ndef take(var s: M):\n    pass\n\ndef main():\n    var x = M(1)\n    take(x^)\n    var a = M(2)\n    var b = a^\n    take(b^)\n";
    let mir = checked_program_mir(source);
    let main = mir_function(&mir, "main");
    let slot = |name: &str| {
        main.var_names
            .iter()
            .position(|slot| slot == name)
            .unwrap_or_else(|| panic!("{name} slot")) as u32
    };
    let mode = |var: u32| {
        main.body.instrs.iter().find_map(|instr| match &**instr {
            MirInstr::UseVar {
                var: used, mode, ..
            } if *used == var => Some(*mode),
            _ => None,
        })
    };
    assert_eq!(mode(slot("x")), Some(UseMode::Forward), "{main:#?}");
    assert_eq!(mode(slot("a")), Some(UseMode::Move), "{main:#?}");
    assert_eq!(mode(slot("b")), Some(UseMode::Forward), "{main:#?}");
}

#[test]
fn a_refined_out_self_is_typed_by_its_declaration() {
    // `out self: W[2]` types the body's receiver `W[2]`, as upstream's
    // argument is; an unrefined `out self` keeps the generic `W[n]`.
    let source = "struct W[n: Int](Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __init__(out self: W[2], *, whole: Int):\n        self = W[2](whole + 500)\n\ndef main():\n    print(W(whole=1).v)\n";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let receiver = |parameter: &str| {
        compiled
            .mir()
            .functions
            .iter()
            .find(|(name, function)| {
                name.starts_with("W.__init__") && function.var_names.iter().any(|v| v == parameter)
            })
            .map(|(name, function)| {
                compiled
                    .mir()
                    .declarations
                    .signature(name)
                    .param_ty(0, function)
                    .expect("a typed receiver")
                    .to_string()
            })
            .expect("initializer body")
    };
    assert_eq!(receiver("whole"), "W[2]");
    assert_eq!(receiver("v"), "W[n]");
}

#[test]
fn dying_copy_at_read_parameter_lends_its_source() {
    // `show(M(copy=a))` at `a`'s last use binds no read temporary and runs
    // no copy: the call reads `a` where it lies, and `a` dies after it.
    let source = "struct M(Copyable, Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n\ndef show(s: M):\n    pass\n\ndef main():\n    var a = M(1)\n    show(M(copy=a))\n";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let drops = drop_elaborated(&compiled);
    let main = mir_function(&drops, "main");
    let instrs = main.body.instrs.iter().collect::<Vec<_>>();
    let a = main
        .var_names
        .iter()
        .position(|slot| slot == "a")
        .expect("a slot") as u32;
    assert!(
        !instrs.iter().any(|instr| match &***instr {
            MirInstr::DefVar { var, .. } => {
                main.var_names[*var as usize].starts_with(mojito::mir::CALL_RESULT_SLOT)
            }
            MirInstr::Call { func, .. } => func.0.contains("__copyinit__"),
            _ => false,
        }),
        "{main:#?}"
    );
    let argument = instrs
        .iter()
        .find_map(|instr| match &***instr {
            MirInstr::Call { func, args, .. } if func.0 == "show" => args.first().copied(),
            _ => None,
        })
        .expect("show call");
    let call_at = instrs
        .iter()
        .position(|instr| matches!(&***instr, MirInstr::Call { func, .. } if func.0 == "show"))
        .expect("show call");
    assert!(
        instrs.iter().any(|instr| matches!(
            &***instr,
            MirInstr::LoadPlace { dest, place } | MirInstr::MakeRef { dest, place }
                if *dest == argument && place.root == a
        )),
        "{main:#?}"
    );
    assert!(
        instrs[call_at..]
            .iter()
            .any(|instr| matches!(&***instr, MirInstr::DropVar { var, .. } if *var == a)),
        "{main:#?}"
    );
}

#[test]
fn place_steps_the_elaborator_closes_lower_before_it() {
    // The spliced `ref` overload of `rebind` rebinds the reference to its
    // target's referent, a
    // `field_ref` at a parameter index to a `kgen.struct.gep` at that
    // parameter, and a union payload at a parameter index to a
    // `pop.variant.bitcast` at it, as upstream's `LowerLIT` lowers each, so
    // every such body reaches the elaborator lowered.
    let source = "def bump[T: Copyable](mut x: T):\n    rebind[Int](x) += 1\n\ndef total[T: AnyType](x: T) -> Int:\n    comptime r = reflect[T]\n    var sum = 0\n    comptime for i in range(r.field_count()):\n        sum += rebind[Int](r.field_ref[i](x))\n    return sum\n\n@fieldwise_init\nstruct P(Copyable):\n    var x: Int\n    var y: Int\n\nunion Token(Copyable):\n    case eof()\n    case integer(Int)\n\ndef main():\n    var v = 3\n    bump(v)\n    print(v, total(P(1, 2)))\n    _ = Token.integer(4)\n";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let mir = compiled.elaborated_mir();
    let lowered = |name: &str| {
        let function = mir_function(mir, name);
        assert_eq!(function.n_vars, 0, "{name} keeps its slots: {function:#?}");
        function
    };
    let bump = lowered("bump");
    assert!(
        nested_instructions(&bump.body).iter().any(|instr| matches!(
            instr,
            MirInstr::Rebind { dest, .. } if matches!(
                bump.reg_types.get(&dest.0).map(Ty::kind),
                Some(TyKind::Ref(reference)) if reference.referent == Ty::int()
            )
        )),
        "{bump:#?}"
    );
    let total = lowered("total");
    assert!(
        nested_instructions(&total.body)
            .iter()
            .any(|instr| matches!(
                instr,
                MirInstr::StructGep {
                    index: mojito::types::FieldIndex::Expr(_),
                    ..
                }
            )),
        "{total:#?}"
    );
    let payload = lowered("Token._unsafe_get_union_payload");
    assert!(
        nested_instructions(&payload.body)
            .iter()
            .any(|instr| matches!(
                instr,
                MirInstr::VariantBitcast { index, .. } if index.is_symbolic()
            )),
        "{payload:#?}"
    );
    let main = lowered("main");
    assert!(
        !nested_instructions(&main.body)
            .iter()
            .any(|instr| matches!(instr, MirInstr::Unsupported(_))),
        "{main:#?}"
    );
}

#[test]
fn pack_elements_at_parameter_indices_lower_before_the_elaborator() {
    // A pack element at a `comptime for` variable (the inlined
    // `Tuple.__copyinit__`'s `self.storage[i]`) or of a pack still open
    // (`other[0]` on `Tuple[*Ts]`) lowers to a `kgen.struct.gep` at that
    // index attribute, as upstream's `lit.ref.pack.get` takes its index, so
    // both bodies reach the elaborator lowered.
    let source = "def first_of[*Ts: Writable & Movable](other: Tuple[*Ts]) -> String:\n    return String(other[0])\n\ndef main():\n    var t: Tuple[Int, Bool] = (7, True)\n    var u = t\n    print(u[0], t[1], first_of(t))\n";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let mir = compiled.elaborated_mir();
    let geps = |name: &str| {
        let function = mir_function(mir, name);
        assert_eq!(function.n_vars, 0, "{name} keeps its slots: {function:#?}");
        let body = nested_instructions(&function.body);
        assert!(
            !body
                .iter()
                .any(|instr| matches!(instr, MirInstr::Unsupported(_))),
            "{function:#?}"
        );
        body.iter()
            .filter_map(|instr| match instr {
                MirInstr::StructGep { index, .. } => Some(index.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(
        geps("main")
            .iter()
            .any(mojito::types::FieldIndex::is_symbolic),
        "main addresses no element at the copy's parameter index"
    );
    assert!(geps("first_of").contains(&mojito::types::FieldIndex::Known(0)));
}

#[test]
fn moves_the_elaborator_names_lower_before_it() {
    // A move of a symbolic type is the slot's `pop.load` and a `value.move`
    // of the register, so `Holder.__init__` and `relay` reach the elaborator
    // lowered. Each instance calls the `__moveinit__` its type names
    // (`Loud`'s), or reads the register when it names none (`Int`'s), so
    // concrete MIR keeps no `value.move`.
    let source = "struct Loud(Movable):\n    var n: Int\n    def __init__(out self, n: Int):\n        self.n = n\n    def __moveinit__(out self, deinit take: Self):\n        print(\"move\")\n        self.n = take.n\n\nstruct Holder[T: Movable & Deinitable]:\n    var v: Self.T\n    def __init__(out self, var v: Self.T):\n        self.v = v^\n\ndef relay[T: Movable & Deinitable](var x: T) -> T:\n    var y = x^\n    return y^\n\ndef main():\n    var h = Holder(Loud(1))\n    print(h.v.n, relay(2))\n";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let mir = compiled.elaborated_mir();
    for name in ["Holder.__init__", "relay"] {
        let function = mir_function(mir, name);
        assert_eq!(function.n_vars, 0, "{name} keeps its slots: {function:#?}");
        assert!(
            nested_instructions(&function.body)
                .iter()
                .any(|instr| matches!(instr, MirInstr::MoveValue { .. })),
            "{function:#?}"
        );
    }
    let concrete = compiled.concrete_mir().expect("elaborate");
    let instructions: Vec<_> = concrete
        .program
        .functions
        .iter()
        .flat_map(|(_, function)| nested_instructions(&function.body))
        .collect();
    assert!(
        !instructions
            .iter()
            .any(|instr| matches!(instr, MirInstr::MoveValue { .. })),
        "concrete MIR keeps a value.move"
    );
    assert!(
        instructions.iter().any(|instr| matches!(
            instr,
            MirInstr::Call { func, .. } if func.0.starts_with("Loud.__moveinit__")
        )),
        "no instance calls Loud.__moveinit__"
    );
}

#[test]
fn dying_copy_at_read_receiver_lends_its_source() {
    // `M(copy=a).show()` at `a`'s last use binds no receiver temporary and
    // runs no copy: `main` reaches the elaborator lowered, and the method
    // reads `a`'s own allocation.
    let source = "struct M(Copyable, Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    @no_inline\n    def show(self):\n        print(self.v)\n\ndef main():\n    var a = M(1)\n    M(copy=a).show()\n";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let main = mir_function(compiled.elaborated_mir(), "main");
    let instrs = main.body.instrs.iter().collect::<Vec<_>>();
    let a = instrs
        .iter()
        .find_map(|instr| match &***instr {
            MirInstr::StackAllocation { dest, name, .. } if name.as_deref() == Some("a") => {
                Some(*dest)
            }
            _ => None,
        })
        .expect("a's allocation");
    assert!(
        !instrs.iter().any(|instr| match &***instr {
            MirInstr::StackAllocation { name, .. } => name
                .as_deref()
                .is_some_and(|name| name.starts_with(mojito::mir::CALL_RESULT_SLOT)),
            MirInstr::Call { func, .. } => func.0.contains("__copyinit__"),
            _ => false,
        }),
        "{main:#?}"
    );
    let recv = instrs
        .iter()
        .find_map(|instr| {
            called_method(instr)
                .filter(|call| call.method == "show")
                .map(|call| call.recv)
        })
        .expect("show call");
    assert!(
        recv == a
            || instrs.iter().any(|instr| matches!(
                &***instr,
                MirInstr::PointerConvert { dest, value } | MirInstr::PointerBitcast { dest, value }
                    if *dest == recv && *value == a
            )),
        "{main:#?}"
    );
}

#[test]
fn display_at_read_parameter_binds_a_read_temporary() {
    // `count([M(1)])` binds the display to its call-result slot, as a call
    // result at a read parameter is: the call reads the slot, which dies
    // after it, and no register holds the list to a `drop.reg`.
    let source = "struct M(Copyable, Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n\ndef count(xs: List[M]):\n    pass\n\ndef main():\n    count([M(1)])\n";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let drops = drop_elaborated(&compiled);
    let main = mir_function(&drops, "main");
    assert!(
        reads_a_read_temporary(main, |instr| match instr {
            MirInstr::Call { func, args, .. } if func.0 == "count" => Some(args.clone()),
            _ => None,
        }),
        "{main:#?}"
    );
    let instrs = main.body.instrs.iter().collect::<Vec<_>>();
    assert!(
        !instrs.iter().any(|instr| matches!(
            &***instr,
            MirInstr::Drop { reg, .. }
                if matches!(main.reg_types.get(&reg.0).map(Ty::kind), Some(TyKind::Struct(name, _)) if name == "List")
        )),
        "{main:#?}"
    );
}

#[test]
fn display_at_owned_parameter_binds_no_read_temporary() {
    // `take([M(1)])` into a `var` parameter takes the display's call-result
    // slot by a forward; nothing reads the slot in place.
    let source = "struct M(Copyable, Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n\ndef take(var xs: List[M]):\n    pass\n\ndef main():\n    take([M(1)])\n";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let drops = drop_elaborated(&compiled);
    let main = mir_function(&drops, "main");
    let result_slot =
        |var: u32| main.var_names[var as usize].starts_with(mojito::mir::CALL_RESULT_SLOT);
    let instrs = main.body.instrs.iter().collect::<Vec<_>>();
    assert!(
        instrs.iter().any(|instr| matches!(
            &***instr,
            MirInstr::UseVar { var, mode: UseMode::Forward, .. } if result_slot(*var)
        )),
        "{main:#?}"
    );
    assert!(
        !instrs.iter().any(|instr| matches!(
            &***instr,
            MirInstr::LoadPlace { place, .. } if result_slot(place.root)
        )),
        "{main:#?}"
    );
}

#[test]
fn contains_temporary_container_binds_a_read_temporary() {
    // In `"b" in strs()` the `__contains__` receiver is the checker's read
    // temporary: the call reads its slot, which dies after it.
    let source = "def strs() -> List[String]:\n    return [\"a\", \"b\"]\n\ndef main():\n    print(\"b\" in strs())\n";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let drops = drop_elaborated(&compiled);
    let main = mir_function(&drops, "main");
    assert!(
        reads_a_read_temporary(main, |instr| called_method(instr)
            .filter(|call| call.method == "__contains__")
            .map(|call| vec![call.recv])),
        "{main:#?}"
    );
}

#[test]
fn conversion_temporary_argument_binds_a_read_temporary() {
    // `Bool(make())`, the inlined `Bool.__init__[T: Boolable]`, reads its
    // temporary argument from its call-result slot, which dies after the
    // conversion; `Bool(o)` over a named `o` reads `o` where it lies and
    // binds none. Only an `Optional` slot is the conversion's: `print`'s
    // omitted `sep` and `end` defaults bind call-result slots of their own.
    let source = "struct M(Copyable, Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n\ndef make() -> Optional[M]:\n    return Optional(M(1))\n\ndef main():\n    print(Bool(make()))\n";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let drops = drop_elaborated(&compiled);
    let main = mir_function(&drops, "main");
    let drops_a_call_result = |function: &MirFunction| {
        let instrs = function.body.instrs.iter().collect::<Vec<_>>();
        (0..function.n_vars as u32).any(|var| {
            function.var_names[var as usize].starts_with(mojito::mir::CALL_RESULT_SLOT)
                && function.var_tys.get(&var).is_some_and(
                    |ty| matches!(ty.kind(), TyKind::Struct(name, _) if name == "Optional"),
                )
                && instrs
                    .iter()
                    .any(|instr| destroys_slot(&instrs, &***instr, var))
        })
    };
    assert!(drops_a_call_result(main), "{main:#?}");
    let named = "struct M(Copyable, Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n\ndef main():\n    var o = Optional(M(1))\n    print(Bool(o))\n";
    let compiled = Compiler::default()
        .compile_source(named, Path::new("mir_test.mojo"))
        .expect("compile");
    let drops = drop_elaborated(&compiled);
    let main = mir_function(&drops, "main");
    assert!(!drops_a_call_result(main), "{main:#?}");
}

#[test]
fn dying_copy_receiver_forwards_its_source() {
    // `M(copy=d).consume()` at `d`'s last use forwards `d` to the owned
    // receiver; a raising argument after the receiver keeps a move of `c`
    // into its call-result slot, which the call then forwards.
    let source = "struct M(Copyable, Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def consume(var self):\n        pass\n    def with_arg(var self, n: Int):\n        pass\n\ndef might(n: Int) raises -> Int:\n    return n\n\ndef forwards():\n    var d = M(1)\n    M(copy=d).consume()\n\ndef moves() raises:\n    var c = M(2)\n    M(copy=c).with_arg(might(3))\n";
    let compiled = Compiler::default()
        .with_exports(["forwards", "moves"])
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let drops = drop_elaborated(&compiled);
    let modes = |function: &str, name: &str| {
        let function = mir_function(&drops, function);
        let instrs = function.body.instrs.iter().collect::<Vec<_>>();
        assert!(
            !instrs.iter().any(|instr| matches!(
                &***instr,
                MirInstr::Call { func, .. } if func.0.contains("__copyinit__")
            )),
            "{function:#?}"
        );
        let mode = |prefix: &str| {
            let var = function
                .var_names
                .iter()
                .position(|slot| slot.starts_with(prefix))
                .map(|var| var as u32);
            instrs.iter().find_map(|instr| match &***instr {
                MirInstr::UseVar {
                    var: used, mode, ..
                } if Some(*used) == var => Some(*mode),
                _ => None,
            })
        };
        (
            mode(name),
            mode(mojito::mir::CALL_RESULT_SLOT),
            function.var_names.clone(),
        )
    };
    let (source_mode, slot_mode, names) = modes("forwards", "d");
    assert_eq!(source_mode, Some(UseMode::Forward), "{names:?}");
    assert_eq!(slot_mode, None, "{names:?}");
    let (source_mode, slot_mode, names) = modes("moves", "c");
    assert_eq!(source_mode, Some(UseMode::Move), "{names:?}");
    assert_eq!(slot_mode, Some(UseMode::Forward), "{names:?}");
}

#[test]
fn owned_operand_transfers_at_the_call_after_a_raising_operand() {
    // `two(x^, boom(1))` forwards `x` after `boom` runs, right before `two`,
    // and `two(M(7), boom(1))` binds the temporary to a call-result slot it
    // forwards there too. Inside a `try`, each `boom` call's error region
    // destroys the slot it holds, so a raise in `boom` destroys both, and
    // the `try` lists nothing.
    let source = "struct M(Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __deinit__(deinit self):\n        pass\n\ndef two(var a: M, n: Int):\n    pass\n\ndef boom(n: Int) raises -> Int:\n    raise Error(\"boom\")\n\ndef main():\n    var x = M(5)\n    try:\n        two(x^, boom(1))\n        two(M(7), boom(1))\n    except:\n        pass\n";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let drops = drop_elaborated(&compiled);
    let main = mir_function(&drops, "main");
    // `boom`'s `Int` result binds a call-result slot of its own; the
    // temporary `M(7)` binds the one typed `M`.
    let slot = |prefix: &str| {
        (0..main.var_names.len() as u32)
            .find(|&var| {
                main.var_names[var as usize].starts_with(prefix)
                    && main.var_tys.get(&var).is_some_and(
                        |ty| matches!(ty.kind(), TyKind::Struct(name, _) if name == "M"),
                    )
            })
            .unwrap_or_else(|| panic!("{prefix} slot"))
    };
    let slots = [slot("x"), slot(mojito::mir::CALL_RESULT_SLOT)];
    let body = main
        .body
        .instrs
        .iter()
        .find_map(|instr| match &**instr {
            MirInstr::Try { body, .. } => Some(body),
            _ => None,
        })
        .expect("try");
    let instrs = body.instrs.iter().collect::<Vec<_>>();
    for var in slots {
        let forward_at = instrs
            .iter()
            .position(|instr| {
                matches!(
                    &***instr,
                    MirInstr::UseVar { var: used, mode: UseMode::Forward, .. } if *used == var
                )
            })
            .expect("forward");
        // The error region destroys the slot: it forwards it, or calls
        // `M.__deinit__` on its address.
        let destroys = |then: &MirBlock| {
            then.instrs.iter().any(|instr| match &**instr {
                MirInstr::UseVar {
                    var: used,
                    mode: UseMode::Forward,
                    ..
                } => *used == var,
                MirInstr::Call { func, args, .. } if func.0 == "M.__deinit__" => {
                    then.instrs.iter().any(|made| {
                        matches!(&**made, MirInstr::MakeRef { dest, place }
                            if args.first() == Some(dest) && place.root == var)
                    })
                }
                _ => false,
            })
        };
        let last_call_before = instrs[..forward_at]
            .iter()
            .rposition(|instr| matches!(&***instr, MirInstr::Call { .. }))
            .expect("a call before the forward");
        assert!(
            matches!(&**instrs[last_call_before], MirInstr::Call { func, .. } if func.0 == "boom"),
            "{main:#?}"
        );
        assert!(
            instrs[last_call_before..forward_at]
                .iter()
                .any(|instr| matches!(&***instr, MirInstr::If { then, .. } if destroys(then))),
            "{main:#?}"
        );
        let next_call = instrs[forward_at..]
            .iter()
            .find(|instr| matches!(&****instr, MirInstr::Call { .. }));
        assert!(
            matches!(next_call.map(|op| &op.instr), Some(MirInstr::Call { func, .. }) if func.0 == "two"),
            "{main:#?}"
        );
    }
}

#[test]
fn split_iterator_slot_is_typed_by_its_iter_result() {
    let source = "def first_or[C: Iterable](items: C, default: C.Element) -> C.Element:\n\
                  \x20   for item in items:\n        return item.copy()\n\
                  \x20   return default.copy()\n\n\
                  def total(xs: List[Int]) -> Int:\n    var s = 0\n\
                  \x20   for x in xs:\n        s += x\n    return s\n\n\
                  def main():\n    var l: List[Int] = [3, 4]\n\
                  \x20   print(first_or(l, 0))\n    print(total(l))\n\
                  \x20   var c = [x * 2 for x in l]\n    print(c[1])\n";
    let mir = driver_mir(source);
    let slot_ty = |function: &MirFunction, prefix: &str| {
        let var = function
            .var_names
            .iter()
            .position(|slot| slot.starts_with(prefix))
            .unwrap_or_else(|| panic!("{prefix} slot: {function:#?}")) as u32;
        function.var_tys.get(&var).map(Ty::kind).cloned()
    };
    let total = mir_function(&mir, "total");
    assert!(
        matches!(
            slot_ty(total, "$iterobj"),
            Some(TyKind::Struct(ref name, _)) if name.ends_with("_ListIter")
        ),
        "{total:#?}"
    );
    let first_or = mir_function(&mir, "first_or");
    assert!(
        matches!(
            slot_ty(first_or, "$iterobj"),
            Some(TyKind::Assoc { ref name, ref base, .. })
                if name == "IteratorType" && matches!(base.kind(), TyKind::Param { .. })
        ),
        "{first_or:#?}"
    );
    let main = mir_function(&mir, "main");
    assert!(slot_ty(main, "$compiterobj").is_some(), "{main:#?}");
    for function in [total, first_or, main] {
        for var in nested_instructions(&function.body)
            .into_iter()
            .filter_map(|instr| match instr {
                MirInstr::UseVar { var, .. } | MirInstr::DropVar { var, .. } => Some(*var),
                _ => None,
            })
        {
            assert!(
                function.var_tys.contains_key(&var),
                "untyped slot ${var}: {function:#?}"
            );
        }
    }
}

#[test]
fn owned_iteration_iterator_has_a_slot_of_its_own() {
    let source = "def main():\n    var l: List[Int] = [3, 4]\n    var s = 0\n\
                  \x20   for x in l^:\n        s += x\n    print(s)\n";
    let mir = driver_mir(source);
    let main = mir_function(&mir, "main");
    let slot = |prefix: &str| {
        main.var_names
            .iter()
            .position(|slot| slot.starts_with(prefix))
            .map_or_else(|| panic!("{prefix} slot: {main:#?}"), |slot| slot as u32)
    };
    let (source_slot, iterator_slot) = (slot("$iter"), slot("$iterobj"));
    assert!(
        matches!(
            main.var_tys.get(&source_slot).map(Ty::kind),
            Some(TyKind::Struct(name, _)) if name == "List"
        ),
        "{main:#?}"
    );
    assert!(
        matches!(
            main.var_tys.get(&iterator_slot).map(Ty::kind),
            Some(TyKind::Struct(name, _)) if name != "List"
        ),
        "{main:#?}"
    );
    // `(l^).__iter__()` moves the source into its owned receiver.
    let instructions = nested_instructions(&main.body);
    let receiver = instructions
        .iter()
        .find_map(|instruction| {
            called_method(instruction)
                .filter(|call| call.method == "__iter__")
                .map(|call| call.recv)
        })
        .unwrap_or_else(|| panic!("an `__iter__` call: {main:#?}"));
    assert!(
        instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstr::UseVar { dest, var, mode: UseMode::Move, .. }
                if *dest == receiver && *var == source_slot
        )),
        "{main:#?}"
    );
}

#[test]
fn raising_next_is_called_in_a_try_whose_handler_breaks() {
    let source = "@fieldwise_init\nstruct StopIteration:\n    var marker: Int\n\n@fieldwise_init\nstruct I:\n    var current: Int\n    var end: Int\n    def __next__(mut self) raises StopIteration -> Int:\n        if self.current >= self.end:\n            raise StopIteration(0)\n        var result = self.current\n        self.current += 1\n        return result\n\n@fieldwise_init\nstruct C:\n    var end: Int\n    def __iter__(self) -> I:\n        return I(0, self.end)\n\ndef main():\n    for value in C(2):\n        print(value)\n";
    let program = lower_program(&linked(source)).expect("checked lowering");
    let main = mir_function(&program, "main");
    let element = nested_instructions(&main.body)
        .into_iter()
        .find_map(|instruction| {
            called_method(instruction)
                .filter(|call| call.method == "__next__" && call.raises.is_some())
                .map(|call| call.dest)
        })
        .expect("raising `__next__` call");
    let (body, handler) = nested_instructions(&main.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::Try { body, handlers, .. } => {
                handlers.first().map(|handler| (body, &handler.block))
            }
            _ => None,
        })
        .expect("the stepping `try`");
    // The element is stored inside the `try`, whose handler leaves the loop
    // once the iterator is exhausted.
    assert!(
        body.instrs.iter().any(
            |instruction| matches!(&**instruction, MirInstr::DefVar { src, .. } if *src == element)
        ),
        "{main:#?}"
    );
    assert!(matches!(handler.term, MirTerm::Break { .. }), "{main:#?}");
}

#[test]
fn read_collector_list_is_not_destroyed() {
    // `VariadicList`'s `__unsafe_is_trivially_deinitable` is `not
    // Self.is_owned`, so drop elaboration destroys the list a call builds
    // for a read `*xs` collector nowhere, as the pin's `CheckLifetimes` calls
    // no destructor there, and still destroys an owned collector's list in
    // its callee.
    let source = "def total(*xs: String) -> Int:\n    return len(xs)\n\ndef own(var *xs: String) -> Int:\n    return len(xs)\n\ndef main():\n    print(total(\"a\", \"b\"))\n    print(own(String(\"c\")))\n";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let destroys_list = |name: &str| {
        let function = mir_function(compiled.elaborated_mir(), name);
        nested_instructions(&function.body)
            .into_iter()
            .any(|instruction| match instruction {
                MirInstr::Call { func, .. } => func.0 == "VariadicList.__deinit__",
                MirInstr::Drop { reg, .. } => function.reg_types.get(&reg.0).is_some_and(
                    |ty| matches!(ty.kind(), TyKind::Struct(name, _) if name == "VariadicList"),
                ),
                _ => false,
            })
    };
    assert!(!destroys_list("main"));
    assert!(destroys_list("own"));
}

#[test]
fn call_collectors_are_over_their_element_references_origin() {
    // Upstream's `VariadicList.__init__` takes the element references'
    // `!pop.array`, so its argument check fixes the list's `origin` to the
    // references' own; `VariadicPack.__init__` is over its `!lit.ref.pack`'s.
    use mojito::origin::Origin;
    use mojito::types::TyArg;
    let source = "def total(*xs: Int) -> Int:\n    return len(xs)\n\ndef own(var *xs: String) -> Int:\n    return len(xs)\n\ndef show[*Ts: Writable](*args: *Ts):\n    pass\n\ndef main():\n    print(total(1, 2))\n    print(own(String(\"c\")))\n    show(1, \"a\")\n";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let main = mir_function(compiled.mir(), "main");
    let type_origin = |reg: &Reg| match main.reg_types[&reg.0].kind() {
        TyKind::Struct(_, arguments) => arguments.iter().find_map(|argument| match argument {
            TyArg::Origin(origin, ..) => Some(origin.clone()),
            _ => None,
        }),
        _ => None,
    };
    let lists: Vec<(Option<Origin>, Option<Origin>)> = nested_instructions(&main.body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call {
                func,
                dest,
                instantiated_args,
                ..
            } if func.0.starts_with("VariadicList.") => {
                let recorded = match instantiated_args.get(1) {
                    Some(TyArg::Origin(origin, ..)) => Some(origin.clone()),
                    _ => None,
                };
                Some((recorded, type_origin(dest)))
            }
            _ => None,
        })
        .collect();
    let read = Origin::Untracked { mutable: false };
    let owned = Origin::Untracked { mutable: true };
    assert_eq!(
        lists,
        vec![
            (Some(read.clone()), Some(read.clone())),
            (Some(owned.clone()), Some(owned)),
        ],
        "{main:#?}"
    );
    let packs: Vec<Option<Origin>> = nested_instructions(&main.body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::MakeStruct { dest, .. }
                if matches!(
                    main.reg_types[&dest.0].kind(),
                    TyKind::Struct(name, _) if name == "VariadicPack"
                ) =>
            {
                Some(type_origin(dest))
            }
            _ => None,
        })
        .collect();
    // `show`'s and each `print`'s.
    assert_eq!(packs, vec![Some(read); 3], "{main:#?}");
}

#[test]
fn verify_rejects_an_untyped_used_slot() {
    let program = |typed: bool| {
        let mut var_tys = HashMap::from([(0, Ty::int())]);
        if typed {
            var_tys.insert(1, Ty::int());
        }
        MirProgram {
            functions: vec![(
                "f".into(),
                MirFunction {
                    body: MirBlock {
                        instrs: vec![
                            MirInstr::UseVar {
                                dest: Reg(0),
                                var: 0,
                                mode: UseMode::Copy,
                                constructor: None,
                            }
                            .into(),
                            MirInstr::DefVar {
                                var: 1,
                                src: Reg(0),
                                binding_ty: None,
                                in_place: false,
                            }
                            .into(),
                            MirInstr::DropVar {
                                var: 1,
                                destructor: None,
                            }
                            .into(),
                        ],
                        term: MirTerm::Return(Some(Reg(0))),
                    },
                    n_regs: 1,
                    n_vars: 2,
                    var_names: vec!["value".into(), "local".into()],
                    n_params: 1,
                    ref_bindings: std::collections::BTreeSet::new(),
                    var_tys,
                    error_slot: None,
                    entry_regs: Vec::new(),
                    spans: SpanTable::default(),
                    reg_types: HashMap::from([(0, Ty::int())]),
                    removed_params: Vec::new(),
                    callee_removed_params: Vec::new(),
                    callee_removed_args: Vec::new(),
                    removed_args: Vec::new(),
                    lowered_calls: Vec::new(),
                    fresh_splices: Vec::new(),
                },
            )],
            declarations: MirDeclarations::default(),
            invariant_errors: Vec::new(),
        }
    };
    let errors = mojito::mir::verify::verify(&program(false));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("untyped variable slot $1 ('local')")),
        "{errors:?}"
    );
    let errors = mojito::mir::verify::verify(&program(true));
    assert!(errors.is_empty(), "{errors:?}");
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

/// A method call one instruction makes: a `call.method`, or the `call` of
/// a method, which passes its receiver as operand 0.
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

/// Whether the call `operands` picks out, by returning its operands, takes
/// one as a load of, or a reference to, a call-result slot that dies after
/// the call: by a `DropVar`, or by the call of its destructor on a reference
/// to it, as drop elaboration lowers a named death.
fn reads_a_read_temporary(
    function: &MirFunction,
    operands: impl Fn(&MirInstr) -> Option<Vec<Reg>>,
) -> bool {
    let instrs = function.body.instrs.iter().collect::<Vec<_>>();
    let Some((call_at, operands)) = instrs
        .iter()
        .enumerate()
        .find_map(|(at, instr)| operands(instr).map(|regs| (at, regs)))
    else {
        return false;
    };
    operands.iter().any(|operand| {
        instrs.iter().any(|instr| match &***instr {
            MirInstr::LoadPlace { dest, place } | MirInstr::MakeRef { dest, place }
                if dest == operand =>
            {
                function.var_names[place.root as usize].starts_with(mojito::mir::CALL_RESULT_SLOT)
                    && instrs[call_at..]
                        .iter()
                        .any(|later| destroys_slot(&instrs, &***later, place.root))
            }
            _ => false,
        })
    })
}

/// Whether `instr`, among `instrs`, destroys the slot `root`: a `DropVar`
/// of it, or a `__deinit__` call whose receiver is a reference to it.
fn destroys_slot(instrs: &[&mojito::mir::MirOp], instr: &MirInstr, root: u32) -> bool {
    match instr {
        MirInstr::DropVar { var, .. } => *var == root,
        MirInstr::Call { func, args, .. } if func.0.ends_with("__deinit__") => {
            args.iter().any(|arg| {
                instrs.iter().any(|def| {
                    matches!(&***def, MirInstr::MakeRef { dest, place }
                        if dest == arg && place.root == root)
                })
            })
        }
        _ => false,
    }
}

/// The type of `function`'s slot named `name`.
fn binder_slot_ty<'a>(function: &'a MirFunction, name: &str) -> Option<&'a TyKind> {
    let var = function.var_names.iter().position(|slot| slot == name)? as u32;
    function.var_tys.get(&var).map(Ty::kind)
}

#[test]
fn try_parts_and_dead_code_lower_to_single_block_regions() {
    let source = r#"
def f(x: Int) -> Int:
    return x
    if x > 0:
        print(x)
    return 0

def main() raises:
    for i in range(4):
        try:
            if i == 1:
                continue
            if i == 3:
                break
            if i == 2:
                raise Error("two")
        except e:
            print(e)
            continue
        else:
            print("else", i)
        finally:
            print("finally", i)
    print(f(1))
"#;
    for name in ["f", "main"] {
        let (_, mir) = checked_function(source, name);
        let shapes: Vec<String> = mojito::mir::verify::verify_function_in(
            name,
            &mir,
            &mojito::mir::MirDeclarations::default(),
        )
        .into_iter()
        .filter(|finding| finding.contains(" blocks"))
        .collect();
        assert_eq!(shapes, Vec::<String>::new());
    }
}

#[test]
fn dead_nested_def_is_not_lowered() {
    let mir = driver_mir(
        r"
def f(c: Bool) -> Int:
    var a = 1
    if c:
        return a
        def g() -> Int:
            return 41
        print(g())
    return 2

def main():
    print(f(True))
",
    );
    assert!(!mir.functions.iter().any(|(name, _)| name.contains("f$g")));
    assert!(
        !mir.declarations
            .functions
            .iter()
            .any(|declaration| declaration.lowered_name.contains("f$g"))
    );
}

#[test]
fn structured_expression_control_flow_builds_region_ops() {
    let source = r#"
def main():
    var xs: List[Int] = [1, -2, 3]
    var c = len(xs) > 1
    var both = c and len(xs) == 3
    var n = 1 if c else 2
    var s = String("a") if c else String("b")
    var chained = 0 < n < 3 < 4
    var ys = [x for x in xs if x > 0]
    print(both, n, s, chained, len(ys))
"#;
    let (_, mir) = checked_main(source);
    let mut ops = Vec::new();
    region_ops(&mir.body, &mut ops);
    // `and`, the `Int` ternary, the `String` ternary (stored, not yielded),
    // the chain's two nested `if`s, then the comprehension loop, whose
    // `__next__` call raises out of it, with its filter.
    assert_eq!(
        ops,
        ["if 1", "if 1", "if 0", "if 1", "if 1", "loop", "if 0"]
    );
}

#[test]
fn structured_comptime_if_builds_a_region_op() {
    let source = r#"
comptime N = 3

def main():
    comptime if N > 2:
        print("big")
    elif N > 1:
        print("mid")
    else:
        print("small")
"#;
    let (_, mir) = checked_main(source);
    let mut ops = Vec::new();
    region_ops(&mir.body, &mut ops);
    assert_eq!(ops, ["comptime.if 2"]);
}

/// The functions of `mir` MIR named on its own for a compile-time
/// expression of `owner`'s body (`$comptime$<owner>$<k>`), where the check
/// names every lifted one `$comptime$<owner>$c<k>`.
fn mir_named_functions(mir: &MirProgram, owner: &str) -> Vec<String> {
    let prefix = format!("$comptime${owner}$");
    mir.functions
        .iter()
        .filter_map(|(name, _)| name.strip_prefix(&prefix))
        .filter(|tail| tail.starts_with(|first: char| first.is_ascii_digit()))
        .map(str::to_string)
        .collect()
}

/// The `Bool` values of every `comptime if` in `function`, in program
/// order.
fn comptime_values(function: &MirFunction) -> Vec<mojito::mir::Const> {
    nested_instructions(&function.body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::ComptimeIf { values, .. } => Some(values.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

#[test]
fn comptime_condition_and_bracket_argument_share_one_expression() {
    let source = r#"
def flag[b: Bool]():
    print(b)

def f[n: Int]():
    comptime if abs(n) > 2:
        print("big")
    flag[abs(n) > 2]()

def main():
    f[3]()
"#;
    let mir = checked_program_mir(source);
    let f = mir_function(&mir, "f");
    let [condition] = comptime_values(f).try_into().expect("one condition");
    let mojito::mir::Const::Param(condition) = condition else {
        panic!("the condition's value is its expression: {condition:?}");
    };
    // The call carries the bracket argument as its instantiated argument
    // alone, as `kgen.call`'s callee attribute does: its slot holds no
    // register and no expression.
    let argument = nested_instructions(&f.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call {
                func,
                param_arg_regs,
                instantiated_args,
                ..
            } if func.0.ends_with("flag") => {
                assert!(
                    param_arg_regs
                        .iter()
                        .all(|slot| slot.value.is_none() && slot.expr.is_none()),
                    "{param_arg_regs:?}"
                );
                instantiated_args
                    .first()
                    .and_then(|argument| match argument {
                        mojito::types::TyArg::Val(expr) => Some(expr.clone()),
                        _ => None,
                    })
            }
            _ => None,
        })
        .expect("the bracket argument's expression");
    assert_eq!(condition, argument);
    assert!(
        mir_named_functions(&mir, "f").is_empty(),
        "{:?}",
        mir_named_functions(&mir, "f")
    );
}

/// Each compile-time argument is named by the declaration it binds,
/// whether written positionally or by keyword, in declaration order, so no
/// consumer binds it again (`hash[T: Hashable, //, H]` binds `H` first).
#[test]
fn compile_time_arguments_name_their_declarations() {
    let source = r"
def pair[a: Int, b: Int]():
    print(a, b)

def skip[T: Intable, //, h: Int](x: T):
    print(h + Int(x))

def main():
    pair[1, 2]()
    pair[b=4, a=3]()
    skip[5](1)
";
    let mir = checked_program_mir(source);
    let main = mir_function(&mir, "main");
    let names: Vec<Vec<Option<String>>> = nested_instructions(&main.body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call { param_arg_regs, .. } if !param_arg_regs.is_empty() => Some(
                param_arg_regs
                    .iter()
                    .map(|argument| argument.name.clone())
                    .collect(),
            ),
            _ => None,
        })
        .collect();
    let named = |names: &[&str]| -> Vec<Option<String>> {
        names.iter().map(|name| Some((*name).to_string())).collect()
    };
    assert_eq!(
        names,
        vec![named(&["a", "b"]), named(&["a", "b"]), named(&["h"])]
    );
}

#[test]
fn bool_binder_condition_lifts_nothing() {
    let source = r#"
def f[b: Bool, n: Int]():
    comptime if b:
        print("b")
    comptime c = n > 2
    comptime if c:
        print("c")
    comptime if not c:
        print("not c")

def main():
    f[True, 3]()
"#;
    let mir = checked_program_mir(source);
    let f = mir_function(&mir, "f");
    assert!(
        mir_named_functions(&mir, "f").is_empty(),
        "{:?}",
        mir_named_functions(&mir, "f")
    );
    assert!(
        !mir.functions
            .iter()
            .any(|(name, _)| name.starts_with("$comptime$f$")),
        "no function is lifted for a condition over binders"
    );
    let conditions = comptime_values(f);
    assert_eq!(conditions.len(), 3, "{conditions:?}");
    assert!(
        matches!(
            &conditions[0],
            mojito::mir::Const::Param(read)
                if read.as_decl_ref().is_some_and(|reference| &*reference.name == "b")
        ),
        "{conditions:?}"
    );
}

#[test]
fn closed_comptime_for_initial_takes_no_binder() {
    let source = r"
def f[n: Int]():
    comptime for i in range(3):
        print(i)
    comptime for j in range(n):
        print(j)

def main():
    f[2]()
";
    let mir = checked_program_mir(source);
    let f = mir_function(&mir, "f");
    let initials: Vec<_> = nested_instructions(&f.body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::ComptimeFor { source, .. } => Some(source.initial.clone()),
            _ => None,
        })
        .collect();
    let arguments: Vec<usize> = initials
        .iter()
        .map(|initial| match initial.kind() {
            mojito::param_expr::ParamKind::Apply { function, args } => {
                assert!(function.starts_with("$comptime$f$c"), "{initial}");
                args.len()
            }
            _ => panic!("an initial applies the function the check names: {initial}"),
        })
        .collect();
    assert_eq!(arguments, [0, 1]);
    assert!(
        mir_named_functions(&mir, "f").is_empty(),
        "{:?}",
        mir_named_functions(&mir, "f")
    );
}

#[test]
fn parameter_valued_conditional_builds_comptime_if() {
    let source = r#"
def is_zero(n: Int) -> Bool:
    return n == 0

def pick[flag: Bool, n: Int]() -> Int:
    var a = 1 if flag else 2
    var s = String("on") if n > 0 else String("off")
    var b = 3 if is_zero(n) else 4
    var c = 5 if n == 0 and flag else 6
    print(s)
    return a + b + c

def main():
    print(pick[True, 1]())
"#;
    let (_, mir) = checked_function(source, "pick");
    let mut ops = Vec::new();
    region_ops(&mir.body, &mut ops);
    // The two parameter-valued conditions select an arm per instance, the
    // `String` arms storing their result; an ordinary call and an `and`
    // are run-time values, so their conditionals stay `if`s (the `and`
    // itself one more).
    assert_eq!(
        ops,
        ["comptime.if 1", "comptime.if 1", "if 1", "if 1", "if 1"]
    );
    let results: Vec<usize> = mir
        .body
        .instrs
        .iter()
        .filter_map(|instruction| match &**instruction {
            MirInstr::ComptimeIf { results, .. } => Some(results.len()),
            _ => None,
        })
        .collect();
    assert_eq!(results, [1, 0]);
}

/// Push a description of each `if` (its result count), `comptime.if` (its
/// condition count), and `loop` region op
/// in `block`, outermost first.
fn region_ops(block: &MirBlock, ops: &mut Vec<String>) {
    for instruction in &block.instrs {
        let regions: Vec<&MirBlock> = match &**instruction {
            MirInstr::If {
                results,
                then,
                elifs,
                orelse,
                ..
            } => {
                assert!(elifs.is_empty());
                ops.push(format!("if {}", results.len()));
                vec![&**then, &**orelse]
            }
            MirInstr::Loop { body, .. } => {
                ops.push("loop".to_string());
                vec![body]
            }
            MirInstr::ComptimeIf {
                values,
                arms,
                orelse,
                ..
            } => {
                ops.push(format!("comptime.if {}", values.len()));
                arms.iter().chain([&**orelse]).collect()
            }
            _ => continue,
        };
        for region in regions {
            region_ops(region, ops);
        }
    }
}

/// Compile `src` and lower its `main`'s checked CFG to MIR.
fn checked_main(src: &str) -> (Cfg, MirFunction) {
    checked_function(src, "main")
}

/// Compile `src` and lower the checked CFG of its module function `name`
/// to MIR.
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
    let mir = lower_cfg(&cfg);
    (cfg, mir)
}

/// Lower a program whose `main` is one straight-line block and return that
/// block's instructions.
fn instrs(src: &str) -> Vec<MirInstr> {
    let (_, mir) = checked_main(src);
    mir.body.instrs.into_iter().map(|op| op.instr).collect()
}

/// A program declaring pointer storage `xs`, a struct `q` holding pointer
/// storage of `P` values, and `main` running `body` over them.
fn pointer_program(body: &str) -> String {
    format!(
        "from std.memory.alloc import unsafe_alloc\n\n@fieldwise_init\nstruct P(Copyable):\n    var x: Int\n\n@fieldwise_init\nstruct Q(Copyable):\n    var items: Pointer[P, MutUntrackedOrigin]\n\ndef main():\n    var xs: Pointer[Int, MutUntrackedOrigin] = unsafe_alloc[Int](4)\n    var q = Q(unsafe_alloc[P](1))\n{body}"
    )
}

#[test]
fn nominal_membership_retains_the_borrowed_container_place() {
    let source = "from std.collections.set import Set\n\ndef main() raises:\n    var values: Set[_] = {1, 2}\n    print(1 in values, 3 not in values)\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile nominal membership");
    let mir = compiled.mir().clone();
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main MIR")
        .1;
    let instructions = main.body.instrs.iter().collect::<Vec<_>>();
    let addresses = mojito::mir::operand_addresses(main, &mir.declarations);
    let membership_calls = instructions
        .iter()
        .filter_map(|instruction| {
            called_method(instruction)
                .filter(|call| call.method == "__contains__")
                .map(|call| addresses.made(call.recv))
        })
        .collect::<Vec<_>>();
    assert_eq!(membership_calls.len(), 2, "{instructions:#?}");
    assert!(
        membership_calls.iter().all(Option::is_some),
        "membership must borrow the caller's container place: {instructions:#?}"
    );
    assert!(
        !instructions.iter().any(|instruction| matches!(
            &***instruction,
            MirInstr::BinOp {
                op: mojito::ast::InfixOp::In | mojito::ast::InfixOp::NotIn,
                ..
            }
        )),
        "nominal membership must not lower to a value-only BinOp: {instructions:#?}"
    );
}

#[test]
fn consuming_nominal_element_read_retains_explicit_accessor_dispatch() {
    let source = include_str!("../conformance/fixtures/owned_nominal_element_copy.mojo");
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("owned_nominal_element_copy.mojo"))
        .expect("compile owned nominal element copy");
    let mir = compiled.mir().clone();
    let main = mir_function(&mir, "main");
    let dispatches = main
        .body
        .instrs
        .iter()
        .filter_map(|instruction| called_method(instruction))
        .filter(|call| call.method == "__getitem__")
        .map(|call| call.resolved)
        .collect::<Vec<_>>();
    assert_eq!(dispatches, [Some("Array.__getitem__$ov$Int")], "{mir:#?}");
    assert!(
        !main
            .body
            .instrs
            .iter()
            .any(|instruction| matches!(&**instruction, MirInstr::Index { .. })),
        "the element read is no intrinsic storage read: {mir:#?}"
    );
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    assert!(mojito::mir::verify::verify(&mir).is_empty());
}

#[test]
fn consuming_dict_element_arguments_retain_explicit_accessor_dispatch() {
    let source = "from std.collections.dict import Dict\n\ndef take(value: Int) -> Int:\n    return value\n\ndef main() raises:\n    var values = Dict[String, Int]()\n    values[\"one\"] = 10\n    var copied: Int = values[\"one\"]\n    print(copied, take(values[\"one\"]))\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("owned_dict_element_copy.mojo"))
        .expect("compile owned Dict element copies");
    let mir = compiled.mir().clone();
    let main = mir_function(&mir, "main");
    let dispatches = main
        .body
        .instrs
        .iter()
        .filter_map(|instruction| called_method(instruction))
        .filter(|call| call.method == "__getitem__")
        .collect::<Vec<_>>();
    assert_eq!(dispatches.len(), 2, "{mir:#?}");
    assert!(dispatches.iter().all(|call| {
        call.resolved
            .is_some_and(|symbol| symbol.starts_with("Dict.__getitem__"))
    }));
    assert!(
        !main
            .body
            .instrs
            .iter()
            .any(|instruction| matches!(&**instruction, MirInstr::Index { .. })),
        "no element read is an intrinsic storage read: {mir:#?}"
    );
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    assert!(mojito::mir::verify::verify(&mir).is_empty());
}

#[test]
fn projected_nominal_reference_executes_accessor_before_extending_the_place() {
    let source = include_str!("../conformance/fixtures/projected_subscript_reference.mojo");
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("projected_subscript_reference.mojo"))
        .expect("compile projected nominal reference");
    let mir = compiled.mir().clone();
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main MIR")
        .1;
    let instructions = main.body.instrs.iter().collect::<Vec<_>>();
    let dict_calls = instructions
        .iter()
        .filter(|instruction| accessor_call(instruction, "Dict.__getitem__").is_some())
        .count();
    assert_eq!(dict_calls, 4, "{instructions:#?}");
    assert!(
        instructions.iter().any(|instruction| {
            matches!(
                &***instruction,
                MirInstr::EstablishLoans { loans, .. }
                    if loans.iter().any(|loan| {
                        loan.place.through.is_some()
                            && loan.place.proj.iter().any(
                                |projection| matches!(projection, Proj::Field(field) if field == "value")
                            )
                    })
            )
        }),
        "projected field must extend the materialized accessor handle: {instructions:#?}"
    );
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    assert!(mojito::mir::verify::verify(&mir).is_empty());
}

#[test]
fn projected_pointer_actual_retains_one_accessor_handle_and_one_dynamic_index() {
    let source = include_str!("../conformance/fixtures/projected_pointer_subscript.mojo");
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("projected_pointer_subscript.mojo"))
        .expect("compile projected pointer actuals");
    let mir = compiled.mir().clone();
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main MIR")
        .1;
    let instructions = main.body.instrs.iter().collect::<Vec<_>>();

    assert_eq!(
        instructions
            .iter()
            .filter(|instruction| {
                called_method(instruction).is_some_and(|call| call.method == "next")
            })
            .count(),
        2,
        "each source dynamic index must be evaluated exactly once: {instructions:#?}"
    );
    let addresses = mojito::mir::operand_addresses(main, &mir.declarations);
    let retained = instructions
        .iter()
        .filter_map(|instruction| match &***instruction {
            MirInstr::Call { func, args, .. } if matches!(func.0.as_str(), "bump" | "observe") => {
                args.first().and_then(|arg| addresses.made(*arg))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(retained.len(), 2, "{instructions:#?}");
    // Each actual is the handle `Pointer`'s library accessor returns, over
    // the `data` field read through the `Dict` accessor's `Buffer` handle.
    let referent_named = |var: u32, expected: &str| {
        matches!(
            main.var_tys.get(&var).map(Ty::kind),
            Some(TyKind::Ref(reference))
                if matches!(&reference.referent.kind(), TyKind::Struct(name, _) if name == expected)
        )
    };
    for place in retained {
        assert_eq!(place.through, Some(place.root), "{place:#?}");
        assert!(place.proj.is_empty(), "{place:#?}");
        let base = instructions
            .iter()
            .filter_map(|instruction| accessor_call(instruction, "Pointer.__getitem__"))
            .find(|call| {
                instructions.iter().any(|bind| {
                    matches!(&***bind, MirInstr::DefVar { var, src, .. }
                        if *src == call.dest && *var == place.root)
                })
            })
            .map(|call| call.recv)
            .expect("the actual's pointer accessor");
        assert!(
            instructions.iter().any(|instruction| matches!(
                &***instruction,
                MirInstr::LoadPlace { dest, place: data }
                    if *dest == base
                        && referent_named(data.root, "Buffer")
                        && matches!(data.proj.as_slice(), [Proj::Field(field)] if field == "data")
            )),
            "{instructions:#?}"
        );
    }
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    assert!(mojito::mir::verify::verify(&mir).is_empty());
}

#[test]
fn augmented_nominal_subscript_retains_both_calls_and_one_operand_evaluation() {
    let source = include_str!("../conformance/fixtures/augmented_subscript_contract.mojo");
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("augmented_subscript_contract.mojo"))
        .expect("compile augmented nominal subscript");
    let mir = compiled.mir().clone();
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main MIR")
        .1;
    let instructions = main.body.instrs.iter().collect::<Vec<_>>();

    let position = |predicate: &dyn Fn(&MirInstr) -> bool| {
        instructions
            .iter()
            .position(|instruction| predicate(instruction))
            .expect("expected MIR instruction")
    };
    let index_call =
        position(&|instruction| accessor_call(instruction, "Counter.__getitem__").is_some());
    let setter_call =
        position(&|instruction| accessor_call(instruction, "Counter.__setitem__").is_some());
    let index_evaluation = position(
        &|instruction| matches!(instruction, MirInstr::Call { func, .. } if func.0 == "next_index"),
    );
    let rhs_evaluation = position(
        &|instruction| matches!(instruction, MirInstr::Call { func, .. } if func.0 == "rhs"),
    );
    assert!(
        index_evaluation < rhs_evaluation
            && rhs_evaluation < index_call
            && index_call < setter_call,
        "current Mojo order is index, RHS, getter, setter: {instructions:#?}"
    );

    let getter = called_method(instructions[index_call]).expect("the getter call");
    let (base, index) = (getter.recv, getter.args);
    let addresses = mojito::mir::operand_addresses(main, &mir.declarations);
    let base_place = addresses
        .made(base)
        .expect("the getter addresses its receiver's place");
    let setter = called_method(instructions[setter_call]).expect("the setter call");
    let receiver = setter.recv;
    // A value-returning `ref self` getter with no recorded parametric write
    // classifies as a read of its receiver, so the setter addresses the same
    // retained place the getter did: no reload of it sits between the two
    // calls (a mutating getter's reload is pinned by
    // `augmented_mutating_index_reloads_typed_source_before_setter`).
    let addresses_base = |register: Reg| {
        instructions.iter().any(|instruction| {
            matches!(&***instruction, MirInstr::MakeRef { dest, place }
                if *dest == register
                    && place.root == base_place.root
                    && place.proj.len() == base_place.proj.len())
        })
    };
    assert!(
        receiver == base || (addresses_base(receiver) && addresses_base(base)),
        "the setter addresses the getter's place: {instructions:#?}"
    );
    assert!(
        !instructions[index_call + 1..setter_call]
            .iter()
            .any(|instruction| matches!(
                &***instruction,
                MirInstr::LoadPlace { place, .. }
                    if place.root == base_place.root
                        && place.proj.len() == base_place.proj.len()
            )),
        "a read-only `ref self` getter needs no receiver reload before the setter: {instructions:#?}"
    );
    assert!(
        matches!((index, setter.args), ([getter_index], [setter_index, _]) if getter_index == setter_index),
        "the setter takes the getter's one index evaluation: {instructions:#?}"
    );
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    assert!(mojito::mir::verify::verify(&mir).is_empty());
}

#[test]
fn augmented_mutating_index_reloads_typed_source_before_setter() {
    let source = include_str!("../conformance/fixtures/augmented_mutating_index.mojo");
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("augmented_mutating_index.mojo"))
        .expect("compile augmented mutating index");
    let mir = compiled.mir().clone();
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main MIR")
        .1;
    let instructions = main.body.instrs.iter().collect::<Vec<_>>();
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}\n{instructions:#?}",
        mir.invariant_errors
    );
    let errors = mojito::mir::verify::verify(&mir);
    assert!(errors.is_empty(), "{errors:?}\n{instructions:#?}");
    let calls_member = |member: &str| {
        instructions.iter().position(|instruction| {
            called_method(instruction).is_some_and(|call| call.method == member)
        })
    };
    let getter = calls_member("__getitem__").expect("getter");
    let setter = calls_member("__setitem__").expect("setter");
    let reload = instructions[getter + 1..setter]
        .iter()
        .find_map(|instruction| match &***instruction {
            MirInstr::LoadPlace { dest, place } => Some((dest, place)),
            _ => None,
        })
        .expect("mutated index must be reloaded before the setter");
    assert_eq!(reload.1.ty, Some(Ty::int()), "{instructions:#?}");
    assert_eq!(main.reg_types.get(&reload.0.0), Some(&Ty::int()));
}

/// The storage `call`, a `deinit`-receiver call of `function`, consumes:
/// the place its receiver's `ref.make` addresses.
fn consumed_receiver_place(
    function: &MirFunction,
    declarations: &MirDeclarations,
    call: &MirInstr,
) -> Option<MirPlace> {
    let addresses = mojito::mir::operand_addresses(function, declarations);
    call.consumed_receiver(&addresses).cloned()
}

#[test]
fn implicitly_copied_tuple_transform_receivers_take_an_owned_copy() {
    let source = "def main():\n    var pair = Tuple(1, 2)\n    var suffix = Tuple(3)\n    var reversed = pair.reverse()\n    var joined = pair.concat(suffix)\n    print(pair, suffix, reversed, joined)\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile Tuple transforms");
    let checked_calls = compiled
        .checked()
        .expressions()
        .iter()
        .filter(|expression| {
            matches!(
                &expression.op,
                CheckedOp::MethodCall { method, .. }
                    if matches!(method.as_str(), "reverse" | "concat")
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(checked_calls.len(), 2);
    let tables = compiled.checked().tables();
    assert!(
        checked_calls.iter().all(|expression| {
            matches!(
                &expression.op,
                CheckedOp::MethodCall { object, .. }
                    if tables.expression(*object).is_some_and(|object| matches!(
                        object.op,
                        CheckedOp::Implicit {
                            op: ImplicitOp::Consume { .. },
                            operand,
                        } if tables.expression(operand).is_some_and(|copied| matches!(
                            copied.op,
                            CheckedOp::Implicit {
                                op: ImplicitOp::Copy,
                                ..
                            }
                        ))
                    ))
            )
        }),
        "{checked_calls:#?}"
    );

    let mir = compiled.mir().clone();
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main MIR")
        .1;
    let calls = main
        .body
        .instrs
        .iter()
        .filter_map(|instruction| {
            called_method(instruction)
                .filter(|call| matches!(call.method, "reverse" | "concat"))
                .map(|call| {
                    (
                        call.recv,
                        consumed_receiver_place(main, &mir.declarations, instruction),
                    )
                })
        })
        .collect::<Vec<_>>();
    assert_eq!(calls.len(), 2, "{calls:#?}");
    // A register-passable `Tuple`'s copy is the owned value the `deinit`
    // receiver takes, as upstream passes it: it consumes no storage, and
    // never the source's place.
    let copied = |receiver: Reg| {
        main.body.instrs.iter().any(|instruction| {
            matches!(
                &**instruction,
                MirInstr::CopyValue { dest, .. }
                    | MirInstr::UseVar { dest, mode: UseMode::Copy, .. } if *dest == receiver
            )
        })
    };
    assert!(
        calls
            .iter()
            .all(|(receiver, place)| place.is_none() && copied(*receiver)),
        "{main:#?}"
    );
    let pair = main
        .var_names
        .iter()
        .position(|name| name == "pair")
        .expect("pair variable") as u32;
    assert!(
        !main.body.instrs.iter().any(
            |instruction| matches!(&**instruction, MirInstr::ConsumeVar { var } if *var == pair)
        ),
        "an implicit receiver copy must not consume the source place"
    );
    let suffix = main
        .var_names
        .iter()
        .position(|name| name == "suffix")
        .expect("suffix variable") as u32;
    assert!(
        !main.body.instrs.iter().any(
            |instruction| matches!(&**instruction, MirInstr::ConsumeVar { var } if *var == suffix)
        ),
        "an implicitly copied deinit argument must not consume its source place"
    );
}

#[test]
fn parameterized_explicit_destroy_receiver_consumes_its_place() {
    // `counter^.take_param[2]()` passes the memory-only `deinit` receiver
    // as a `ref.make` of `counter`, as the unparameterized
    // `counter^.take()` does: the call consumes the storage, with no
    // forwarded copy of it in a register.
    let source = "struct Counter(Movable):\n    var value: Int\n    def __init__(out self, value: Int):\n        self.value = value\n    def take_param[n: Int](deinit self) -> Int:\n        return self.value + n\n\ndef main():\n    var counter = Counter(40)\n    print(counter^.take_param[2]())\n";
    let mir = lower_program(&linked(source)).expect("checked lowering");
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main MIR")
        .1;
    let counter = main
        .var_names
        .iter()
        .position(|name| name == "counter")
        .expect("counter variable") as u32;
    let place = main
        .body
        .instrs
        .iter()
        .find_map(|instruction| {
            called_method(instruction)
                .filter(|call| call.method == "take_param")
                .map(|_| consumed_receiver_place(main, &mir.declarations, instruction))
        })
        .expect("parameterized method call")
        .expect("the explicit destroy addresses its receiver");
    assert!(place.is_whole_root() && place.root == counter, "{main:#?}");
    assert!(
        !main.body.instrs.iter().any(|instruction| matches!(
            &**instruction,
            MirInstr::UseVar { var, mode: UseMode::Forward, .. } if *var == counter
        )),
        "{main:#?}"
    );
}

#[test]
fn memory_only_slice_literal_is_read_from_its_call_result_slot() {
    // A `ContiguousSlice` is memory-only, so the construction a slice
    // literal bound to it is spelled as, positional or keyword, lives in a
    // call-result slot the subscript reads in place, as upstream's
    // `__call_result_tmp__`.
    let source = "def main():\n    var xs: List[Int] = [0, 1, 2, 3]\n    print(len(xs[1:3]))\n    var e = StringSpan(\"xyz\")\n    print(e[byte=1:3])\n";
    let compiled = Compiler::default()
        .with_pre_elaboration(false)
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let drops = drop_elaborated(&compiled);
    let main = mir_function(&drops, "main");
    let slot_place = |place: Option<&MirPlace>| {
        place.is_some_and(|place| {
            place.is_whole_root()
                && main.var_names[place.root as usize].starts_with(mojito::mir::CALL_RESULT_SLOT)
        })
    };
    let addresses = mojito::mir::operand_addresses(main, &drops.declarations);
    let subscripts = nested_instructions(&main.body)
        .into_iter()
        .filter_map(|instruction| called_method(instruction))
        .filter(|call| call.method == "__getitem__")
        .map(|call| call.args.first().and_then(|index| addresses.made(*index)))
        .collect::<Vec<_>>();
    assert_eq!(subscripts.len(), 2, "{main:#?}");
    assert!(slot_place(subscripts[0]), "{main:#?}");
    assert!(slot_place(subscripts[1]), "{main:#?}");
}

#[test]
fn builtin_reads_a_string_parameter_in_place() {
    // `input(prompt)` binds its `String` as upstream's `read` parameter
    // does: the call retains the parameter's place, and nothing copies or
    // moves it into a register.
    let source = "def ask(prompt: String) raises -> String:\n    return input(prompt)\n\ndef main():\n    try:\n        print(ask(String(\"? \")))\n    except e:\n        print(e)\n";
    let compiled = Compiler::default()
        .with_pre_elaboration(false)
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    // Lowered, the parameter is its entry register, the address the caller
    // passed: the call takes that address, and nothing loads through it.
    let body = mir_function(compiled.elaborated_mir(), "ask");
    let instructions = nested_instructions(&body.body);
    let prompt = body.entry_regs[0];
    let argument = instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0 == LangItem::Input.linked() => {
                args.first().copied()
            }
            _ => None,
        })
        .expect("input call");
    assert_eq!(
        address_source(body, argument),
        prompt,
        "the read argument keeps its place: {body:#?}"
    );
    assert!(
        !instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstr::PopLoad { pointer, .. } if address_source(body, *pointer) == prompt
        )),
        "{body:#?}"
    );
}

/// The register a lowered address `reg` of `function` converts or casts
/// from, following `pointer.convert` and `pointer.bitcast` back to the
/// first address that is neither.
fn address_source(function: &MirFunction, reg: Reg) -> Reg {
    let instructions = nested_instructions(&function.body);
    let mut at = reg;
    while let Some(value) = instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstr::PointerConvert { dest, value } | MirInstr::PointerBitcast { dest, value }
                if *dest == at =>
            {
                Some(*value)
            }
            _ => None,
        })
    {
        at = value;
    }
    at
}

#[test]
fn converted_memory_only_subscript_key_reads_its_source_in_place() {
    // `StridedSlice.__init__(other: Slice)` reads its source, so `s` is
    // read where it lies, and the converted key lives in a call-result slot
    // the subscript reads; no register of either type is destroyed whole.
    let source = "def main():\n    var xs: List[Int] = [0, 1, 2, 3, 4]\n    var s = Slice(None, None, -1)\n    print(xs[s])\n";
    let compiled = Compiler::default()
        .with_pre_elaboration(false)
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let drops = drop_elaborated(&compiled);
    let main = mir_function(&drops, "main");
    let instructions = nested_instructions(&main.body);
    let addresses = mojito::mir::operand_addresses(main, &drops.declarations);
    let (key, source_place) = instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call {
                dest, func, args, ..
            } if func.0.contains("StridedSlice.__init__") => Some((*dest, addresses.made(args[0]))),
            _ => None,
        })
        .expect("the conversion");
    let source_place = source_place.expect("the conversion reads its source's place");
    assert!(
        source_place.is_whole_root() && main.var_names[source_place.root as usize] == "s",
        "{main:#?}"
    );
    assert!(
        instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstr::DefVar { var, src, .. }
                if *src == key
                    && main.var_names[*var as usize].starts_with(mojito::mir::CALL_RESULT_SLOT)
        )),
        "{main:#?}"
    );
    assert!(
        !instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstr::UseVar {
                mode: UseMode::Copy,
                ..
            } | MirInstr::Drop { .. }
        )),
        "{main:#?}"
    );
}

#[test]
fn transferred_temporary_receiver_is_its_call_result_slot() {
    // `^` over a temporary owned receiver hands the `deinit` method that
    // temporary's call-result slot, by its `ref.make` as upstream passes a
    // `DeinitMem` operand.
    let source = "trait Rel:\n    def release(deinit self): ...\n\nstruct H(Movable, Rel):\n    var id: Int\n\n    def __init__(out self, id: Int):\n        self.id = id\n\n    def release(deinit self):\n        print(self.id)\n\ndef pk[T: Rel & Movable](var x: T) -> T:\n    return x^\n\ndef through[T: Rel & Movable](var x: T):\n    pk(x^)^.release()\n\ndef main():\n    through(H(4))\n";
    let compiled = Compiler::default()
        .with_pre_elaboration(false)
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let drops = drop_elaborated(&compiled);
    let slot_backed = |function: &MirFunction, reg: Reg| {
        nested_instructions(&function.body)
            .into_iter()
            .any(|instruction| match instruction {
                MirInstr::UseVar { dest, var, .. }
                | MirInstr::LoadPlace {
                    dest,
                    place: MirPlace { root: var, .. },
                }
                | MirInstr::MakeRef {
                    dest,
                    place: MirPlace { root: var, .. },
                } => {
                    *dest == reg
                        && function.var_names[*var as usize]
                            .starts_with(mojito::mir::CALL_RESULT_SLOT)
                }
                _ => false,
            })
    };
    let through = mir_function(&drops, "through");
    let receiver = nested_instructions(&through.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::CallParam {
                callee,
                recv: Some(recv),
                ..
            } if callee.requirement.contains(".release") => Some(*recv),
            instruction => called_method(instruction)
                .filter(|call| call.method == "release")
                .map(|call| call.recv),
        })
        .expect("the release call");
    assert!(slot_backed(through, receiver), "{through:#?}");
}

#[test]
fn implicitly_copied_consuming_receiver_is_consumed_in_its_call_result_slot() {
    // `v.unwrap[Int]()` over an `ImplicitlyCopyable` `Variant` copies `v`
    // into a call-result slot whose `ref.make` the `deinit` receiver is,
    // as upstream passes the copy's temporary as the `DeinitMem` operand.
    let source = "from std.utils import Variant\n\ndef main():\n    var v = Variant[Int, String](3)\n    print(v.unwrap[Int]())\n";
    let compiled = Compiler::default()
        .with_pre_elaboration(false)
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let drops = drop_elaborated(&compiled);
    let main = mir_function(&drops, "main");
    let place = nested_instructions(&main.body)
        .into_iter()
        .find_map(|instruction| {
            called_method(instruction)
                .filter(|call| call.method == "unwrap")
                .map(|_| consumed_receiver_place(main, &drops.declarations, instruction))
        })
        .expect("the unwrap call")
        .expect("the copied receiver's address");
    assert!(
        place.is_whole_root()
            && main.var_names[place.root as usize].starts_with(mojito::mir::CALL_RESULT_SLOT),
        "{main:#?}"
    );
}

#[test]
fn memory_only_slice_subscript_result_is_read_from_its_call_result_slot() {
    // `xs[::2]` returns a `List` through memory, so `print` reads it in its
    // call-result slot, which drop elaboration destroys after the call.
    let source = "def main():\n    var xs: List[Int] = [0, 1, 2, 3]\n    print(xs[::2])\n";
    let compiled = Compiler::default()
        .with_pre_elaboration(false)
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let drops = drop_elaborated(&compiled);
    let main = mir_function(&drops, "main");
    let instructions = nested_instructions(&main.body);
    // The slice literal is the `StridedSlice` construction it is spelled
    // as, so the subscript is `List`'s one-operand slice accessor.
    let result = instructions
        .iter()
        .find_map(|instruction| accessor_call(instruction, "List.__getitem__"))
        .map(|call| call.dest)
        .expect("slice subscript");
    assert!(
        instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstr::DefVar { var, src, .. }
                if *src == result
                    && main.var_names[*var as usize].starts_with(mojito::mir::CALL_RESULT_SLOT)
        )),
        "{main:#?}"
    );
    assert!(
        !instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstr::Drop { reg, .. } if *reg == result
        )),
        "{main:#?}"
    );
}

#[test]
fn parameterized_implicit_receiver_copy_consumes_a_call_result_slot() {
    let source = "@fieldwise_init\nstruct Counter(ImplicitlyCopyable):\n    var value: Int\n    def take_param[n: Int](deinit self) -> Int:\n        return self.value + n\n\ndef main():\n    var counter = Counter(40)\n    print(counter.take_param[2]())\n    print(counter.value)\n";
    let mir = lower_program(&linked(source)).expect("checked lowering");
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main MIR")
        .1;
    let call = main
        .body
        .instrs
        .iter()
        .find_map(|instruction| {
            let call = called_method(instruction).filter(|call| call.method == "take_param")?;
            let callee = mir.declarations.function(call.resolved?)?;
            Some((
                consumed_receiver_place(main, &mir.declarations, instruction),
                &callee.param_decls,
            ))
        })
        .expect("parameterized method call");
    // The copy lives in a call-result slot the `deinit` receiver consumes,
    // never in `counter`'s place.
    assert!(
        call.0.as_ref().is_some_and(|place| {
            place.is_whole_root()
                && main.var_names[place.root as usize].starts_with(mojito::mir::CALL_RESULT_SLOT)
        }),
        "{main:#?}"
    );
    assert_eq!(call.1.len(), 1);
    let counter = main
        .var_names
        .iter()
        .position(|name| name == "counter")
        .expect("counter variable") as u32;
    assert!(!main.body.instrs.iter().any(
        |instruction| matches!(&**instruction, MirInstr::ConsumeVar { var } if *var == counter)
    ));
}

#[test]
fn raising_iterator_lowers_to_a_typed_raising_next_call() {
    let source = "@fieldwise_init\nstruct StopIteration:\n    var marker: Int\n\n@fieldwise_init\nstruct I:\n    var current: Int\n    var end: Int\n    def __next__(mut self) raises StopIteration -> Int:\n        if self.current >= self.end:\n            raise StopIteration(0)\n        var result = self.current\n        self.current += 1\n        return result\n\n@fieldwise_init\nstruct C:\n    var end: Int\n    def __iter__(self) -> I:\n        return I(0, self.end)\n\ndef main():\n    for value in C(2):\n        print(value)\n";
    let program = lower_program(&linked(source)).expect("checked lowering");
    let main = mir_function(&program, "main");
    let instructions = nested_instructions(&main.body);
    // The program's own `StopIteration` is module-qualified beside the
    // library's.
    let dest = instructions
        .iter()
        .filter_map(|instruction| called_method(instruction))
        .find(|call| {
            call.method == "__next__"
                && call.raises.is_some_and(|raises| {
                    matches!(
                        raises.kind(),
                        mojito::TyKind::Struct(name, arguments)
                            if name.ends_with("$StopIteration") && arguments.is_empty()
                    )
                })
        })
        .expect("typed raising `__next__` call")
        .dest;
    // The step returns its element, not a reference to it.
    assert_eq!(main.reg_types.get(&dest.0), Some(&Ty::int()));
}

// Pins the erased machinery via the raw check_program seam; under the
// authoritative Compiler this program's closed applications monomorphize
// and the adapter appears only in retained-template residue.
#[test]
fn abstract_next_calls_retain_the_copyable_reference_adapter() {
    let source = include_str!("../conformance/fixtures/copyable_iterator_refinement.mojo");
    let program = lower_program(&parse(source).expect("parse")).expect("checked lowering");

    let take = &program
        .functions
        .iter()
        .find(|(name, _)| name == "take")
        .expect("generic take MIR")
        .1;
    let direct = nested_instructions(&take.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::MethodCall {
                method,
                resolved,
                reference_result,
                result_adapter,
                ..
            } if method == "__next__" => Some((resolved, reference_result, result_adapter)),
            _ => None,
        })
        .expect("abstract __next__ method call");
    assert!(
        direct
            .0
            .as_deref()
            .is_some_and(|target| target.starts_with("__trait_dispatch.__next__"))
    );
    assert!(direct.1.is_none(), "abstract contract has a value ABI");
    assert_eq!(
        direct.2.as_deref().map(|adapter| adapter.kind),
        Some(mojito::checked::CheckedResultAdapter::CopyIteratorReference)
    );

    let loop_source = include_str!("../assets/ok/generic_copyable_iterator_refinement.mojo");
    let loop_program = compiled_mir(loop_source);
    let first = &loop_program
        .functions
        .iter()
        .find(|(name, _)| name == "first")
        .expect("generic first MIR")
        .1;
    let loop_adapter = nested_instructions(&first.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::MethodCall {
                resolved: Some(target),
                result_adapter,
                ..
            } if target == "__trait_dispatch.__next__$ov$" => Some(result_adapter),
            _ => None,
        })
        .expect("abstract iterator next call");
    assert_eq!(
        loop_adapter.as_deref().map(|adapter| adapter.kind),
        Some(mojito::checked::CheckedResultAdapter::CopyIteratorReference)
    );
}

#[test]
fn bounded_iterator_carries_its_checked_element_type_into_mir() {
    let source = "def main():\n    for value in range(2):\n        print(value)\n";
    let program = lower_program(&parse(source).expect("parse")).expect("checked lowering");
    let main = &program
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main MIR")
        .1;
    // `range` is the library's nominal iterator: its element is the result
    // of its raising `__next__`.
    let element = nested_instructions(&main.body)
        .into_iter()
        .find_map(|instruction| {
            called_method(instruction)
                .filter(|call| call.method == "__next__")
                .map(|call| call.dest)
        })
        .expect("bounded iterator __next__");
    assert_eq!(main.reg_types.get(&element.0), Some(&Ty::int()));
    assert!(
        nested_instructions(&main.body)
            .into_iter()
            .any(|instruction| matches!(
                instruction,
                MirInstr::DefVar {
                    src,
                    binding_ty: Some(binding_ty),
                    ..
                } if *src == element && *binding_ty == Ty::int()
            ))
    );
}

#[test]
fn lowers_a_simple_function_body() {
    // `var x = 1 + 2; return x` — one block, flattened to ANF, returning a reg.
    let (_, mir) = checked_main("def main() -> Int:\n    var x: Int = 1 + 2\n    return x\n");

    assert!(
        matches!(mir.body.term, MirTerm::Return(Some(_))),
        "returns a value"
    );
    // The sum is one call of `IntLiteral`'s declared `__add__` over the two
    // constants, bound by one `DefVar`.
    let ops = |matches: fn(&MirInstr) -> bool| {
        mir.body
            .instrs
            .iter()
            .filter(|instruction| matches(instruction))
            .count()
    };
    assert_eq!(
        ops(|i| matches!(
            i,
            MirInstr::MethodCall { resolved: Some(target), .. }
                if target.starts_with("IntLiteral.__add__")
        )),
        1,
        "{:#?}",
        mir.body.instrs
    );
    assert_eq!(ops(|i| matches!(i, MirInstr::DefVar { .. })), 1);

    // VarId consistency: the `DefVar` and the returned `UseVar` name the same var.
    let def = mir.body.instrs.iter().find_map(|i| match &**i {
        MirInstr::DefVar { var, .. } => Some(*var),
        _ => None,
    });
    let used = mir.body.instrs.iter().find_map(|i| match &**i {
        MirInstr::UseVar { var, .. } => Some(*var),
        _ => None,
    });
    assert_eq!(
        def, used,
        "def and use must refer to the same VarId (seeded interner)"
    );
}

#[test]
fn temps_carry_real_source_spans() {
    // End-to-end span propagation (lexer → parser → MIR): each temp's recorded
    // span must slice the exact source text of the expression it came from.
    let src = "def main(y: Int) -> Int:\n    return y + 100\n";
    let (_, mir) = checked_main(src);
    let spans = &mir.spans.0;

    // The `y` read and the `100` constant each get a fresh reg; find them and
    // confirm their spans point back at the real tokens (not the old `(0, 0)`).
    let const_reg = mir
        .body
        .instrs
        .iter()
        .find_map(|i| match &**i {
            MirInstr::Const { dest, .. } => Some(dest.0),
            _ => None,
        })
        .expect("a Const temp");
    let (cspan, _) = &spans[&const_reg];
    assert_eq!(
        cspan.syntax, None,
        "MIR spans retain provenance, not semantic IDs"
    );
    assert_eq!(&src[cspan.span.0..cspan.span.1], "100");
    assert_ne!(
        cspan.span,
        (0, 0),
        "spans must be real, not the placeholder"
    );

    // The `y` read, the operator's receiver, records its origin.
    let (_, origin) = spans
        .values()
        .find(|(span, _)| &src[span.span.0..span.span.1] == "y")
        .expect("a read of `y`");
    assert!(origin.is_some(), "a variable read records its origin VarId");
}

#[test]
fn control_flow_block_count_matches_hir() {
    let source = "def main(a: Bool):\n    if a:\n        var x: Int = 1\n    else:\n        var y: Int = 2\n";
    let (_, mir) = checked_main(source);
    assert!(matches!(
        mir.body.instrs.last().map(|op| &op.instr),
        Some(MirInstr::If { .. })
    ));
}

#[test]
fn structured_loops_build_labeled_region_ops() {
    let source = r"
def main():
    var n = 0
    while n < 3:
        n += 1
        if n == 2:
            continue
    else:
        print(n)
    for i in range(4):
        if i == 3:
            break
        elif i == 1:
            pass
        print(i)
";
    let (_, mir) = checked_main(source);
    let mut labels = Vec::new();
    let mut leaves = Vec::new();
    loop_labels(&mir.body, &mut labels, &mut leaves);
    assert_eq!(labels.len(), 2);
    assert_ne!(labels[0], labels[1], "every loop has its own label");
    assert!(!leaves.is_empty());
    assert!(
        leaves
            .iter()
            .all(|label| label.is_some_and(|l| labels.contains(&l))),
        "every break/continue names a loop of the function: {leaves:?}"
    );
}

/// Collect the label of each `loop` op in `blocks`, at any depth, and the
/// label each `break`/`continue` names.
fn loop_labels(block: &MirBlock, labels: &mut Vec<LoopLabel>, leaves: &mut Vec<Option<LoopLabel>>) {
    if let MirTerm::Break { label, .. } | MirTerm::Continue { label, .. } = &block.term {
        leaves.push(*label);
    }
    for instruction in &block.instrs {
        match &**instruction {
            MirInstr::Loop { label, body, .. } => {
                labels.extend(*label);
                loop_labels(body, labels, leaves);
            }
            MirInstr::If {
                then,
                elifs,
                orelse,
                ..
            } => {
                loop_labels(then, labels, leaves);
                for elif in elifs {
                    loop_labels(&elif.cond, labels, leaves);
                    loop_labels(&elif.then, labels, leaves);
                }
                loop_labels(orelse, labels, leaves);
            }
            _ => {}
        }
    }
}

#[test]
fn nested_calls_flatten_to_temps_in_order() {
    // `f(g(x))` ⇒ UseVar(x); Call g([x]); Call f([g_result]).
    let is = instrs(
        "def g(x: Int) -> Int:\n    return x\n\ndef f(x: Int):\n    pass\n\ndef main():\n    var x = 1\n    f(g(x))\n",
    );
    let read = is
        .iter()
        .position(|i| matches!(i, MirInstr::UseVar { .. }))
        .expect("the read of x");
    assert_eq!(is.len(), read + 3, "{is:?}");
    match (&is[read + 1], &is[read + 2]) {
        (
            MirInstr::Call {
                func: g,
                args: ga,
                dest: gd,
                ..
            },
            MirInstr::Call {
                func: f, args: fa, ..
            },
        ) => {
            assert_eq!(g.0, "g");
            assert_eq!(f.0, "f");
            assert_eq!(ga.len(), 1);
            assert_eq!(
                fa,
                &vec![*gd],
                "outer call takes the inner call's result register"
            );
        }
        other => panic!("expected two Calls, got {other:?}"),
    }
}

#[test]
fn transfer_lowers_to_a_move_use() {
    // `x^` is a move out of the variable. (An owned parameter takes the
    // slot's storage instead, as a forward.)
    let is = instrs("def main():\n    var s = String(\"a\")\n    var t = s^\n    print(t)\n");
    assert!(is.iter().any(|i| matches!(
        i,
        MirInstr::UseVar {
            mode: mojito::mir::UseMode::Move,
            ..
        }
    )));
}

#[test]
fn member_write_lowers_to_a_store_through_a_place() {
    // `p.x = 1` ⇒ Const(1); Store { place: p.x }.
    let is = instrs(&pointer_program("    var p = P(0)\n    p.x = 1\n"));
    let store = is.iter().find_map(|i| match i {
        MirInstr::Store { place, .. } => Some(place),
        _ => None,
    });
    match store {
        Some(MirPlace { proj, .. }) => {
            assert!(matches!(proj.as_slice(), [Proj::Field(f)] if f == "x"));
        }
        None => panic!("expected a Store, got {is:?}"),
    }
}

#[test]
fn checked_mir_places_carry_root_projection_and_storage_types() {
    let program = parse(
        "@fieldwise_init\nstruct Cell:\n    var value: Int\n\ndef main():\n    var cell = Cell(1)\n    cell.value = 2\n",
    )
    .expect("parse");
    let mir = lower_program(&program).expect("checked lowering");
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let function = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .unwrap();
    let place = function
        .1
        .body
        .instrs
        .iter()
        .find_map(|instruction| match &**instruction {
            MirInstr::Store { place, .. } => Some(place),
            _ => None,
        })
        .expect("typed store place");
    assert!(place.is_typed());
    assert!(
        matches!(place.root_ty.as_ref().map(Ty::kind), Some(mojito::TyKind::Struct(name, _)) if name == "Cell")
    );
    assert_eq!(place.projection_tys, vec![Ty::int()]);
    assert_eq!(place.ty, Some(Ty::int()));
}

#[test]
fn index_write_stores_through_its_accessor_handle() {
    // `xs[0] = 1` ⇒ `Pointer`'s library `__getitem__` returns a mutable
    // reference to the element, as upstream's does, and the write goes
    // through that handle: one accessor call, then `WriteRef`.
    let is = instrs(&pointer_program("    xs[0] = 1\n"));
    let handles: Vec<Reg> = is
        .iter()
        .filter_map(|i| match i {
            MirInstr::Index {
                dest,
                call: Some(call),
                ..
            } if call.target.starts_with("Pointer.__getitem__") => Some(*dest),
            _ => None,
        })
        .collect();
    let written = is.iter().find_map(|i| match i {
        MirInstr::WriteRef { reference, .. } => Some(*reference),
        _ => None,
    });
    assert!(
        handles.len() == 1 && written == Some(handles[0]),
        "index write should store through its accessor's handle, got {is:?}"
    );
}

#[test]
fn a_struct_subscript_over_int_takes_no_other_indexer() {
    // `Row`'s subscripts take an `Int`, which the pin converts no other
    // `Indexer` to ("value passed to 'i' cannot be converted from 'Offset'
    // to 'Int'"); the bundled `List` declares upstream's `Some[Indexer]`
    // overloads, which take one as it is.
    let source = "@fieldwise_init\nstruct Offset(Indexer):\n    var value: Int\n    def __mlir_index__(self) -> __mlir_type.index:\n        return self.value.__mlir_index__()\n\nstruct Row:\n    var items: List[Int]\n    def __init__(out self):\n        self.items = [3, 7, 11]\n    def __getitem__(self, i: Int) -> Int:\n        return self.items[i]\n    def __setitem__(mut self, i: Int, v: Int):\n        self.items[i] = v\n\ndef main():\n    var values = Row()\n    values[Offset(1)] = 9\n    print(values[Offset(1)])\n";
    let error = Compiler::default()
        .with_snippet_module_scope()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect_err("an Indexer at an Int subscript");
    assert!(
        error.to_string().contains("__getitem__") || error.to_string().contains("__setitem__"),
        "{error}"
    );
}

#[test]
fn nested_place_write_stacks_projections() {
    // `q.items[i].x = 1` ⇒ the subscript's base is the place `q.items`, its
    // accessor's reference handle is bound to a slot, and the store's place
    // projects `x` through that handle.
    let is = instrs(&pointer_program("    q.items[0].x = 1\n"));
    let loaded = is
        .iter()
        .find_map(|i| match i {
            MirInstr::LoadPlace { dest, place }
                if matches!(place.proj.as_slice(), [Proj::Field(a)] if a == "items") =>
            {
                Some(*dest)
            }
            _ => None,
        })
        .expect("a load of `q.items`");
    let handle = is
        .iter()
        .find_map(|i| match i {
            MirInstr::Index {
                dest,
                base,
                call: Some(_),
                ..
            } if *base == loaded => Some(*dest),
            _ => None,
        })
        .expect("the accessor call over `q.items`");
    let slot = is
        .iter()
        .find_map(|i| match i {
            MirInstr::DefVar { var, src, .. } if *src == handle => Some(*var),
            _ => None,
        })
        .expect("the handle's slot");
    let place = is
        .iter()
        .find_map(|i| match i {
            MirInstr::Store { place, .. } => Some(place),
            _ => None,
        })
        .expect("a Store");
    assert!(
        place.root == slot
            && place.through == Some(slot)
            && matches!(place.proj.as_slice(), [Proj::Field(b)] if b == "x"),
        "got {place:?}"
    );
}

#[test]
fn aug_assign_on_a_name_is_read_modify_write() {
    // `x += 1` ⇒ a read of `x`, then `SIMD.__iadd__` over `x`'s own place,
    // as upstream's in-place dunder mutates its receiver: the declaration is
    // the one write.
    let (_, main) = checked_main("def main():\n    var x = 1\n    x += 1\n");
    let addresses = mojito::mir::operand_addresses(&main, &MirDeclarations::default());
    let is = &main.body.instrs;
    let writes: Vec<_> = is
        .iter()
        .filter_map(|i| match &**i {
            MirInstr::DefVar { var, .. } => Some(*var),
            _ => None,
        })
        .collect();
    assert_eq!(writes.len(), 1, "{is:?}");
    let in_place: Vec<_> = is
        .iter()
        .filter_map(|i| match &**i {
            MirInstr::MethodCall {
                method,
                resolved,
                recv,
                recv_writes: true,
                ..
            } if method == "__iadd__" => addresses
                .made(*recv)
                .map(|place| (resolved.as_deref(), place.root)),
            _ => None,
        })
        .collect();
    assert_eq!(in_place, [(Some("SIMD.__iadd__"), writes[0])], "{is:?}");
}

#[test]
fn aug_assign_through_a_place_loads_and_stores_the_same_place() {
    // `xs[0] += 1` ⇒ one accessor call, whose mutable reference `__iadd__`
    // writes through — i.e. the subscript index is flattened once and
    // shared (not re-evaluated for the write).
    let (_, main) = checked_main(&pointer_program("    xs[0] += 1\n"));
    let addresses = mojito::mir::operand_addresses(&main, &MirDeclarations::default());
    let is = &main.body.instrs;
    let handles: Vec<Reg> = is
        .iter()
        .filter_map(|i| match &**i {
            MirInstr::Index {
                dest,
                call: Some(_),
                ..
            } => Some(*dest),
            _ => None,
        })
        .collect();
    let [handle] = handles[..] else {
        panic!("expected one accessor call: {is:?}");
    };
    let loaded = is.iter().find_map(|i| match &**i {
        MirInstr::DefVar { var, src, .. } if *src == handle => Some(*var),
        _ => None,
    });
    let stored = is.iter().find_map(|i| match &**i {
        MirInstr::MethodCall { method, recv, .. } if method == "__iadd__" => addresses
            .made(*recv)
            .filter(|place| place.through == Some(place.root) && place.proj.is_empty())
            .map(|place| place.root),
        _ => None,
    });
    assert!(
        loaded.is_some() && loaded == stored,
        "the in-place write goes through the one accessor handle: {is:?}"
    );
}

#[test]
fn program_driver_makes_a_function_per_def_and_method() {
    let program = parse(
        "def f() -> Int:\n    return 1\n\n@fieldwise_init\nstruct P:\n    var x: Int\n    def get(self) -> Int:\n        return self.x\n\nvar top: Int = 0\n",
    )
    .unwrap();
    let mir = lower_program(&program).expect("type error");
    let names: Vec<&str> = mir.functions.iter().map(|(n, _)| n.as_str()).collect();
    assert!(names.contains(&"f"), "a def becomes a function: {names:?}");
    assert!(
        names.contains(&"P.get"),
        "a method becomes Struct.method: {names:?}"
    );
    assert!(
        names.contains(&"__toplevel__"),
        "top-level stmts collect into __toplevel__: {names:?}"
    );
}

/// What a body nests is declared before any body is lowered, as upstream
/// declares a closure's storage before it emits its body: each nested
/// `def` and lambda, a capturing one's storage with its members and
/// `__call__`, over the storage's own parameters, and the functions its
/// defaults and compile-time expressions lift, with the lambdas in them.
#[test]
fn a_program_declares_what_its_bodies_nest_before_lowering_any() {
    let compiled = Compiler::default()
        .compile_source(
            r"
def twice(x: Int) -> Int:
    return x * 2

def outer[n: Int](k: Int) -> Int:
    comptime c = (lambda (x: Int) -> Int: x + n)(4)

    def plain(x: Int = twice(n)) -> Int:
        return x + n

    def cap(x: Int = twice(n)) {var k} -> Int:
        def inner(y: Int) -> Int:
            return y + n

        return inner(x) + k

    return plain() + cap() + c

def main():
    print(outer[4](5))
",
            Path::new("nested.mojo"),
        )
        .expect("the program compiles");
    let declared = mojito::mir::declare_program(compiled.checked(), None);
    assert_eq!(declared.invariant_errors, Vec::<String>::new());
    let declarations = declared.declarations;
    for (name, _) in &compiled.mir().functions {
        assert!(
            name == "__toplevel__" || declarations.function(name).is_some(),
            "`{name}` is lowered undeclared"
        );
    }
    let storage = declarations
        .structure("outer$cap$__storage")
        .expect("the closure's storage is declared");
    let members: Vec<&str> = storage
        .members
        .iter()
        .map(|entry| entry.member.as_str())
        .collect();
    assert_eq!(members, ["__call__"]);
    // Everything lifted under the storage names the storage's parameter, and
    // everything else the enclosing declaration's.
    let binder = |name: &str| {
        let declaration = declarations.function(name).expect("the function declares");
        declaration.param_decls[0].id().clone()
    };
    let own = storage.param_decls[0].id();
    assert_ne!(*own, binder("outer"));
    assert_eq!(binder("$default$outer$cap$__storage.cap$x"), *own);
    assert_eq!(binder("$default$outer$plain$x"), binder("outer"));
}

#[test]
fn checked_lowering_owns_typed_declarations_and_normalized_defaults() {
    let program = parse("def f(x: UInt = 3):\n    pass\n").expect("parse");
    let checked = mojito::check_program(&program).expect("check");
    let mir = mojito::mir::lower_checked_program(&checked);
    let declaration = mir
        .declarations
        .functions
        .iter()
        .find(|declaration| declaration.lowered_name == "f")
        .unwrap();
    assert_eq!(declaration.param_types, vec![Ty::uint()]);
    assert!(matches!(
        declaration.defaults.as_slice(),
        [Some(mojito::CheckedConst::Int(value))] if value.to_i64() == Some(3)
    ));
}

#[test]
fn executable_mir_carries_checked_binding_and_parameter_types() {
    let program =
        parse("def widen(x: UInt):\n    var y: Float64 = 3\n    print(x, y)\n").expect("parse");
    let checked = mojito::check_program(&program).expect("check");
    let mir = mojito::mir::lower_checked_program(&checked);
    let function = mir
        .functions
        .iter()
        .find(|(name, _)| name == "widen")
        .expect("lowered function");

    assert_eq!(
        mir.declarations.signature("widen").param_tys(&function.1),
        vec![Ty::uint()]
    );
    assert!(function.1.body.instrs.iter().any(|instruction| matches!(
        &**instruction,
        MirInstr::DefVar {
            binding_ty: Some(binding_ty),
            ..
        } if *binding_ty == Ty::float64()
    )));
}

#[test]
fn literal_materialization_is_explicit_in_typed_mir() {
    let program =
        parse("def main():\n    var value: Int = 18446744073709551623\n    print(value)\n")
            .expect("parse");
    let checked = mojito::check_program(&program).expect("check");
    let mir = mojito::mir::lower_checked_program(&checked);
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    let instructions = main.body.instrs.iter();
    assert!(instructions.clone().any(|instruction| matches!(
        &**instruction,
        MirInstr::Const {
            k: mojito::mir::Const::IntLiteral(value),
            ..
        } if value.to_string() == "18446744073709551623"
    )));
    // The literal converts at `Int`'s storage and `Int` is created over
    // it, as `SIMD.__init__(IntLiteral)` does.
    let int_storage = mojito::types::storage_ty(&Ty::int());
    let storage = instructions
        .clone()
        .find_map(|instruction| match &**instruction {
            MirInstr::MaterializeLiteral { dest, target, .. } if *target == int_storage => {
                Some(*dest)
            }
            _ => None,
        })
        .expect("materialization at the storage");
    assert!(instructions.clone().any(|instruction| matches!(
        &**instruction,
        MirInstr::MakeStruct { dest, fields }
            if fields.as_slice() == [storage] && main.reg_types.get(&dest.0) == Some(&Ty::int())
    )));
}

#[test]
fn multi_lane_literal_materializes_at_the_vector_storage() {
    // `return 1` at a vector and a literal default at a vector parameter
    // convert at the whole `!kgen.simd` storage, as upstream's
    // `#pop.int_literal_convert` is typed at `Self._mlir_type`, and create
    // the `SIMD` over it; no `simd.make` splats the unconverted literal.
    let program = linked(concat!(
        "def ones() -> SIMD[DType.int32, 4]:\n    return 1\n\n",
        "def doubled(x: SIMD[DType.float64, 2] = 0.5) -> SIMD[DType.float64, 2]:\n",
        "    return x * 2\n\n",
        "def main():\n    print(ones(), doubled())\n",
    ));
    let checked = mojito::check_program(&program).expect("check");
    let mir = mojito::mir::lower_checked_program(&checked);
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let function = |name: &str| {
        &mir.functions
            .iter()
            .find(|(found, _)| found == name)
            .unwrap_or_else(|| panic!("{name} lowered"))
            .1
    };
    let converts_at = |function: &mojito::mir::MirFunction, simd: &Ty| {
        let storage_ty = mojito::types::storage_ty(simd);
        let instructions = function.body.instrs.iter();
        let storage = instructions
            .clone()
            .find_map(|instruction| match &**instruction {
                MirInstr::MaterializeLiteral { dest, target, .. } if *target == storage_ty => {
                    Some(*dest)
                }
                _ => None,
            })
            .expect("materialization at the vector storage");
        assert!(instructions.clone().any(|instruction| matches!(
            &**instruction,
            MirInstr::MakeStruct { dest, fields }
                if fields.as_slice() == [storage] && function.reg_types.get(&dest.0) == Some(simd)
        )));
        assert!(
            !instructions
                .clone()
                .any(|instruction| matches!(&**instruction, MirInstr::MakeSimd { .. }))
        );
    };
    converts_at(
        function("ones"),
        &mojito::types::canonical_simd_ty(mojito::ast::Dtype::Int32, 4),
    );
    converts_at(
        function("main"),
        &mojito::types::canonical_simd_ty(mojito::ast::Dtype::Float64, 2),
    );
}

#[test]
fn scalar_literal_construction_calls_the_declared_initializer() {
    // `UInt(7)`, `Float64(2.5)`, and `UInt()` bind `SIMD`'s declared
    // literal and default initializers, as at the pin. The `IntLiteral` and
    // default ones are `@always_inline("builtin")`, so each call folds to
    // the constant it builds, as the pin's parser folds it; the
    // `FloatLiteral` one stays a call.
    let program = linked("def main():\n    print(UInt(7), Float64(2.5), UInt())\n");
    let checked = mojito::check_program(&program).expect("check");
    let mir = mojito::mir::lower_checked_program(&checked);
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    let instructions = main.body.instrs.iter();
    assert!(
        !instructions
            .clone()
            .any(|instruction| matches!(&**instruction, MirInstr::MaterializeLiteral { .. }))
    );
    let callees = instructions
        .clone()
        .filter_map(|instruction| match &**instruction {
            MirInstr::Call { func, .. } if func.0.starts_with("SIMD.__init__") => {
                Some(func.0.as_str())
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(callees, ["SIMD.__init__$ov$FloatLiteral"]);
    let folded = instructions
        .filter_map(|instruction| match &**instruction {
            MirInstr::Const {
                k: mojito::mir::Const::Param(value),
                ..
            } => Some(format!("{value:?}")),
            _ => None,
        })
        .filter(|value| value.contains(": UInt"))
        .collect::<Vec<_>>();
    assert_eq!(
        folded,
        ["ParamExpr(7u : UInt)", "ParamExpr(0u : UInt)"],
        "{main:#?}"
    );
}

#[test]
fn production_tstrings_call_the_bundled_entry_point() {
    // Through the whole-program Compiler, a `t"…"` lowers as the checker's
    // call of `__make_tstring` over its segments and interpolations, the
    // call the pin builds; no eager concatenation chain remains in main.
    let source = "def main():\n    var value: Int = 42\n    print(t\"answer={value}\")\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile the t-string program");
    let mir = compiled.mir().clone();
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    let instrs = main.body.instrs.iter().collect::<Vec<_>>();
    let entry = mojito::lang_items::LangItem::MakeTString.linked();
    assert!(
        instrs.iter().any(|instruction| matches!(
            &***instruction,
            MirInstr::Call { func, .. } if func.0 == entry
        )),
        "expected a call of {entry} in main"
    );
    let string_init = format!("{}.__init__", LangItem::String.linked());
    assert_eq!(
        instrs
            .iter()
            .filter(|instruction| matches!(
                &****instruction,
                MirInstr::Call { func, .. } if func.0.starts_with(&string_init)
            ))
            .count(),
        1,
        "only the literal segment is materialized as an owned String; the Int interpolation stays lazy"
    );
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn lowered_parameter_lists_declare_origin_binders_in_place() {
    // A struct row, its initializer's struct prefix, and a function's list
    // hold every binder the check declares, origins in place after the
    // implicit `_mlir_origin` binder each origin's type leaves unbound, while
    // a call's solved arguments bind the argument view; MIR text writes each
    // origin binder.
    let source = "struct View[mut: Bool, //, o: Origin[mut=mut]]:\n    var p: Pointer[Int, Self.o]\n    def __init__(out self, p: Pointer[Int, Self.o]):\n        self.p = p\n\ndef read[o: ImmOrigin, n: Int](p: Pointer[Int, o]) -> Int:\n    return p[] + n\n\ndef main():\n    var x = 3\n    var v = View(Pointer(to=x))\n    print(v.p[], read[n=1](Pointer(to=x)))\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile origin binders");
    let mir = compiled.mir();
    let names = |decls: &[mojito::ParamDecl]| {
        decls
            .iter()
            .map(|decl| decl.name().to_string())
            .collect::<Vec<_>>()
    };
    let view = mir.declarations.structure("View").expect("View declared");
    assert_eq!(names(&view.param_decls), ["mut", "$_mlir_origin_o", "o"]);
    assert!(view.argument_binders().next().is_none());
    let function = |prefix: &str| {
        mir.declarations
            .functions
            .iter()
            .find(|declaration| declaration.lowered_name.starts_with(prefix))
            .unwrap_or_else(|| panic!("{prefix} declared"))
    };
    assert_eq!(
        names(&function("View.__init__").param_decls),
        ["mut", "$_mlir_origin_o", "o"]
    );
    let read = function("read");
    assert_eq!(names(&read.param_decls), ["$_mlir_origin_o", "o", "n"]);
    assert_eq!(names(&read.argument_view()), ["n"]);
    let text = mojito::mir::text::disassemble(mir).expect("disassemble");
    for owner in ["View", "read"] {
        assert!(
            text.contains(&format!("origin_binder {{ owner: \"{owner}\"")),
            "{owner}'s origin binder is written"
        );
    }
    assert_eq!(compiler.execute(&compiled).unwrap().output, "3 4\n");
}

#[test]
fn lowered_calls_carry_their_callees_whole_parameter_lists() {
    // A method call's parameter declarations are its callee's whole
    // declared list, origin binders in place, and a free call's explicit
    // origin argument is an erased slot named by its origin binder.
    let source = "struct Holder:\n    var x: Int\n    def __init__(out self, x: Int):\n        self.x = x\n    def read[o: ImmOrigin, n: Int](self, p: Pointer[Int, o]) -> Int:\n        return p[] + n + self.x\n\ndef free[o: ImmOrigin, k: Int](p: Pointer[Int, o]) -> Int:\n    return p[] + k\n\ndef main():\n    var v = 5\n    var h = Holder(2)\n    var p = Pointer(to=v)\n    var a = h.read[n=3](p)\n    var b = free[origin_of(v), 4](p)\n    print(a, b)\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile whole-list calls");
    let mir = compiled.mir();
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
    // The method call is the `call` of the method's symbol, which applies
    // its callee's whole declared list.
    let (callee, applied) = main
        .body
        .instrs
        .iter()
        .find_map(|instruction| match &**instruction {
            MirInstr::Call {
                func,
                instantiated_args,
                ..
            } if func.0.starts_with("Holder.read") => Some((&func.0, instantiated_args)),
            _ => None,
        })
        .expect("the method call is lowered");
    let method_decls = &mir
        .declarations
        .function(callee)
        .expect("the method is declared")
        .param_decls;
    let names: Vec<&str> = method_decls.iter().map(mojito::ParamDecl::name).collect();
    assert_eq!(names, ["$_mlir_origin_o", "o", "n"]);
    assert_eq!(applied.len(), method_decls.len());
    let origin_argument = main
        .body
        .instrs
        .iter()
        .find_map(|instruction| match &**instruction {
            MirInstr::Call {
                func,
                param_arg_regs,
                ..
            } if func.0.starts_with("free") => param_arg_regs
                .iter()
                .find(|argument| argument.name.as_deref() == Some("o")),
            _ => None,
        })
        .expect("the free call names its origin argument by its binder");
    assert!(origin_argument.value.is_none());
    assert_eq!(compiler.execute(&compiled).unwrap().output, "10 9\n");
    // A method call applying only its callee's argument view is rejected.
    let mut narrowed = mir.clone();
    let main = &mut narrowed
        .functions
        .iter_mut()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    for instruction in &mut main.body.instrs {
        if let MirInstr::Call {
            func,
            instantiated_args,
            ..
        } = &mut **instruction
            && func.0.starts_with("Holder.read")
        {
            instantiated_args.remove(0);
        }
    }
    let errors = mojito::mir::verify::verify(&narrowed);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("carries 2 of its 3 compile-time arguments")),
        "{errors:?}"
    );
}

#[test]
fn calls_solve_a_value_for_every_declared_parameter() {
    // A call's solved arguments hold a value for every parameter its callee
    // declares: an inferred origin binder's origin, the implicit
    // `_mlir_origin` binder's beside it, and its `mut=` binder's mutability,
    // in place beside the type and value binders.
    let source = "struct Holder:\n    var x: Int\n    def __init__(out self, x: Int):\n        self.x = x\n    def read[o: ImmOrigin, n: Int](self, p: Pointer[Int, o]) -> Int:\n        return p[] + n + self.x\n\ndef flag[mut: Bool, //, o: Origin[mut=mut], k: Int](p: Pointer[Int, o]) -> Int:\n    return p[] + k\n\ndef main():\n    var v = 5\n    var h = Holder(2)\n    var p = Pointer(to=v)\n    print(h.read[n=3](p), flag[k=4](p))\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile calls over origin binders");
    let mir = compiled.mir();
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    let solved = |wanted: &str| {
        main.body
            .instrs
            .iter()
            .find_map(|instruction| match &**instruction {
                MirInstr::Call {
                    func,
                    instantiated_args,
                    ..
                } if func.0.starts_with(wanted)
                    || called_method(instruction).is_some_and(|call| call.method == wanted) =>
                {
                    Some(instantiated_args.clone())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("the call of {wanted} is lowered"))
    };
    let read = solved("read");
    assert!(
        matches!(
            read.as_slice(),
            [
                mojito::types::TyArg::Origin(..),
                mojito::types::TyArg::Origin(..),
                mojito::types::TyArg::Val(_)
            ]
        ),
        "{read:?}"
    );
    let flag = solved("flag");
    assert!(
        matches!(
            flag.as_slice(),
            [
                flag,
                mojito::types::TyArg::Origin(..),
                mojito::types::TyArg::Origin(..),
                mojito::types::TyArg::Val(_),
            ] if flag.as_bool() == Some(true)
        ),
        "{flag:?}"
    );
    assert_eq!(compiler.execute(&compiled).unwrap().output, "10 9\n");
    // A call whose solved arguments bind only the argument view is rejected.
    let mut narrowed = mir.clone();
    let main = &mut narrowed
        .functions
        .iter_mut()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    for instruction in &mut main.body.instrs {
        if let MirInstr::Call {
            func,
            instantiated_args,
            ..
        } = &mut **instruction
            && func.0.starts_with("flag")
        {
            instantiated_args.retain(|argument| {
                !matches!(argument, mojito::types::TyArg::Origin(..))
                    && argument.as_bool().is_none()
            });
        }
    }
    let errors = mojito::mir::verify::verify(&narrowed);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("of its 4 compile-time arguments")),
        "{errors:?}"
    );
}

#[test]
fn construction_records_its_constructed_instance_mutability() {
    // A construction applies the instance it builds as its struct prefix:
    // `Pointer(_mlir_value=h.r)` over `Holder[o: ImmOrigin]`'s reference
    // builds `Pointer[mut=False, Int, o]`, whose `mut=` slot is `False`
    // though the origin's owner is a `var`, while `Pointer(to=x)` builds a
    // mutable one.
    let source = "struct Holder[o: ImmOrigin]:\n    var r: Pointer[Int, Self.o]._mlir_lit_ref\n\n    def __init__(out self, p: Pointer[Int, Self.o]):\n        self.r = __get_mvalue_as_litref(p[])\n\n\ndef main():\n    var x = 7\n    var h = Holder(Pointer(to=x))\n    var p = Pointer(_mlir_value=h.r)\n    print(p[])\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile constructions over origin binders");
    let main = &compiled
        .mir()
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    let mutability = |keyword: &str| {
        main.body
            .instrs
            .iter()
            .find_map(|instruction| match &**instruction {
                MirInstr::Call {
                    func,
                    instantiated_args,
                    ..
                } if func.0.starts_with("Pointer.__init__") && func.0.contains(keyword) => {
                    instantiated_args.first().cloned()
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("the `{keyword}` construction is lowered"))
    };
    assert_eq!(
        mutability("_mlir_value"),
        mojito::types::TyArg::value(mojito::ct::CtValue::Bool(false))
    );
    assert_eq!(
        mutability("$kw$to"),
        mojito::types::TyArg::value(mojito::ct::CtValue::Bool(true))
    );
    assert_eq!(compiler.execute(&compiled).unwrap().output, "7\n");
}

#[test]
fn conversions_and_converted_defaults_record_the_constructed_instance() {
    use mojito::ct::CtValue;
    use mojito::origin::Origin;
    use mojito::types::TyArg;
    // A conversion applies the instance its constructor builds, as an
    // explicit construction does: a literal builds a `StaticString`
    // (`out self: StaticString`), a `String` a view of its place, and a
    // default `sep: StringSpan = " "` passes its checked conversion's
    // application, never the parameter type's unbound `StringSpan[?, _]`.
    let source = "def take(s: StringSpan) -> Int:\n    return s.byte_length()\n\n\ndef join(a: Int, sep: StringSpan = \" \") -> Int:\n    return a + sep.byte_length()\n\n\ndef main():\n    var s = String(\"abc\")\n    print(take(s), take(\"xy\"), join(1))\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile conversions to StringSpan");
    let main = &compiled
        .mir()
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    let applications = |constructor: &str| {
        main.body
            .instrs
            .iter()
            .filter_map(|instruction| match &**instruction {
                MirInstr::Call {
                    func,
                    instantiated_args,
                    ..
                } if func.0 == constructor => Some(instantiated_args.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let literal = |text: &str| {
        vec![
            TyArg::value(CtValue::Bool(false)),
            TyArg::origin(Origin::Static),
            TyArg::origin(Origin::Static),
            TyArg::value(CtValue::KgenString(text.to_string())),
        ]
    };
    let literals = applications("StringSpan.__init__$ov$StringLiteral$V$value$lit");
    assert!(literals.contains(&literal("xy")), "{literals:?}");
    assert!(literals.contains(&literal(" ")), "{literals:?}");
    let views = applications("StringSpan.__init__$ov$String");
    assert!(
        matches!(
            views
                .iter()
                .map(Vec::as_slice)
                .collect::<Vec<_>>()
                .as_slice(),
            [[
                mutable,
                TyArg::Origin(Origin::Place(_), ..),
                TyArg::Origin(Origin::Place(_), ..)
            ]] if mutable.as_bool() == Some(true)
        ),
        "{views:?}"
    );
    assert_eq!(compiler.execute(&compiled).unwrap().output, "3 2 2\n");
}

#[test]
fn receiver_and_origin_rooted_mut_slots_record_the_callers_read() {
    use mojito::ct::CtValue;
    use mojito::types::TyArg;
    // A `ref self` method's construction over its receiver's origin records
    // a read of the method's implicit `self_is_mut`, as upstream's call
    // reads it; a `mut self` or read `self` receiver closes the slot.
    let source = "struct View[view_mut: Bool, //, view_origin: Origin[mut=view_mut]]:\n    var src: Pointer[List[Int], Self.view_origin]\n\n    def __init__(out self, ref[Self.view_origin] xs: List[Int]):\n        self.src = Pointer(to=xs)\n\n    def first(self) -> Int:\n        return self.src[][0]\n\n\nstruct Box:\n    var items: List[Int]\n\n    def __init__(out self):\n        self.items = [7, 8]\n\n    def view(ref self) -> View[origin_of(self.items)]:\n        return View(self.items)\n\n    def view_mut(mut self) -> View[origin_of(self.items)]:\n        return View(self.items)\n\n    def view_read(self) -> View[origin_of(self.items)]:\n        return View(self.items)\n\n\ndef main():\n    var b = Box()\n    print(b.view().first(), b.view_mut().first(), b.view_read().first())\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile receiver-rooted views");
    let mut_slot = |method: &str| {
        let function = &compiled
            .mir()
            .functions
            .iter()
            .find(|(name, _)| name == method)
            .unwrap_or_else(|| panic!("{method} lowered"))
            .1;
        function
            .body
            .instrs
            .iter()
            .find_map(|instruction| match &**instruction {
                MirInstr::Call {
                    func,
                    instantiated_args,
                    ..
                } if func.0 == "View.__init__" => instantiated_args.first().cloned(),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{method} constructs a View"))
    };
    let view = mut_slot("Box.view");
    match view.as_decl_ref() {
        Some(binder) => assert_eq!(&*binder.name, "$self_is_mut"),
        None => panic!("ref self records {view:?}"),
    }
    assert_eq!(mut_slot("Box.view_mut"), TyArg::value(CtValue::Bool(true)));
    assert_eq!(
        mut_slot("Box.view_read"),
        TyArg::value(CtValue::Bool(false))
    );
    assert_eq!(compiler.execute(&compiled).unwrap().output, "7 7 7\n");
}

#[test]
fn ref_receiver_own_origin_binders_record_the_receivers_origin() {
    use mojito::origin::Origin;
    use mojito::types::TyArg;
    // A method's own origin binder that only its `ref[o] self` clause names
    // binds from the receiver, argument 0 of the call's one solve, whether
    // the receiver is a temporary, a dereferenced pointer, or the explicit
    // `S.peek(x)` argument; a free `ref[o]` parameter binds from a temporary
    // argument's materialized slot the same way.
    let source = include_str!("../assets/ok/ref_receiver_own_origin_temporary.mojo");
    let compiler = Compiler::default();
    let compiled = compiler
        .compile_source(source, Path::new("ref_receiver_own_origin_temporary.mojo"))
        .expect("compile own-origin receivers");
    let main = &compiled
        .mir()
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    let applications = main
        .body
        .instrs
        .iter()
        .filter_map(|instruction| match &**instruction {
            MirInstr::Call {
                func,
                instantiated_args,
                ..
            } if ["by", "S.peek", "S.first"].contains(&func.0.as_str()) => {
                Some((func.0.clone(), instantiated_args.clone()))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(applications.len() >= 6, "{applications:?}");
    for (callee, arguments) in &applications {
        let mut origins = arguments
            .iter()
            .filter(|argument| matches!(argument, TyArg::Origin(..)))
            .peekable();
        assert!(
            origins.peek().is_some()
                && origins.all(|argument| matches!(argument, TyArg::Origin(Origin::Place(_), ..))),
            "{callee} records {arguments:?}"
        );
    }
    assert_eq!(
        compiler.execute(&compiled).unwrap().output,
        "2 1 3\n4 5\n6 6\n"
    );
}

#[test]
fn callable_default_over_earlier_binders_records_its_symbol_at_the_call() {
    // An omitted callable default that reads earlier binders holds its value
    // at the call's binding of them, as upstream's call fills the default:
    // `twice[k]` at `k = 5` is `twice[5]`, over a caller's open `j` it is
    // `twice[j + 1]`, and a conditional the call decides is its arm, one it
    // leaves open a `cond` over the caller's binder. No slot is deferred.
    use mojito::CtValue;
    use mojito::types::TyArg;
    let source = "def increment(value: Int) -> Int:\n    return value + 1\n\ndef decrement(value: Int) -> Int:\n    return value - 1\n\ndef twice[n: Int]() -> Int:\n    return n * 2\n\ndef run_earlier[k: Int, f: def() thin -> Int = twice[k]]() -> Int:\n    return f()\n\ndef conditional[enabled: Bool = False, callback: def(Int) thin -> Int = increment if enabled else decrement](value: Int) -> Int:\n    return callback(value)\n\ndef mid[j: Int]() -> Int:\n    return run_earlier[j + 1]()\n\ndef open_choice[e: Bool]() -> Int:\n    return conditional[e](10)\n\ndef main():\n    print(run_earlier[5]())\n    print(mid[3]())\n    print(conditional(10))\n    print(conditional[True](10))\n    print(open_choice[True]() + open_choice[False]())\n";
    let compiler = Compiler::default();
    let compiled = compiler
        .compile_source(source, Path::new("callable_default_earlier.mojo"))
        .expect("compile callable defaults over earlier binders");
    let execution = compiler.execute(&compiled).expect("run callable defaults");
    assert_eq!(execution.output, "10\n8\n9\n11\n20\n");
    let applications = |caller: &str, callee: &str| -> Vec<Vec<TyArg>> {
        compiled
            .mir()
            .functions
            .iter()
            .filter(|(name, _)| name == caller)
            .flat_map(|(_, function)| function.body.instrs.iter())
            .filter_map(|instruction| match &**instruction {
                MirInstr::Call {
                    func,
                    instantiated_args,
                    ..
                } if func.0 == callee => Some(instantiated_args.clone()),
                _ => None,
            })
            .collect()
    };
    let symbol = |argument: &TyArg| match argument.as_value() {
        Some(CtValue::FuncSymbol(symbol)) => Some(symbol.to_string()),
        _ => None,
    };
    let earlier = applications("main", "run_earlier");
    assert_eq!(earlier.len(), 1, "{earlier:?}");
    assert_eq!(symbol(&earlier[0][1]).as_deref(), Some("twice[5]"));
    let forwarded = applications("mid", "run_earlier");
    assert_eq!(forwarded.len(), 1, "{forwarded:?}");
    assert!(
        matches!(forwarded[0][1].as_value(), Some(CtValue::FuncSymbol(symbol))
            if symbol.symbol == "twice"
                && matches!(symbol.arguments.as_slice(), [argument] if argument.as_residual().is_some())),
        "{forwarded:?}"
    );
    let decided = applications("main", "conditional");
    let arms: Vec<_> = decided
        .iter()
        .map(|arguments| symbol(&arguments[1]))
        .collect();
    assert_eq!(
        arms,
        [Some("decrement".to_string()), Some("increment".to_string())]
    );
    let open = applications("open_choice", "conditional");
    assert_eq!(open.len(), 1, "{open:?}");
    assert!(open[0][1].as_residual().is_some(), "{open:?}");
}

#[test]
fn open_conditional_default_specializing_over_caller_binders_records_bind_params() {
    // A conditional callable default the call leaves open, whose arm
    // specializes over the caller's binder (`twice[k]` at `k = j`), is
    // upstream's `POC::Cond` over `b` with that arm `#kgen.bind_params` over
    // `twice`'s symbol, which folds to `twice[3]` once `outer[3, True]` binds
    // `j`. No slot is deferred.
    use mojito::CtValue;
    use mojito::param_expr::{ParamKind, ParamOp};
    use mojito::types::TyArg;
    let source = "def twice[n: Int]() -> Int:\n    return n * 2\n\ndef pick[k: Int, e: Bool, f: def() thin -> Int = twice[k] if e else twice[0]]() -> Int:\n    return f()\n\ndef outer[j: Int, b: Bool]() -> Int:\n    return pick[j, b]()\n\ndef main():\n    print(outer[3, True]() + outer[3, False]())\n";
    let compiler = Compiler::default();
    let compiled = compiler
        .compile_source(source, Path::new("open_conditional_default.mojo"))
        .expect("compile an open conditional callable default");
    let execution = compiler
        .execute(&compiled)
        .expect("run an open conditional callable default");
    assert_eq!(execution.output, "6\n");
    let applications: Vec<Vec<TyArg>> = compiled
        .mir()
        .functions
        .iter()
        .filter(|(name, _)| name == "outer")
        .flat_map(|(_, function)| function.body.instrs.iter())
        .filter_map(|instruction| match &**instruction {
            MirInstr::Call {
                func,
                instantiated_args,
                ..
            } if func.0 == "pick" => Some(instantiated_args.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(applications.len(), 1, "{applications:?}");
    let Some(cond) = applications[0][2].as_residual() else {
        panic!("expected a cond over `b`: {applications:?}");
    };
    let ParamKind::Op {
        op: ParamOp::Cond,
        operands,
    } = cond.kind()
    else {
        panic!("expected a cond over `b`: {cond:?}");
    };
    assert!(
        matches!(operands[1].kind(), ParamKind::BindParams { .. }),
        "{cond:?}"
    );
    assert!(
        matches!(operands[2].kind(), ParamKind::Constant(CtValue::FuncSymbol(symbol)) if symbol.to_string() == "twice[0]"),
        "{cond:?}"
    );
}

#[test]
fn alias_bracket_hole_records_the_inferred_origin() {
    // A call through a `comptime` alias that leaves an origin binder open
    // (`first[_, 6]`) is the call of the aliased function at its whole
    // declared list: the open slot, and the implicit `_mlir_origin` binder
    // ahead of it, holds the origin the call infers from its argument, and
    // each bound slot keeps the bracket's value.
    use mojito::CtValue;
    use mojito::origin::Origin;
    use mojito::types::TyArg;
    fn calls(source: &str, name: &str) -> (Vec<(String, Vec<TyArg>)>, String) {
        let compiler = Compiler::default();
        let compiled = compiler
            .compile_source(source, Path::new(name))
            .expect("compile alias bracket hole");
        let main = &compiled
            .mir()
            .functions
            .iter()
            .find(|(name, _)| name == "main")
            .expect("main lowered")
            .1;
        let calls = main
            .body
            .instrs
            .iter()
            .filter_map(|instruction| match &**instruction {
                MirInstr::Call {
                    func,
                    instantiated_args,
                    ..
                } if func.0 == "first" || func.0 == "pair" => {
                    Some((func.0.to_string(), instantiated_args.clone()))
                }
                _ => None,
            })
            .collect();
        (calls, compiler.execute(&compiled).unwrap().output)
    }
    let (applications, output) = calls(
        include_str!("../assets/ok/function_bracket_unbound_origin_marker.mojo"),
        "function_bracket_unbound_origin_marker.mojo",
    );
    assert_eq!(output, "8\n23\n");
    assert_eq!(applications.len(), 2, "{applications:?}");
    for (callee, arguments) in &applications {
        let bound = match callee.as_str() {
            "first" => vec![6],
            _ => vec![10, 3],
        };
        assert!(
            matches!(
                arguments.as_slice(),
                [
                    TyArg::Origin(Origin::Place(_), ..),
                    TyArg::Origin(Origin::Place(_), ..),
                    ..
                ]
            ),
            "{callee} records {arguments:?}"
        );
        let values = arguments[2..]
            .iter()
            .map(|argument| match argument.as_value() {
                Some(CtValue::Int(value)) => Some(*value),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            values,
            bound.into_iter().map(Some).collect::<Vec<_>>(),
            "{callee} records {arguments:?}"
        );
    }
    let chained = "def first[o: ImmOrigin, n: Int](p: Pointer[Int, o]) -> Int:\n    return p[] + n\n\ncomptime plus_six = first[_, 6]\ncomptime again = plus_six\n\ndef main():\n    var y = 2\n    print(again(Pointer(to=y)))\n";
    let by_ref = "def first[o: ImmOrigin, n: Int](ref[o] x: Int) -> Int:\n    return x + n\n\ncomptime plus_six = first[_, 6]\n\ndef main():\n    var y = 2\n    print(plus_six(y))\n";
    for (source, name) in [(chained, "chain.mojo"), (by_ref, "ref_hole.mojo")] {
        let (applications, output) = calls(source, name);
        assert_eq!(output, "8\n", "{name}");
        assert_eq!(applications.len(), 1, "{name}: {applications:?}");
        assert!(
            matches!(
                applications[0].1.as_slice(),
                [
                    TyArg::Origin(Origin::Place(_), ..),
                    TyArg::Origin(Origin::Place(_), ..),
                    six
                ] if six.as_value() == Some(&CtValue::Int(6))
            ),
            "{name}: {applications:?}"
        );
    }
}

#[test]
fn raw_origin_binder_takes_its_naming_siblings_origin() {
    // An origin binder whose type names a raw sibling as its `_mlir_origin`
    // (an alias-typed `[o: O]`'s implicit `$_mlir_origin_o`, or a spelled
    // `o: Origin[mut=m, _mlir_origin=r]`) records the link, and its call
    // binds the raw binder and the `mut=` binder from the origin it binds
    // `o` to, as upstream infers both from `o`'s type.
    use mojito::origin::{Origin, OriginParamId};
    use mojito::types::{ParamDecl, TyArg};
    let source = include_str!("../assets/ok/origin_alias_binder_mutability.mojo");
    let compiler = Compiler::default();
    let compiled = compiler
        .compile_source(source, Path::new("origin_alias_binder_mutability.mojo"))
        .expect("compile raw origin binders");
    let mir = compiled.mir();
    for callee in ["by_ref", "by_pointer", "spelled"] {
        let decls = &mir
            .declarations
            .function(callee)
            .unwrap_or_else(|| panic!("{callee} declared"))
            .param_decls;
        assert!(
            matches!(
                decls.as_slice(),
                [
                    ParamDecl::Value { .. },
                    ParamDecl::Origin { lit: true, .. },
                    ParamDecl::Origin {
                        lit: false,
                        mlir_origin: Some(OriginParamId(1)),
                        ..
                    },
                ]
            ),
            "{callee} declares {decls:?}"
        );
    }
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    let applications = main
        .body
        .instrs
        .iter()
        .filter_map(|instruction| match &**instruction {
            MirInstr::Call {
                func,
                instantiated_args,
                ..
            } if ["by_ref", "by_pointer", "spelled"].contains(&func.0.as_str()) => {
                Some((func.0.clone(), instantiated_args.clone()))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(applications.len(), 8, "{applications:?}");
    let mutabilities = applications
        .iter()
        .map(|(callee, arguments)| match arguments.as_slice() {
            [mutable, TyArg::Origin(raw, ..), TyArg::Origin(origin, ..)]
                if raw == origin
                    && !matches!(origin, Origin::Unbound)
                    && mutable.as_bool().is_some() =>
            {
                mutable.as_bool() == Some(true)
            }
            _ => panic!("{callee} records {arguments:?}"),
        })
        .collect::<Vec<_>>();
    assert_eq!(
        mutabilities,
        [true, false, true, false, true, false, true, false]
    );
    assert_eq!(
        compiler.execute(&compiled).unwrap().output,
        "True\nFalse\nTrue\nFalse\nTrue\nFalse\nTrue\nFalse\n"
    );
}

#[test]
fn inferred_generic_method_calls_retain_parameter_declarations() {
    let source = "@fieldwise_init\nstruct Counter:\n    var bias: Int\n    def size[T: Copyable & Movable & Deinitable](self, var **options: T) -> Int:\n        return self.bias + len(options)\n\ndef main():\n    var counter = Counter(10)\n    print(counter.size(left=1, right=2))\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile generic method");
    let mir = compiled.mir().clone();
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    // The call selects the generic method its template serves
    // (`Counter.size`), whose whole declared list the call applies.
    let (target, applied) = main
        .body
        .instrs
        .iter()
        .find_map(|instruction| match &**instruction {
            MirInstr::Call {
                func,
                instantiated_args,
                ..
            } if func.0.starts_with("Counter.size") => Some((&func.0, instantiated_args)),
            _ => None,
        })
        .expect("selected generic method call");
    let declaration = mir
        .declarations
        .functions
        .iter()
        .find(|declaration| &declaration.lowered_name == target)
        .expect("selected method declaration");
    assert!(!declaration.param_decls.is_empty());
    assert_eq!(applied.len(), declaration.param_decls.len());
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn collection_and_range_literal_boundaries_are_explicit_in_typed_mir() {
    let program = linked(
        "from std.collections.set import Set\n\ndef main():\n    var xs: List[Int] = [18446744073709551616]\n    var unique: Set[Int] = {18446744073709551616}\n    var table: Dict[Int, Int] = {18446744073709551616: 18446744073709551616}\n    for i in range(18446744073709551616):\n        pass\n",
    );
    let checked = mojito::check_program(&program).expect("check");
    let mir = mojito::mir::lower_checked_program(&checked);
    let main = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1;
    let int_storage = mojito::types::storage_ty(&Ty::int());
    let materializations = main
        .body
        .instrs
        .iter()
        .filter(|instruction| {
            matches!(
                &***instruction,
                MirInstr::MaterializeLiteral { target, .. } if *target == int_storage
            )
        })
        .count();
    assert_eq!(materializations, 5);
}

#[test]
fn comprehension_binders_receive_distinct_mir_slots_from_outer_locals() {
    let program = linked(
        "def main():\n    var x = 100\n    var result = [x for x in range(2) for x in range(x + 1)]\n    print(x, result)\n",
    );
    let checked = mojito::check_program(&program).expect("check");
    let mir = mojito::mir::lower_checked_program(&checked);
    let function = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main function");
    assert!(function.1.var_names.iter().any(|name| name == "x"));
    // Each clause's target is declared by HIR in a scope of its own, so it is
    // a slot apart from the outer `x`.
    let binders = function
        .1
        .var_names
        .iter()
        .filter(|name| name.starts_with("x$shadow"))
        .collect::<Vec<_>>();
    assert_eq!(binders.len(), 2, "{:?}", function.1.var_names);
    assert_ne!(binders[0], binders[1]);
}

#[test]
fn bounded_trait_calls_carry_the_requirement_error_contract_into_mir() {
    let program = parse(
        "trait Fallible:\n    def run(self) raises -> Int: ...\n\ndef invoke[T: Fallible](value: T) raises -> Int:\n    return value.run()\n",
    )
    .expect("parse");
    let checked = mojito::check_program(&program).expect("check");
    let mir = mojito::mir::lower_checked_program(&checked);
    let invoke = &mir
        .functions
        .iter()
        .find(|(name, _)| name == "invoke")
        .expect("invoke function")
        .1;

    assert!(
        nested_instructions(&invoke.body)
            .into_iter()
            .any(|instruction| matches!(
                instruction,
                MirInstr::MethodCall {
                    method,
                    raises: Some(raises),
                    ..
                } if method == "run" && raises.ty.kind().is_error()
            ))
    );
}

#[test]
fn checked_declaration_types_are_keyed_by_source_site_not_type_syntax() {
    let program = parse(
        "def keep_any[T: AnyType](x: T):\n    pass\n\
         def keep_copyable[T: Copyable](x: T):\n    pass\n",
    )
    .expect("parse");
    let checked = mojito::check_program(&program).expect("check");
    let mir = mojito::mir::lower_checked_program(&checked);

    let param_type = |name: &str| {
        mir.declarations
            .functions
            .iter()
            .find(|declaration| declaration.lowered_name.starts_with(name))
            .expect("function declaration")
            .param_types[0]
            .clone()
    };
    assert_type_parameter(&param_type("keep_any"), "T", &["AnyType"]);
    assert_type_parameter(&param_type("keep_copyable"), "T", &["Copyable"]);
}

#[test]
fn default_wrapper_declaration_is_nodebug() {
    let program = parse(
        "trait Tr:\n    def m(self) -> Int:\n        return 7\n\
         struct Inherits(Tr):\n    var v: Int\n\
         struct Spells(Tr):\n    var v: Int\n    def m(self) -> Int:\n        return self.v\n",
    )
    .expect("parse");
    let checked = mojito::check_program(&program).expect("check");
    let mir = mojito::mir::lower_checked_program(&checked);

    // A conformer's own `m` sits in one overload set with the default it
    // suppresses, so its symbol may carry the `$ov$` qualifier.
    let inline = |name: &str| {
        mir.declarations
            .functions
            .iter()
            .find(|declaration| {
                declaration.lowered_name == name
                    || mojito::symbol::is_overload_of(&declaration.lowered_name, name)
            })
            .unwrap_or_else(|| panic!("declaration {name}"))
            .inline
    };
    assert_eq!(
        inline("Inherits.m"),
        mojito::declaration::InlineLevel::NoDebug
    );
    assert_eq!(
        inline("Spells.m"),
        mojito::declaration::InlineLevel::Automatic
    );
    assert_eq!(inline("Tr.m"), mojito::declaration::InlineLevel::Automatic);
}

#[test]
fn trait_default_declaration_takes_its_inline_level() {
    use mojito::declaration::InlineLevel;
    let program = parse(
        "trait Tr:\n    @always_inline\n    def m(self) -> Int:\n        return 7\n\
         \n    @no_inline\n    def n(self) -> Int:\n        return 8\n\
         struct S(Tr):\n    var v: Int\n",
    )
    .expect("parse");
    let checked = mojito::check_program(&program).expect("check");
    let mir = mojito::mir::lower_checked_program(&checked);

    let inline = |name: &str| {
        mir.declarations
            .functions
            .iter()
            .find(|declaration| declaration.lowered_name == name)
            .unwrap_or_else(|| panic!("declaration {name}"))
            .inline
    };
    assert_eq!(inline("Tr.m"), InlineLevel::Always);
    assert_eq!(inline("Tr.n"), InlineLevel::Never);
    assert_eq!(inline("S.m"), InlineLevel::NoDebug);
}

#[test]
fn inline_decorator_level_reaches_declaration() {
    use mojito::declaration::InlineLevel;
    let program = parse(
        "@inline(.always)\ndef a() -> Int:\n    return 1\n\
         @inline(.nodebug)\ndef b() -> Int:\n    return 2\n\
         @inline(InlineLevel.never)\ndef c() -> Int:\n    return 3\n\
         @inline(.automatic)\ndef d() -> Int:\n    return 4\n\
         struct S:\n    @inline(.never)\n    @staticmethod\n    def m() -> Int:\n        return 5\n",
    )
    .expect("parse");
    let checked = mojito::check_program(&program).expect("check");
    let mir = mojito::mir::lower_checked_program(&checked);

    let inline = |name: &str| {
        mir.declarations
            .functions
            .iter()
            .find(|declaration| declaration.lowered_name == name)
            .unwrap_or_else(|| panic!("declaration {name}"))
            .inline
    };
    assert_eq!(inline("a"), InlineLevel::Always);
    assert_eq!(inline("b"), InlineLevel::NoDebug);
    assert_eq!(inline("c"), InlineLevel::Never);
    assert_eq!(inline("d"), InlineLevel::Automatic);
    assert_eq!(inline("S.m"), InlineLevel::Never);
}

/// `ty` is the type parameter spelled `name` with exactly `bounds`. Its
/// identity is its declaration's, which a test cannot spell independently.
fn assert_type_parameter(ty: &Ty, name: &str, bounds: &[&str]) {
    match ty.kind() {
        TyKind::Param {
            binder,
            bounds: found,
            callable_bound: None,
            trait_param: None,
        } => {
            assert_eq!(binder.name.as_ref(), name);
            assert_eq!(found, bounds);
        }
        other => panic!("expected type parameter '{name}', found {other}"),
    }
}

#[test]
fn mir_declarations_carry_generic_free_and_method_keyword_collectors() {
    let program = parse(
        "def collect[T: Copyable & Movable & Deinitable](var **options: T):\n    pass\n\ndef pack[*Ts: Movable](var *args: *Ts):\n    pass\n\nstruct Relay:\n    def collect[T: Copyable & Movable & Deinitable](self, var **options: T):\n        pass\n",
    )
    .expect("parse");
    let checked = mojito::check_program(&program).expect("check");
    let mir = mojito::mir::lower_checked_program(&checked);
    let collector = |name: &str| {
        mir.declarations
            .functions
            .iter()
            .find(|declaration| declaration.lowered_name == name)
            .expect("keyword collector declaration")
    };

    for declaration in [collector("collect"), collector("Relay.collect")] {
        assert_eq!(declaration.call_layout().kw_variadic, Some(0));
        assert_eq!(
            declaration.kw_variadic_convention,
            Some(mojito::ast::ArgConvention::Var)
        );
        assert_type_parameter(
            declaration
                .kw_variadic
                .as_ref()
                .expect("keyword collector element"),
            "T",
            &["Copyable", "Movable", "Deinitable"],
        );
    }
    let pack = collector("pack");
    assert_eq!(pack.variadic_index, Some(0));
    assert_eq!(
        pack.variadic_convention,
        Some(mojito::ast::ArgConvention::Var)
    );

    let collector_body = |name: &str| {
        &mir.functions
            .iter()
            .find(|(candidate, _)| candidate == name)
            .expect("keyword collector body")
            .1
    };
    for name in ["collect", "Relay.collect"] {
        // The collector's storage is keyed by the declaration's own element
        // parameter, whose identity the declaration carries.
        let element = collector(name)
            .kw_variadic
            .as_ref()
            .expect("keyword collector element")
            .clone();
        let body_type = Ty::new(mojito::TyKind::Struct(
            SymbolRef::new("StringDict"),
            vec![mojito::types::TyArg::Ty(element)],
        ));
        let function = collector_body(name);
        let collector_slot = function.n_params - 1;
        assert_eq!(
            mojito::mir::body_slot_ty(&function, collector_slot),
            Some(body_type.clone())
        );
        assert_eq!(
            function.var_tys.get(&(collector_slot as u32)),
            Some(&body_type)
        );
    }
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
}

#[test]
fn compatibility_lowering_propagates_checker_errors() {
    let program = parse("def bad() -> Int:\n    return missing\n").expect("parse");
    assert!(matches!(
        lower_program(&program),
        Err(mojito::TypeError::UndefinedVariable(name)) if name == "missing"
    ));
}

#[test]
fn member_read_lowers_to_a_place_load() {
    // A pure field chain read (`p.a`) lowers to a `LoadPlace` (a place read), so
    // the ownership analysis sees which field is read (field-sensitivity). A
    // member of a temporary keeps the register-based `GetField`.
    let is = instrs(
        "@fieldwise_init\nstruct Foo(Copyable):\n    var a: Int\n    var b: Int\n\ndef mk() -> Foo:\n    return Foo(1, 2)\n\ndef main():\n    var p = mk()\n    print(p.a)\n",
    );
    let place = is.iter().find_map(|i| match i {
        MirInstr::LoadPlace { place, .. } => Some(place),
        _ => None,
    });
    match place {
        Some(MirPlace { proj, .. }) => {
            assert!(
                matches!(proj.as_slice(), [Proj::Field(f)] if f == "a"),
                "got {proj:?}"
            );
        }
        None => panic!("member read should be a LoadPlace, got {is:?}"),
    }
    assert!(
        !is.iter().any(|i| matches!(i, MirInstr::GetField { .. })),
        "a pure field read should not use GetField"
    );
}

#[test]
fn partial_move_lowers_to_a_move_place() {
    // `p.a^` (a pure field chain transfer) lowers to a `MovePlace` over that
    // field, distinct from a whole-variable `UseVar { Move }`.
    let is = instrs(
        "@fieldwise_init\nstruct Bar(Movable):\n    var v: Int\n\n@fieldwise_init\nstruct Foo(Movable):\n    var a: Bar\n    var b: Int\n\ndef main():\n    var p = Foo(Bar(1), 2)\n    var x = p.a^\n    p.a = Bar(5)\n    print(x.v, p.a.v)\n",
    );
    let place = is.iter().find_map(|i| match i {
        MirInstr::MovePlace { place, .. } => Some(place),
        _ => None,
    });
    match place {
        Some(MirPlace { proj, .. }) => {
            assert!(
                matches!(proj.as_slice(), [Proj::Field(f)] if f == "a"),
                "got {proj:?}"
            );
        }
        None => panic!("partial move should be a MovePlace, got {is:?}"),
    }
}

#[test]
fn break_crossing_try_is_a_labeled_break_in_the_try_body() {
    // `break` inside a `try` in a `for` loop stays a `break` naming the
    // loop's label in the try's body region, not a `MirInstr::Unsupported`.
    let src = "def main():\n    for i in range(3):\n        try:\n            break\n        finally:\n            print(i)\n";
    let prog = lower_program(&parse(src).expect("parse")).expect("type error");
    let main = mir_function(&prog, "main");
    let instructions = nested_instructions(&main.body);
    let (label, body) = instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstr::Loop { label, body, .. } => Some((*label, body)),
            _ => None,
        })
        .expect("the for loop");
    assert!(label.is_some(), "{main:#?}");
    // The loop's raising `__next__` call sits in a `try` of its own; the
    // source `try` is the one whose body breaks out of the loop.
    assert!(
        nested_instructions(body)
            .into_iter()
            .filter_map(|instruction| match instruction {
                MirInstr::Try { body, .. } => Some(body),
                _ => None,
            })
            .any(|try_body| matches!(
                try_body.term,
                MirTerm::Break { label: found, .. } if found == label
            )),
        "{main:#?}"
    );
    assert!(
        !instructions
            .iter()
            .any(|instruction| matches!(instruction, MirInstr::Unsupported(_))),
        "a try escape must not be Unsupported"
    );
}

#[test]
fn pointer_construction_calls_its_initializer_with_an_owner_loan() {
    use mojito::check_program;
    // `Pointer(to=x)` is the declared initializer: the call takes `x`'s
    // address handle, the binding loans `x`, and the dereference reads
    // through the pointer's own handle, never a substituted owner place.
    let src = "def main():\n    var x = 1\n    var p = Pointer(to=x)\n    print(p[0])\n";
    let program = parse(src).expect("parse");
    let checked = check_program(&program).expect("check");
    let mir = mojito::mir::lower_checked_program(&checked);
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let instrs: Vec<&MirInstr> = main.body.instructions();
    assert!(
        instrs.iter().any(|instr| matches!(
            instr,
            MirInstr::Call { func, args, .. }
                if func.0.starts_with("Pointer.__init__")
                    && func.0.contains("$kw$to")
                    && args.len() == 1
        )),
        "construction calls the declared `to=` initializer"
    );
    assert!(
        instrs
            .iter()
            .any(|instr| matches!(instr, MirInstr::MakeRef { .. })),
        "the `to=` argument passes a frame/slot handle"
    );
    assert!(
        instrs.iter().any(|instr| matches!(instr,
            MirInstr::EstablishLoans { loans, .. }
                if loans.iter().any(|loan| loan.mutable && loan.interior.is_none())
        )),
        "the pointer binding carries a mutable owner loan"
    );
}

#[test]
fn cast_pointer_deref_reads_through_its_handle() {
    use mojito::check_program;
    // The cast changes only the origin, never the address, so the deref
    // cannot substitute the origin's place `a`: it reads the handle.
    let src = "def main():\n    var a = 1\n    var b = 2\n    var p = Pointer(to=b).unsafe_origin_cast[origin_of(a)]()\n    print(p[])\n";
    let program = parse(src).expect("parse");
    let checked = check_program(&program).expect("check");
    let mir = mojito::mir::lower_checked_program(&checked);
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let instrs: Vec<&MirInstr> = main.body.instructions();
    assert!(
        !instrs.iter().any(|instr| matches!(
            instr,
            MirInstr::LoadPlace { place, .. } if place.through.is_some()
        )),
        "a cast pointer's deref does not substitute its origin's place"
    );
    // `p[]` is `Pointer`'s library accessor over `p`'s value: its handle is
    // what the read goes through, and nothing reads `a` itself.
    let slot = |name: &str| {
        main.var_names
            .iter()
            .position(|slot| slot == name)
            .unwrap_or_else(|| panic!("{name} slot")) as u32
    };
    let (a, p) = (slot("a"), slot("p"));
    let handle = instrs
        .iter()
        .filter_map(|instr| accessor_call(instr, "Pointer.__getitem__"))
        .find(|call| {
            instrs.iter().any(|load| {
                matches!(load, MirInstr::LoadPlace { dest, place } if *dest == call.recv && place.root == p)
            })
        })
        .and_then(|call| {
            instrs.iter().find_map(|bind| match bind {
                MirInstr::DefVar { var, src, .. } if *src == call.dest => Some(*var),
                _ => None,
            })
        })
        .expect("the deref's accessor handle over `p`");
    assert!(
        instrs.iter().any(|instr| matches!(
            instr,
            MirInstr::MakeRef { place, .. } | MirInstr::LoadPlace { place, .. }
                if place.through == Some(handle)
        )),
        "a cast pointer's deref reads through its runtime handle"
    );
    assert!(
        !instrs.iter().any(|instr| matches!(
            instr,
            MirInstr::MakeRef { place, .. } | MirInstr::LoadPlace { place, .. } if place.root == a
        )),
        "the deref reads `a`'s place"
    );
}

#[test]
fn list_element_references_lower_with_interior_generation_metadata() {
    use mojito::{OriginSeg, check_program};

    let src = "def main():\n    var values: List[Int] = [10, 20, 30]\n    ref first = values[0]\n    values.append(4)\n    print(first)\n";
    let program = parse(src).expect("parse");
    let checked = check_program(&program).expect("check");
    let mir = mojito::mir::lower_checked_program(&checked);
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let instrs: Vec<&MirInstr> = main.body.instructions();

    let (establish_index, reference, owner) = instrs
        .iter()
        .enumerate()
        .find_map(|(index, instruction)| match instruction {
            MirInstr::EstablishLoans {
                reference, loans, ..
            } => loans.iter().find_map(|loan| {
                let origin = loan.interior.as_ref()?;
                origin
                    .path
                    .iter()
                    .any(
                        |segment| matches!(segment, OriginSeg::Interior(name) if name.known().map(String::as_str) == Some("element")),
                    )
                    .then_some((index, *reference, origin.root))
            }),
            _ => None,
        })
        .expect("the list subscript establishes an element-interior generation");

    let invalidate_index = instrs
        .iter()
        .enumerate()
        .find_map(|(index, instruction)| match instruction {
            MirInstr::InvalidateInteriors { base, .. } if base.root == owner => Some(index),
            _ => None,
        })
        .expect("append invalidates the list's interior generations");

    let use_index = instrs
        .iter()
        .enumerate()
        .find_map(|(index, instruction)| match instruction {
            // `print`'s pack element is read through a reference to the
            // place, which observes the stale generation as a load would.
            MirInstr::LoadPlace { place, .. } | MirInstr::MakeRef { place, .. }
                if place.through == Some(reference) =>
            {
                Some(index)
            }
            _ => None,
        })
        .expect("the final print reads through the local reference");

    assert!(
        establish_index < invalidate_index && invalidate_index < use_index,
        "the element generation must be established, invalidated by append, then observed by the stale use: {instrs:#?}"
    );
}

#[test]
fn reference_iteration_binding_reestablishes_the_source_loans() {
    // A `BorrowReference` loop binding aliases the borrowed source through the
    // yielded handle. The iterator object carries the source's whole-place
    // loan for the whole loop; a user iterator without `_get_owned_interior`
    // mints no interior loans, so the binding — a reborrow of the iterator
    // object, not a competing borrow — re-establishes nothing of its own
    // (mutably re-establishing the whole-place loan would self-conflict).
    let source =
        include_str!("../assets/ok/pointer_field_reference_yielding_iteration_named_source.mojo");
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile reference-yielding iteration");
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
    let iterator = main
        .var_names
        .iter()
        .position(|name| name.starts_with("$iterobj"))
        .expect("iterator object slot") as u32;
    let binding = main
        .var_names
        .iter()
        .position(|name| name == "x")
        .expect("loop binding slot") as u32;
    let establishes = |reference: u32| {
        main.body.instrs.iter().any(|instruction| {
            matches!(
                &**instruction,
                MirInstr::EstablishLoans { reference: r, loans, .. }
                    if *r == reference && loans.iter().any(|loan| loan.place.root == nums)
            )
        })
    };
    assert!(
        establishes(iterator),
        "the iterator object carries the source's whole-place loan"
    );
    assert!(
        !establishes(binding),
        "the loop binding re-establishes only interior loans, and this source has none"
    );
}

#[test]
fn method_call_temporary_view_argument_anchors_its_source_loan() {
    // A loan-carrying temporary built inline as a METHOD argument anchors in
    // a hidden `$arg_loan_r` slot exactly like a plain call's (this callee
    // has no transfer effects or checker-selected `ref`-argument borrows to
    // carry the loan), and the post-call `KeepAlive` keeps the view's
    // source alive through the call.
    let source = "def main():\n    var a: List[Int] = [1, 2]\n    var b = List[Int]()\n    b.extend(Span(a))\n    print(b[1])\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile method-call temporary view argument");
    let mir = compiled.mir().clone();
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let a = main
        .var_names
        .iter()
        .position(|name| name == "a")
        .expect("a slot") as u32;
    let anchor = main
        .var_names
        .iter()
        .position(|name| name.starts_with("$arg_loan"))
        .expect("hidden argument anchor slot") as u32;
    let instructions = main.body.instrs.iter().collect::<Vec<_>>();
    assert!(
        instructions.iter().any(|instruction| matches!(
            &***instruction,
            MirInstr::EstablishLoans { reference, loans, .. }
                if *reference == anchor && loans.iter().any(|loan| loan.place.root == a)
        )),
        "the anchor slot borrows the temporary view's source"
    );
    let call = instructions
        .iter()
        .position(|instruction| {
            called_method(instruction).is_some_and(|call| call.method == "extend")
        })
        .expect("extend lowers to its method's call");
    let keep_alive = instructions
        .iter()
        .position(
            |instruction| matches!(&***instruction, MirInstr::KeepAlive { var } if *var == anchor),
        )
        .expect("the anchor flushes as a statement-end KeepAlive");
    assert!(keep_alive > call, "the anchor outlives the method call");
}

#[test]
fn memory_only_read_temporary_passes_its_slot_address() {
    // A memory-only temporary at a `read` parameter retains its call-result
    // slot as the operand's place, so the call passes that slot's address,
    // as upstream's `lit.call` takes a `!lit.ref` of the rvalue it
    // materialized; a register-passable one stays a value.
    let source = r#"
@no_inline
def show(s: String) -> Int:
    return s.byte_length()

@no_inline
def bump(x: Int) -> Int:
    return x + 1

@no_inline
def make() -> String:
    return String("abc")

def main():
    print(show(make()))
    print(bump(Int(3)))
"#;
    let (_, main) = checked_main(source);
    let addresses = mojito::mir::operand_addresses(&main, &MirDeclarations::default());
    let first_place = |callee: &str| {
        nested_instructions(&main.body)
            .into_iter()
            .find_map(|instruction| match instruction {
                MirInstr::Call { func, args, .. } if func.0 == callee => {
                    Some(args.first().and_then(|arg| addresses.made(*arg)))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("a call of `{callee}`"))
    };
    let place = first_place("show").expect("`show` retains its operand's storage");
    assert!(
        main.var_names[place.root as usize].starts_with(mojito::mir::CALL_RESULT_SLOT),
        "{place:?}"
    );
    assert!(place.proj.is_empty(), "{place:?}");
    assert!(
        first_place("bump").is_none(),
        "an `Int` temporary stays a value"
    );
}

#[test]
fn callable_bound_callee_is_addressed_ahead_of_its_arguments() {
    // Upstream forms the reference `f.__call__` takes of a callee before it
    // evaluates the arguments. A field and a reference parameter are
    // addressed where they lie, and nothing reads the callee's value.
    let source = r"
struct H[F: def(Int) -> Int](Movable):
    var f: Self.F

    def __init__(out self, var f: Self.F):
        self.f = f^

    def go(self) -> Int:
        return self.f(3)

def by_mut[F: def(Int) -> Int](mut f: F) -> Int:
    return f(3)

def main():
    pass
";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    for (name, field) in [("H.go", Some("f")), ("by_mut", None)] {
        let body = &compiled
            .mir()
            .functions
            .iter()
            .find(|(function, _)| function == name)
            .unwrap_or_else(|| panic!("`{name}` MIR"))
            .1
            .body;
        let instructions = nested_instructions(body);
        let Some(MirInstr::MakeRef { dest, place }) = instructions.first() else {
            panic!("`{name}` addresses its callee first: {instructions:?}");
        };
        assert!(
            match (place.proj.as_slice(), field) {
                ([], None) => true,
                ([Proj::Field(projected)], Some(field)) => projected == field,
                _ => false,
            },
            "`{name}`: {place:?}"
        );
        assert!(
            instructions.iter().any(
                |instruction| matches!(instruction, MirInstr::MethodCall { recv, .. } if recv == dest)
            ),
            "`{name}` calls through that reference"
        );
        assert!(
            !instructions.iter().any(|instruction| matches!(
                instruction,
                MirInstr::LoadPlace { .. } | MirInstr::ReadRef { .. } | MirInstr::GetField { .. }
            )),
            "`{name}` reads no callee value: {instructions:?}"
        );
    }
}

#[test]
fn callable_bound_function_value_passes_its_slot_address() {
    // A `def(...)` bound does not refine `RegisterPassable`, so upstream's
    // `read f: F` is a `!lit.ref`: a function name or nested `def` passed
    // there is materialized in a hidden slot and passed by address, and
    // that immutable address does not rebind the slot, so the callable it
    // holds stays statically known. A concrete function type is
    // register-passable and stays a value.
    let source = r"
def dbl(x: Int) -> Int:
    return x * 2

@no_inline
def apply[F: def(Int) -> Int](f: F) -> Int:
    return f(3)

@no_inline
def apply_val(f: def(x: Int) thin -> Int) -> Int:
    return f(3)

def main():
    print(apply(dbl))
    def g(x: Int) -> Int:
        return x * 3
    print(apply(g))
    print(apply_val(dbl))
";
    let compiled = Compiler::default()
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let main = &compiled
        .mir()
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main MIR")
        .1;
    let addresses = mojito::mir::operand_addresses(main, &compiled.mir().declarations);
    let operands = |callee: &str| {
        nested_instructions(&main.body)
            .into_iter()
            .filter_map(|instruction| match instruction {
                MirInstr::Call { func, args, .. }
                    if func.0 == callee || func.0.starts_with(&format!("{callee}$")) =>
                {
                    args.first().copied()
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let applied = operands("apply");
    assert_eq!(applied.len(), 2, "two calls of `apply`");
    for (operand, target) in applied.into_iter().zip(["dbl", "main$g"]) {
        let place = addresses
            .made(operand)
            .unwrap_or_else(|| panic!("`apply` takes the address of `{target}`'s slot"));
        assert!(
            main.var_names[place.root as usize].starts_with("$mat_r"),
            "{place:?}"
        );
        assert!(place.proj.is_empty(), "{place:?}");
        // The slot holds the callee's inflated type, an empty struct whose
        // parameter names it, so the callable stays statically known.
        let resolved = main
            .var_tys
            .get(&place.root)
            .and_then(mojito::symbol::inflated_callee)
            .unwrap_or_else(|| panic!("the operand resolves to `{target}`"));
        assert!(
            resolved.symbol.as_str().ends_with(target),
            "{resolved:?} is not {target}"
        );
    }
    let by_value = operands("apply_val");
    assert!(
        by_value
            .first()
            .is_some_and(|operand| addresses.made(*operand).is_none()),
        "a concrete function type stays a value"
    );
}

#[test]
fn parameter_value_at_read_slot_passes_its_slot_address() {
    // A recorded parameter value (`dtype`) at a by-address `read` slot is
    // an rvalue materialized in a call-result slot: the call passes that
    // slot's address and the caller destroys it, as upstream's `lit.call`
    // takes the `!lit.ref` of the temporary; nothing forwards the slot's
    // value into the call.
    let source = r"
@no_inline
def h[dtype: DType]() -> Bool:
    return dtype in (DType.float32, DType.float64)

def main():
    print(h[DType.float32]())
";
    let (_, function) = checked_function(source, "h");
    let addresses = mojito::mir::operand_addresses(&function, &MirDeclarations::default());
    let instructions = nested_instructions(&function.body);
    let operand = instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstr::MethodCall { method, args, .. } if method == "__contains__" => {
                args.first().copied()
            }
            MirInstr::Call { func, args, .. } if func.0.ends_with("__contains__") => {
                args.get(1).copied()
            }
            _ => None,
        })
        .expect("a `__contains__` call");
    let place = addresses
        .made(operand)
        .expect("`__contains__` takes its operand's address");
    assert!(
        function.var_names[place.root as usize].starts_with(mojito::mir::CALL_RESULT_SLOT),
        "{place:?}"
    );
    assert!(
        !instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstr::UseVar { var, mode: UseMode::Forward, .. } if *var == place.root
        )),
        "the slot is read, not forwarded"
    );
}

#[test]
fn augmented_setter_conversion_reads_getter_slot() {
    // `c[0] += x` over a value getter and a setter whose `value: Total`
    // converts the getter's `C` result by a `read` constructor: the
    // conversion takes the getter result slot's address and the caller
    // destroys the slot, as upstream's caller destroys the getter's
    // `__call_result_tmp__`; an owned (`var`) setter value still takes it.
    let source = r"
struct C(Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __iadd__(mut self, rhs: Self):
        self.v += rhs.v

struct Total(Copyable):
    var v: Int

    @implicit
    def __init__(out self, c: C):
        self.v = c.v

struct Converting(Movable):
    var first: C
    var last: Int

    def __init__(out self, var first: C):
        self.first = first^
        self.last = 0

    def __getitem__(self, i: Int) -> C:
        return self.first.copy()

    def __setitem__(mut self, i: Int, value: Total):
        self.last = value.v

struct Owned(Movable):
    var first: C

    def __init__(out self, var first: C):
        self.first = first^

    def __getitem__(self, i: Int) -> C:
        return self.first.copy()

    def __setitem__(mut self, i: Int, var value: C):
        self.first = value^

def main():
    var c = Converting(C(40))
    c[0] += C(4)
    print(c.last)
    var o = Owned(C(1))
    o[0] += C(2)
    print(o.first.v)
";
    let (_, main) = checked_main(source);
    let addresses = mojito::mir::operand_addresses(&main, &MirDeclarations::default());
    let place = first_operand_place(&main, &addresses, "Total.__init__")
        .expect("the conversion reads the getter result's slot by address");
    assert!(
        main.var_names[place.root as usize].starts_with(mojito::mir::CALL_RESULT_SLOT),
        "{place:?}"
    );
    let instructions = nested_instructions(&main.body);
    let owned_value = instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstr::MultiSet { value, call, .. }
                if call.target.starts_with("Owned.__setitem__") =>
            {
                Some(*value)
            }
            _ => None,
        })
        .expect("the `Owned` setter");
    assert!(
        addresses.made(owned_value).is_none(),
        "a `var` value is taken"
    );
    assert!(
        instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstr::UseVar { dest, mode: UseMode::Forward, .. } if *dest == owned_value
        )),
        "the `var` setter value forwards the getter result's slot"
    );
    let converted_value = setter_value(&instructions, "Converting.__setitem__");
    let place = addresses
        .made(converted_value)
        .expect("the `read` setter value is its conversion slot's address");
    assert!(
        main.var_names[place.root as usize].starts_with(mojito::mir::CALL_RESULT_SLOT),
        "{place:?}"
    );
}

#[test]
fn subscript_store_converted_value_passes_its_slot_by_address() {
    // `s[0] = k` converting `k` to the memory-only `W` the setter's
    // `read value` takes passes the `ref.make` of the conversion's
    // call-result slot, as upstream's `SubscriptDLValue` store passes the
    // converted temporary's `!lit.ref`; a register-passable converted
    // value (`R` from `Int`) stays a value.
    let source = r"
struct W(Copyable, Movable):
    var x: Int

    @implicit
    def __init__(out self, x: Int):
        self.x = x

struct S:
    var n: Int

    def __init__(out self):
        self.n = 0

    def __getitem__(self, i: Int) -> W:
        return W(self.n)

    def __setitem__(mut self, i: Int, value: W):
        self.n = value.x

struct R(ImplicitlyCopyable, TrivialRegisterPassable):
    var x: Int

    @implicit
    def __init__(out self, x: Int):
        self.x = x

struct F:
    var n: Int

    def __init__(out self):
        self.n = 0

    def __getitem__(self, i: Int) -> R:
        return R(self.n)

    def __setitem__(mut self, i: Int, value: R):
        self.n = value.x

def main():
    var s = S()
    var k: Int = 3
    s[0] = k
    var f = F()
    f[0] = k
    print(s.n, f.n)
";
    let (_, main) = checked_main(source);
    let addresses = mojito::mir::operand_addresses(&main, &MirDeclarations::default());
    let instructions = nested_instructions(&main.body);
    let value = setter_value(&instructions, "S.__setitem__");
    let place = addresses
        .made(value)
        .expect("the converted `W` is passed by address");
    assert!(
        main.var_names[place.root as usize].starts_with(mojito::mir::CALL_RESULT_SLOT),
        "{place:?}"
    );
    assert!(
        !instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstr::UseVar { var, mode: UseMode::Forward, .. } if *var == place.root
        )),
        "the conversion slot is read, not forwarded"
    );
    let scalar = setter_value(&instructions, "F.__setitem__");
    assert!(
        addresses.made(scalar).is_none(),
        "a register-passable converted value is a value"
    );
}

/// The value operand of the first store through the setter `target`
/// names a prefix of.
fn setter_value(instructions: &[&MirInstr], target: &str) -> Reg {
    instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstr::MultiSet { value, call, .. } if call.target.starts_with(target) => {
                Some(*value)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("a store through `{target}`"))
}

/// The place the first call of `callee` in `function` passes its first
/// operand's address of, `None` when that operand is a value.
fn first_operand_place<'f>(
    function: &MirFunction,
    addresses: &'f mojito::mir::OperandAddresses,
    callee: &str,
) -> Option<&'f MirPlace> {
    nested_instructions(&function.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0 == callee => {
                Some(args.first().and_then(|arg| addresses.made(*arg)))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("a call of `{callee}`"))
}

#[test]
fn pointer_pointee_read_passes_its_place_address() {
    // A pointer's pointee at a by-address `read` (`total(h.src[])`,
    // `show(h.data[0])`) passes the reference the pointer's `__getitem__`
    // returns, as upstream's `lit.call` takes the `!lit.ref` the getter
    // yields; a register-passable one stays a value.
    let source = r#"
from std.memory.alloc import unsafe_alloc

struct Holder[o: Origin[mut=False]]:
    var src: Pointer[List[String], Self.o]
    var data: Pointer[String, MutUntrackedOrigin]
    var ints: Pointer[Int, MutUntrackedOrigin]

    def __init__(out self, ref [Self.o] l: List[String]):
        self.src = Pointer(to=l)
        self.data = unsafe_alloc[String](1)
        self.data[0] = String("hey")
        self.ints = unsafe_alloc[Int](1)
        self.ints[0] = 3

@no_inline
def total(l: List[String]) -> Int:
    return len(l)

@no_inline
def show(s: String) -> Int:
    return s.byte_length()

@no_inline
def bump(x: Int) -> Int:
    return x + 1

def use_holder(h: Holder) -> Int:
    return total(h.src[]) + show(h.data[0]) + bump(h.ints[0])

def main():
    var l: List[String] = ["a", "bb"]
    print(use_holder(Holder(l)))
"#;
    let (_, function) = checked_function(source, "use_holder");
    let addresses = mojito::mir::operand_addresses(&function, &MirDeclarations::default());
    for callee in ["total", "show"] {
        let place = first_operand_place(&function, &addresses, callee)
            .unwrap_or_else(|| panic!("`{callee}` passes its pointee's address"));
        assert!(
            place.through.is_some()
                && place
                    .root_ty
                    .as_ref()
                    .is_some_and(|ty| matches!(ty.kind(), TyKind::Ref(_))),
            "{callee}: {place:?}"
        );
    }
    assert!(
        first_operand_place(&function, &addresses, "bump").is_none(),
        "an `Int` pointee stays a value"
    );
}

#[test]
fn pointer_subscript_copy_passes_its_pointee_reference() {
    // A copied pointer subscript (`p[0]` over an unsafe pointer, `p[]` over
    // an origin-bearing one, a local `Pointer(to=a)` included) reads
    // through the reference the declared `Pointer.__getitem__` returns,
    // so the copy takes that reference.
    let source = r#"
struct C(ImplicitlyCopyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy C", copy.v)

def returned(p: Pointer[C, _]) -> C:
    return p[0]

def deref[o: ImmOrigin](p: Pointer[C, o]) -> C:
    return p[]

def placed() -> Int:
    var a = C(1)
    var pa = Pointer(to=a)
    var z = pa[]
    return z.v

def main():
    var a = C(2)
    print(returned(Pointer(to=a)).v, deref(Pointer(to=a)).v, placed())
"#;
    let copied_through_reference = |function: &MirFunction| {
        let instrs = &function.body.instrs;
        let defining = |reg: Reg| {
            instrs.iter().find(|instr| match &***instr {
                MirInstr::ReadRef { dest, .. } | MirInstr::Index { dest, .. } => *dest == reg,
                _ => false,
            })
        };
        instrs.iter().any(|instr| {
            let MirInstr::CopyValue { value, .. } = &**instr else {
                return false;
            };
            let Some(MirInstr::ReadRef { reference, .. }) = defining(*value).map(|op| &op.instr)
            else {
                return false;
            };
            matches!(
                defining(*reference).map(|op| &op.instr),
                Some(MirInstr::Index { call: Some(call), .. })
                    if call.target.starts_with("Pointer.__getitem__")
            ) && matches!(
                function.reg_types.get(&reference.0).map(Ty::kind),
                Some(TyKind::Ref(_))
            )
        })
    };
    for name in ["returned", "deref", "placed"] {
        let (_, function) = checked_function(source, name);
        assert!(
            copied_through_reference(&function),
            "{name}: {:#?}",
            function.body.instrs
        );
    }
}

#[test]
fn reference_result_field_copy_passes_its_place() {
    // A copied field of a returned reference (`first(h).key`), or of a
    // subscript's reference (`xs[0].key`), is a projection of that
    // reference, as upstream's `!lit.ref` field is: the copy reads the
    // field's place, never a `GetField` of the loaded referent.
    let source = r#"
@fieldwise_init
struct Pair(Copyable, Movable):
    var key: String
    var value: Int

@fieldwise_init
struct Holder(Copyable, Movable):
    var pair: Pair

def first(ref h: Holder) -> ref[h.pair] Pair:
    return h.pair

def returned(h: Holder) -> String:
    var k = first(h).key
    return k

def indexed(xs: List[Pair]) -> String:
    var k = xs[0].key
    return k

def main():
    print(returned(Holder(Pair("a", 1))), indexed([Pair("b", 2)]))
"#;
    for name in ["returned", "indexed"] {
        let (_, function) = checked_function(source, name);
        let instrs = &function.body.instrs;
        let copies_field_place = instrs.iter().any(|instr| {
            let MirInstr::CopyValue { value, .. } = &**instr else {
                return false;
            };
            instrs.iter().any(|defining| {
                matches!(&**defining, MirInstr::LoadPlace { dest, place }
                    if dest == value
                        && matches!(place.proj.last(), Some(Proj::Field(field)) if field == "key"))
            })
        });
        assert!(copies_field_place, "{name}: {instrs:#?}");
        assert!(
            !instrs.iter().any(
                |instr| matches!(&**instr, MirInstr::GetField { field, .. } if field == "key")
            ),
            "{name}: {instrs:#?}"
        );
    }
}

#[test]
fn reference_result_at_pack_read_passes_its_handle() {
    // A `ref` getter's result at a by-address pack element
    // (`text.write(digits[0])`, `*args: Ts`) passes the returned reference
    // whatever the referent, as upstream's `lit.call` takes the `!lit.ref`
    // the getter returned; at a by-value `Int` slot it stays a value.
    let source = r"
@no_inline
def bump(x: Int) -> Int:
    return x + 1

def main():
    var digits: List[Int] = [1, 2, 3]
    var text = String()
    text.write(digits[0])
    print(text, bump(digits[1]))
";
    let (_, main) = checked_main(source);
    let is_reference = |reg: &Reg| {
        matches!(
            main.reg_types.get(&reg.0).map(Ty::kind),
            Some(TyKind::Ref(_))
        )
    };
    let operands = |callee: &str| {
        nested_instructions(&main.body)
            .into_iter()
            .find_map(|instruction| match instruction {
                MirInstr::Call { func, args, .. } if func.0.contains(callee) => Some(args.clone()),
                MirInstr::MethodCall { method, args, .. } if method == callee => Some(args.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("a call of `{callee}`"))
    };
    let write = operands("write");
    assert!(write.iter().any(is_reference), "{write:?}");
    let bump = operands("bump");
    assert!(!bump.iter().any(is_reference), "{bump:?}");
}

#[test]
fn copy_of_reference_read_passes_the_reference() {
    // A copy of a value read through a reference (a tuple place's element
    // `ref` accessor under destructuring) and a copy of a slot both call
    // `__copyinit__` with a reference, as upstream's `copy: Self` takes the
    // source's `!lit.ref`.
    let source = r#"
@no_inline
def pair() -> Tuple[String, String]:
    return (String("left"), String("right"))

def main():
    var p = pair()
    var a, b = p
    var c = a
    print(a, b, c)
"#;
    let compiled = Compiler::default()
        .with_pre_elaboration(false)
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let main = &compiled
        .elaborated_mir()
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main MIR")
        .1;
    let copies: Vec<bool> = nested_instructions(&main.body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0.ends_with("__copyinit__") => {
                let source = args.first()?;
                Some(matches!(
                    main.reg_types.get(&source.0).map(Ty::kind),
                    Some(TyKind::Ref(_))
                ))
            }
            _ => None,
        })
        .collect();
    assert!(
        copies.len() >= 2 && copies.iter().all(|reference| *reference),
        "every copy passes a reference: {copies:?}"
    );
}

#[test]
fn spread_call_loads_its_register_passable_read_operand() {
    // `max(x, *ys)` at `T = Int` passes its pack whole at the collector
    // (`spread`); `lower-arg-conventions` still loads the `read x: T`
    // operand an instance makes register-passable, as upstream's pass
    // loads every such argument, so the mandatory inliner splices the
    // `@always_inline` callee and no call of it reaches a backend.
    let source = r#"
def main():
    var n = 4
    print(max(1, 2, 3), min(n, 3, 9))
"#;
    let compiled = Compiler::default()
        .with_pre_elaboration(false)
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let concrete = compiled.concrete_mir().expect("elaborate");
    let main = &concrete
        .program
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main MIR")
        .1;
    let kept: Vec<&str> = nested_instructions(&main.body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call { func, .. }
                if func.0.contains("$math$max$") || func.0.contains("$math$min$") =>
            {
                Some(func.0.as_str())
            }
            _ => None,
        })
        .collect();
    assert!(kept.is_empty(), "calls kept: {kept:?}");
}

#[test]
fn copy_of_loaded_place_passes_the_place() {
    // A copy of a field loaded from a place, in a user `__copyinit__`
    // (`self.s = copy.s`) and at a `var` argument (`own(h.c)`), calls
    // `__copyinit__` with a reference to the place, as upstream's
    // `copy: Self` takes the source's `!lit.ref`.
    let source = r#"
struct C(ImplicitlyCopyable):
    var a: Int

    def __init__(out self, a: Int):
        self.a = a

    def __init__(out self, *, copy: Self):
        self.a = copy.a

@fieldwise_init
struct H(Copyable):
    var c: C
    var s: String

    def __init__(out self, *, copy: Self):
        self.c = copy.c
        self.s = copy.s

def own(var x: C):
    print(x.a)

def main():
    var h = H(C(2), "s")
    own(h.c)
    var g = h.copy()
    print(g.s)
"#;
    let compiled = Compiler::default()
        .with_pre_elaboration(false)
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    for function in ["main", "H.__copyinit__"] {
        let copies = copy_sources_are_references(&compiled, function);
        assert!(
            !copies.is_empty() && copies.iter().all(|reference| *reference),
            "every copy in {function} passes a reference: {copies:?}"
        );
    }
}

#[test]
fn chained_comparison_middle_copy_reads_its_place() {
    // A chained comparison's first middle operand (`k < holder.s < l`) is
    // copied after the first link's call, which may write the place, from
    // its place where the copy runs, as upstream copies it through its
    // `!lit.ref`: the copy initializer takes the place's reference.
    let source = r"
struct S(ImplicitlyCopyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v

    def __lt__(self, o: Self) -> Bool:
        return self.v < o.v

@fieldwise_init
struct H(Movable):
    var s: S

def main():
    var k = S(1)
    var holder = H(S(2))
    var l = S(3)
    print(k < holder.s < l)
";
    let compiled = Compiler::default()
        .with_pre_elaboration(false)
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile");
    let copies = copy_sources_are_references(&compiled, "main");
    assert_eq!(
        copies,
        [true],
        "the middle's copy passes its place's reference"
    );
}

#[test]
fn short_circuit_argument_anchor_dies_in_its_arm() {
    // A temporary an `or`'s right operand makes for a call argument is
    // defined in the `or`'s else region and dies there, as upstream's
    // does: its anchor, the memory-only temporary's call-result slot, is
    // named only inside that region, so it dies at its call there, and no
    // statement-end `KeepAlive` follows the `or`, where the temporary is
    // defined on one path only.
    let source = r#"
def check(p: String, n: Int) -> Bool:
    var separator = String("/")
    if n < 1 or String(p[byte=:1]) != separator:
        return True
    return False

def main():
    print(check(String("/a"), 2))
"#;
    let (_, check) = checked_function(source, "check");
    let anchors: Vec<u32> = nested_instructions(&check.body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::EstablishLoans { reference, .. }
                if check.var_names[*reference as usize]
                    .starts_with(mojito::mir::CALL_RESULT_SLOT) =>
            {
                Some(*reference)
            }
            _ => None,
        })
        .collect();
    assert!(!anchors.is_empty(), "the `or` operand anchors a temporary");
    let uses = |instructions: Vec<&MirInstr>| {
        instructions
            .into_iter()
            .filter(|instruction| match instruction {
                MirInstr::DefVar { var, .. }
                | MirInstr::UseVar { var, .. }
                | MirInstr::KeepAlive { var } => anchors.contains(var),
                MirInstr::EstablishLoans { reference, .. } => anchors.contains(reference),
                MirInstr::LoadPlace { place, .. } => anchors.contains(&place.root),
                _ => false,
            })
            .count()
    };
    let in_arm: usize = nested_instructions(&check.body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::If {
                results, orelse, ..
            } if !results.is_empty() => Some(uses(nested_instructions(orelse))),
            _ => None,
        })
        .sum();
    assert!(in_arm > 0, "each anchor lives in the `or`'s arm");
    assert_eq!(
        uses(nested_instructions(&check.body)),
        in_arm,
        "no use of an anchor follows the `or`"
    );
    assert!(
        !nested_instructions(&check.body).into_iter().any(
            |instruction| matches!(instruction, MirInstr::KeepAlive { var } if anchors.contains(var))
        ),
        "a memory-only anchor dies at its call, not at the statement's end"
    );
}

#[test]
fn parameterized_static_temporary_view_arguments_anchor_their_source_loans() {
    // A loan-carrying temporary built inline as a parameterized-static
    // argument anchors in a hidden `$arg_loan_r` slot for BOTH
    // static-receiver parses — the multi-operand subscript (`Pair[Int,
    // String].sum(...)`) and the single-operand subscript
    // (`Tally[Int].total(...)`) — and each post-call `KeepAlive` keeps
    // the view's source alive through its call.
    let source = include_str!("../assets/ok/span_temp_static_argument.mojo");
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile parameterized-static temporary view arguments");
    let mir = compiled.mir().clone();
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let instructions = main.body.instrs.iter().collect::<Vec<_>>();
    for (list, callee) in [("a", "sum"), ("b", "total")] {
        let list_slot = main
            .var_names
            .iter()
            .position(|name| name == list)
            .unwrap_or_else(|| panic!("{list} slot")) as u32;
        let anchor = instructions
            .iter()
            .find_map(|instruction| match &***instruction {
                MirInstr::EstablishLoans {
                    reference, loans, ..
                } if main.var_names[*reference as usize].starts_with("$arg_loan")
                    && loans.iter().any(|loan| loan.place.root == list_slot) =>
                {
                    Some(*reference)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("an anchor slot borrows the view over `{list}`"));
        let call = instructions
            .iter()
            .position(|instruction| {
                matches!(
                    &***instruction,
                    MirInstr::Call { func, .. } if func.0.contains(callee)
                )
            })
            .unwrap_or_else(|| panic!("{callee} lowers to a static Call"));
        let keep_alive = instructions
            .iter()
            .position(
                |instruction| matches!(&***instruction, MirInstr::KeepAlive { var } if *var == anchor),
            )
            .unwrap_or_else(|| panic!("the `{list}` anchor flushes as a statement-end KeepAlive"));
        assert!(
            keep_alive > call,
            "the `{list}` anchor outlives the {callee} call"
        );
    }
}

#[test]
fn assignment_ends_a_temporary_argument_before_the_store() {
    // A view temporary passed to a call assigned straight back over its
    // source lives in its call-result slot, which dies after the call but
    // before the store into `s`, because upstream destroys the temporary at
    // the call.
    let source =
        "def main():\n    var s = String(\"abc\")\n    s = String(StringSpan(s))\n    print(s)\n";
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, Path::new("mir_test.mojo"))
        .expect("compile assignment over a view temporary");
    let mir = drop_elaborated(&compiled);
    let (_, main) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let s = main
        .var_names
        .iter()
        .position(|name| name == "s")
        .expect("s slot") as u32;
    let instructions = main.body.instrs.iter().collect::<Vec<_>>();
    let view = instructions
        .iter()
        .find_map(|instruction| match &***instruction {
            MirInstr::DefVar { var, src, .. }
                if instructions.iter().any(|call| {
                    matches!(
                        &***call,
                        MirInstr::Call { dest, func, .. }
                            if dest == src && func.0.starts_with("StringSpan.__init__$ov$String")
                    )
                }) =>
            {
                Some(*var)
            }
            _ => None,
        })
        .expect("the view temporary's call-result slot");
    assert!(main.var_names[view as usize].starts_with(mojito::mir::CALL_RESULT_SLOT));
    let call = instructions
        .iter()
        .position(|instruction| {
            matches!(&***instruction, MirInstr::Call { func, .. }
                if func.0.starts_with("__module$std$string$String.__init__$ov$$u2A$Ts"))
        })
        .expect("the String call");
    let ended = instructions
        .iter()
        .position(
            |instruction| matches!(&***instruction, MirInstr::DropVar { var, .. } if *var == view),
        )
        .expect("the view temporary dies");
    let store = instructions
        .iter()
        .rposition(|instruction| match &***instruction {
            MirInstr::DefVar { var, .. } => *var == s,
            MirInstr::Store { place, .. } => place.root == s,
            _ => false,
        })
        .expect("the assignment stores into s");
    assert!(
        call < ended && ended < store,
        "the view temporary dies after the call and before the store into s"
    );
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
            MirInstr::MethodCall {
                method,
                param_arg_regs,
                instantiated_args,
                ..
            } if method == "pick" => Some((param_arg_regs, instantiated_args)),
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    mojito::mir::lower_checked_program(program.checked())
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
        .filter_map(|instruction| match instruction {
            MirInstr::BinOp { resolved, .. } => Some(resolved.as_deref()),
            MirInstr::MethodCall {
                method, resolved, ..
            } if method == "__add__" => Some(resolved.as_deref()),
            _ => None,
        })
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
    // `__neg__(deinit self)` are their dunders' method calls, as the spelled
    // calls are, carrying the receiver convention the check selected.
    let instructions = instrs(
        "struct N(Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __sub__(deinit self, o: Int) -> Int:\n        return self.v - o\n    def __neg__(deinit self) -> Int:\n        return -self.v\n\ndef main():\n    print(N(3) - 1)\n    var n = N(3)\n    print(-(n^))\n",
    );
    let calls = instructions
        .iter()
        .filter_map(|instruction| match instruction {
            MirInstr::MethodCall {
                method,
                receiver_convention,
                ..
            } if method == "__sub__" || method == "__neg__" => {
                Some((method.as_str(), *receiver_convention))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    let deinit = Some(mojito::ast::ArgConvention::Deinit);
    assert_eq!(
        calls,
        [("__sub__", deinit), ("__neg__", deinit)],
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
    let mir = mojito::mir::lower_checked_program(&checked);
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
    let mir = mojito::mir::lower_checked_program(&checked);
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

/// Whether each `__copyinit__` call in `function` of `compiled`'s
/// elaborated MIR passes its source as a reference.
fn copy_sources_are_references(
    compiled: &mojito::compiler::CompiledProgram,
    function: &str,
) -> Vec<bool> {
    let function = &compiled
        .elaborated_mir()
        .functions
        .iter()
        .find(|(name, _)| name == function)
        .unwrap_or_else(|| panic!("{function} MIR"))
        .1;
    nested_instructions(&function.body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0.ends_with("__copyinit__") => {
                let source = args.first()?;
                Some(matches!(
                    function.reg_types.get(&source.0).map(Ty::kind),
                    Some(TyKind::Ref(_))
                ))
            }
            _ => None,
        })
        .collect()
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
            MirInstr::MethodCall {
                method,
                param_decls,
                instantiated_args,
                ..
            } if method == "__iter__" => Some((param_decls, instantiated_args)),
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
