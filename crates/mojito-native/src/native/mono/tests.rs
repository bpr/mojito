#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_mir::mir::MirTerm;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::TyKind;

fn host_target() -> Option<NativeTarget> {
    NativeTarget::host()
}
use mojito_types::types::{ConstraintOperand, GenericConstraint};

fn specialized_main(source: &str) -> SpecializedProgram {
    let compiler = mojito::Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, std::path::Path::new("mono_test.mojo"))
        .expect("compile iterator program");
    specialize(
        compiled.drop_elaborated_mir(),
        &["main".to_string()],
        host_target().as_ref(),
    )
    .expect("specialize iterator program")
}

fn instructions(block: &MirBlock) -> Vec<&MirInstr> {
    let mut result = Vec::new();
    for instruction in &block.instrs {
        if let MirInstr::Try {
            body,
            handlers,
            orelse,
            ..
        } = &**instruction
        {
            result.extend(instructions(body));
            for handler in handlers {
                result.extend(instructions(&handler.block));
            }
            if let Some(blocks) = orelse {
                result.extend(instructions(blocks));
            }
        } else {
            result.push(instruction);
        }
    }
    result
}

/// Every instruction of `block`, each region's own included.
fn nested_instructions(block: &MirBlock) -> Vec<&MirInstr> {
    block
        .instrs
        .iter()
        .map(|op| &op.instr)
        .flat_map(|instruction| {
            std::iter::once(instruction).chain(
                mojito_mir::mir::instruction_regions(instruction)
                    .into_iter()
                    .flat_map(|region| nested_instructions(region)),
            )
        })
        .collect()
}

fn test_binder(name: &str) -> ParamRef {
    ParamRef {
        id: mojito_types::param_expr::ParamId::new(&format!("$test:{name}"), 0),
        name: name.into(),
    }
}

fn function<'a>(program: &'a SpecializedProgram, name: &str) -> &'a MirFunction {
    &program
        .program
        .functions
        .iter()
        .find(|(known, _)| known == name)
        .unwrap_or_else(|| panic!("specialized program lacks `{name}`"))
        .1
}

/// The type of the value the `pop.stack_allocation` `allocation` of
/// `function` holds.
fn allocated_ty(function: &MirFunction, allocation: Reg) -> Option<&Ty> {
    match function.reg_types.get(&allocation.0).map(Ty::kind) {
        Some(TyKind::KgenPointer { element, .. }) => Some(element),
        _ => None,
    }
}

/// The types of the values `function`'s allocations named `name` hold,
/// one per allocation.
fn named_allocations<'f>(function: &'f MirFunction, name: &str) -> Vec<&'f Ty> {
    nested_instructions(&function.body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::StackAllocation {
                dest,
                name: Some(spelled),
                ..
            } if spelled == name => allocated_ty(function, *dest),
            _ => None,
        })
        .collect()
}

/// The type of the storage a `for` loop keeps its iterator in, apart from
/// its iterable: the allocation whose address each `__next__` call
/// receives.
fn iterator_storage(function: &MirFunction) -> &Ty {
    let instructions = nested_instructions(&function.body);
    let receiver = instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call { args, .. } if called_method(instruction, "__next__").is_some() => {
                args.first().copied()
            }
            _ => None,
        })
        .expect("the loop advances through a `__next__` call");
    instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstr::PointerConvert { dest, value } if *dest == receiver => {
                allocated_ty(function, *value)
            }
            _ => None,
        })
        .expect("the loop keeps its iterator in an allocation of its own")
}

/// The target of each `__iter__` method call `block` and their regions
/// hold.
fn iter_targets(block: &MirBlock) -> Vec<&str> {
    nested_instructions(block)
        .into_iter()
        .filter_map(|instruction| called_method(instruction, "__iter__"))
        .collect()
}

/// The callee of `instruction` when it calls the method `method`: the
/// `call` of the method's instance elaboration names a method call as, or
/// a template's resolved method call.
fn called_method<'i>(instruction: &'i MirInstr, method: &str) -> Option<&'i str> {
    let callee = match instruction {
        MirInstr::Call { func, .. } => func.0.as_str(),
        MirInstr::MethodCall {
            resolved: Some(target),
            ..
        } => target.as_str(),
        _ => return None,
    };
    let (_, member) = mojito_symbol::symbol::split_method_symbol(callee)?;
    (member.split('$').next() == Some(method)).then_some(callee)
}

#[test]
fn raising_user_iterator_types_the_split_slot_and_retargets_its_operations() {
    let source = "@fieldwise_init\n\
                  struct RangeIter:\n\
                  \x20   var cur: Int\n\
                  \x20   var stop: Int\n\
                  \n\
                  \x20   def __next__(mut self) raises StopIteration -> Int:\n\
                  \x20       if self.cur >= self.stop:\n\
                  \x20           raise StopIteration()\n\
                  \x20       var v: Int = self.cur\n\
                  \x20       self.cur = self.cur + 1\n\
                  \x20       return v\n\
                  \n\
                  @fieldwise_init\n\
                  struct Countdown:\n\
                  \x20   var n: Int\n\
                  \n\
                  \x20   def __iter__(self) -> RangeIter:\n\
                  \x20       return RangeIter(0, self.n)\n\
                  \n\
                  def main():\n\
                  \x20   var total: Int = 0\n\
                  \x20   for x in Countdown(5):\n\
                  \x20       total = total + x\n\
                  \x20   print(total)\n";
    let specialized = specialized_main(source);
    let main = function(&specialized, "main");
    let iterator = iterator_storage(main);
    assert!(
        matches!(iterator.kind(), TyKind::Struct(name, _) if name == "RangeIter"),
        "the split iterator storage must be typed by its `__iter__`: {iterator}"
    );
    let steps = iter_targets(&main.body);
    assert!(!steps.is_empty(), "the loop calls its `__iter__`");
    for step in steps {
        assert!(
            specialized
                .program
                .functions
                .iter()
                .any(|(name, _)| name == step),
            "`__iter__` `{step}` must name a specialized function"
        );
    }
    let target = nested_instructions(&main.body)
        .into_iter()
        .find_map(|instruction| called_method(instruction, "__next__"))
        .expect("user iteration advances through a raising `__next__`");
    assert!(
        specialized
            .program
            .functions
            .iter()
            .any(|(name, _)| name == target),
        "`{target}` must name a specialized function"
    );
}

#[test]
fn raising_range_iteration_types_the_slot_and_reaches_its_operations() {
    let specialized = specialized_main("def main():\n    for x in range(3):\n        print(x)\n");
    let main = function(&specialized, "main");
    let iterator = iterator_storage(main);
    assert!(
        matches!(iterator.kind(), TyKind::Struct(..)),
        "the range iterator storage must be struct-typed: {iterator}"
    );
    // A `__next__` call the loop's `try` holds names its instance.
    let nested = nested_instructions(&main.body);
    assert!(
        nested
            .iter()
            .any(|instruction| matches!(instruction, MirInstr::Try { .. })),
        "range iteration steps inside a `try`"
    );
    for target in nested
        .iter()
        .filter_map(|instruction| called_method(instruction, "__next__"))
    {
        assert!(
            specialized
                .program
                .functions
                .iter()
                .any(|(name, _)| name == target),
            "`{target}` must name a specialized function"
        );
    }
}

#[test]
fn generic_dispatch_iteration_resolves_a_typed_concrete_iter() {
    let source = include_str!(
        "../../../../../assets/extensions/ok/generic_borrowed_dispatch_overloaded_iter.mojo"
    );
    let specialized = specialized_main(source);
    let first_count = specialized
        .program
        .functions
        .iter()
        .find(|(name, _)| name.starts_with("first_count"))
        .expect("the generic loop body was specialized");
    let iterator = iterator_storage(&first_count.1);
    let steps = iter_targets(&first_count.1.body);
    assert!(
        !steps
            .iter()
            .any(|step| step.starts_with("__trait_dispatch.")),
        "a dispatch `__iter__` must resolve statically post-mono: {steps:?}"
    );
    assert!(
        matches!(iterator.kind(), TyKind::Struct(name, _) if name.starts_with("CountIter")),
        "the dispatched iterator storage must be concretely typed: {iterator}"
    );
}

#[test]
fn parameterized_associated_type_resolves_from_the_conformer_member() {
    let source = "def count[C: Iterable](items: C) -> Int:\n\
                  \x20   var it = items.__iter__()\n    return 1\n\n\
                  def main():\n    var l: List[Int] = [3, 4, 5]\n    print(count(l))\n";
    let specialized = specialized_main(source);
    let count = &specialized
        .program
        .functions
        .iter()
        .find(|(name, _)| name.starts_with("count"))
        .expect("the generic body was specialized")
        .1;
    let [it] = named_allocations(count, "it")[..] else {
        panic!("`it` has one allocation");
    };
    assert!(
        matches!(it.kind(), TyKind::Struct(name, _) if name.contains("_ListIter")),
        "`C.IteratorType[o]` must resolve to the List iterator instance: {it}"
    );
}

#[test]
fn dependent_lambda_calls_specialize_once_per_index_and_element_type() {
    let source = include_str!("../../../../../assets/ok/lambda_generic_comptime.mojo");
    let specialized = specialized_main(source);
    let lambda_instances = specialized
        .program
        .functions
        .iter()
        .filter(|(name, _)| name.contains("$$lambda$") && name.contains("$mono$"))
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>();
    assert!(
        lambda_instances.len() >= 2,
        "explicit and callable-bound lambdas need specialized lifted bodies: {lambda_instances:?}"
    );
    assert!(specialized.program.functions.iter().all(|(_, function)| {
        !instructions(&function.body)
            .iter()
            .any(|instruction| matches!(instruction, MirInstr::CallIndirect { .. }))
    }));
}

#[test]
fn same_spelled_binders_of_two_declarations_bind_apart() {
    let binder = |owner: &str| mojito_types::param_expr::ParamRef {
        id: mojito_types::param_expr::ParamId::new(owner, 0),
        name: "T".into(),
    };
    let parameter = |owner: &str| {
        Ty::new(TyKind::Param {
            binder: binder(owner),
            bounds: vec![],
            callable_bound: None,
            trait_param: None,
        })
    };
    let mut bindings = Bindings::default();
    bind_type(&binder("outer"), &Ty::int(), &mut bindings).unwrap();
    bind_type(&binder("contract"), &Ty::bool(), &mut bindings).unwrap();
    assert_eq!(
        substitute_ty(&parameter("outer"), &bindings).unwrap(),
        Ty::int()
    );
    assert_eq!(
        substitute_ty(&parameter("contract"), &bindings).unwrap(),
        Ty::bool().kind().clone()
    );
    assert!(substitute_ty(&parameter("unbound"), &bindings).is_err());
}

#[test]
fn a_binder_keeps_its_first_binding() {
    // A binder has one source, the call's record; a second binding of the
    // same binder (a struct prefix the receiver restates) is not a second
    // answer to reconcile, and the first stands.
    let mut bindings = Bindings::default();
    bind_type(&test_binder("T"), &Ty::int(), &mut bindings).unwrap();
    bind_type(&test_binder("T"), &Ty::float64(), &mut bindings).unwrap();
    assert_eq!(bindings.types.get(&test_binder("T")), Some(&Ty::int()));
    // A symbolic solution is no binding.
    let parameter = Ty::new(TyKind::Param {
        binder: test_binder("U"),
        bounds: vec![],
        callable_bound: None,
        trait_param: None,
    });
    assert!(bind_type(&test_binder("V"), &parameter, &mut bindings).is_err());
    // A value binder keeps its first value too, unless that was an erased
    // argument, which names no value.
    let mut bindings = Bindings::default();
    let removed = TyArg::value(CtValue::RemovedArg);
    bind_value(&test_binder("n"), &removed, &mut bindings).unwrap();
    bind_value(
        &test_binder("n"),
        &TyArg::value(CtValue::Int(2)),
        &mut bindings,
    )
    .unwrap();
    bind_value(
        &test_binder("n"),
        &TyArg::value(CtValue::Int(3)),
        &mut bindings,
    )
    .unwrap();
    bind_value(&test_binder("n"), &removed, &mut bindings).unwrap();
    assert_eq!(
        bindings
            .values
            .get(&test_binder("n"))
            .and_then(ParamExpr::as_constant),
        Some(&CtValue::Int(2))
    );
}

#[test]
fn a_trait_member_binds_its_self_from_the_receiver_alone() {
    // A trait member's receiver parameter is typed by the trait's `_Self`
    // binder: the receiver's value type is that binder's one argument. A
    // struct method's receiver pattern binds nothing here; its arguments
    // bound the struct's binders.
    let self_binder = test_binder("_Self");
    let pattern = Ty::new(TyKind::Ref(mojito_types::origin::RefTy {
        referent: Ty::new(TyKind::Param {
            binder: self_binder.clone(),
            bounds: vec![],
            callable_bound: None,
            trait_param: None,
        }),
        origin: mojito_types::origin::Origin::Static,
        mutability: mojito_types::origin::Mutability::Mutable,
        address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
    }));
    let mut bindings = Bindings::default();
    super::infer::bind_trait_self(&pattern, &Ty::bool(), &mut bindings).unwrap();
    assert_eq!(bindings.types.get(&self_binder), Some(&Ty::bool()));
    let mut bindings = Bindings::default();
    let list = Ty::new(TyKind::Struct(
        SymbolRef::new("List"),
        vec![TyArg::Ty(Ty::int())],
    ));
    super::infer::bind_trait_self(&list, &list, &mut bindings).unwrap();
    assert!(bindings.types.is_empty());
}

#[test]
fn value_constructor_literal_arguments_bind_against_the_receiver_solution() {
    // The owned_pointer_api shape: the receiver's type arguments solve
    // `T := Int`, then the literal-typed constructor argument must merge
    // rather than conflict ("`Int` and `Int`").
    let source = "struct Box[T: Movable & Deinitable]:\n\
                  \x20   var value: Self.T\n\
                  \n\
                  \x20   def __init__(out self, var value: Self.T):\n\
                  \x20       self.value = value^\n\
                  \n\
                  def main():\n\
                  \x20   var b = Box[Int](41)\n\
                  \x20   print(b.value)\n";
    let specialized = specialized_main(source);
    assert!(
        specialized
            .program
            .functions
            .iter()
            .any(|(name, _)| name == "Box$mono$TInt.__init__"),
        "the constructor instance must materialize under the owner instance: {:?}",
        specialized
            .program
            .functions
            .iter()
            .map(|(name, _)| name)
            .collect::<Vec<_>>()
    );
}

/// An owned collector's specialized pack storage, upstream's owned
/// `VariadicPack`, answers `__len__` with its closed element count.
///
/// `inline-parametric` keeps the template's `__len__` call, whose receiver
/// type names the bound pack, so the concrete program the backends
/// receive, after the post-elaboration pipeline, holds the folded count.
#[test]
fn owned_pack_len_folds_to_its_element_count() {
    let source = "def count[*Ts: Movable](var *args: *Ts) -> Int:\n\
                  \x20   return len(args)\n\
                  \n\
                  def main():\n\
                  \x20   print(count(1, \"a\", True))\n";
    let compiled = mojito::Compiler::default()
        .with_snippet_module_scope()
        .compile_source(source, std::path::Path::new("mono_test.mojo"))
        .expect("compile the pack program");
    let specialized = compiled.concrete_mir().expect("elaborate the pack program");
    let (_, count) = specialized
        .program
        .functions
        .iter()
        .find(|(name, _)| name.starts_with("count$mono"))
        .expect("`count` must be specialized");
    let instrs = nested_instructions(&count.body);
    assert!(
        !instrs
            .iter()
            .any(|instruction| called_method(instruction, "__len__").is_some()),
        "the pack's `__len__` must not stay a method call"
    );
    assert!(
        instrs.iter().any(|instruction| matches!(
            instruction,
            MirInstr::Const {
                k: Const::Int(3),
                ..
            }
        )),
        "the pack's length must be the constant 3"
    );
}

#[test]
fn nominal_len_inlines_the_library_overload_to_a_resolved_dunder_call() {
    let source = "@fieldwise_init\n\
                  struct Measured(Sized):\n\
                  \x20   var n: Int\n\
                  \n\
                  \x20   def __len__(self) -> Int:\n\
                  \x20       return self.n\n\
                  \n\
                  def main():\n\
                  \x20   print(len(Measured(3)))\n";
    let specialized = specialized_main(source);
    let main = function(&specialized, "main");
    let instrs = nested_instructions(&main.body);
    let resolved = instrs
        .iter()
        .find_map(|instruction| called_method(instruction, "__len__"))
        .expect("the `@inline(.always)` library `len` must inline to a resolved `__len__` call");
    assert!(
        specialized
            .program
            .functions
            .iter()
            .any(|(name, _)| name == resolved),
        "the inlined target `{resolved}` must be a specialized function"
    );
    assert!(
        !instrs.iter().any(|instruction| matches!(
            instruction,
            MirInstr::Call { func, .. } if func.0 == "len"
                || func.0.starts_with(&format!("len{}", mojito_symbol::symbol::OV_SEP))
        )),
        "no `len` call may survive the inlining"
    );
}

#[test]
fn colliding_instances_share_only_modulo_pointer_elements() {
    let pointer = |element: Ty| {
        Ty::pointer(
            element,
            mojito_types::origin::Origin::Static,
            &mojito_types::origin::Mutability::Immutable,
            mojito_types::types::AddressSpaceSlot::GENERIC,
        )
    };
    // The `ThinAllocation`/`List` shape: fields differing only behind a
    // pointer are one opaque word and drop inertly — benign to share.
    assert!(fields_equivalent(
        &[("ptr".into(), pointer(Ty::int()))],
        &[("ptr".into(), pointer(Ty::float64()))],
    ));
    // A payload-carrying difference (a struct holding its argument
    // inline) is a genuine layout/lifecycle hazard.
    assert!(!fields_equivalent(
        &[(
            "_storage".into(),
            TyKind::Struct(SymbolRef::new("Inline"), vec![TyArg::Ty(Ty::int())]).into(),
        )],
        &[(
            "_storage".into(),
            TyKind::Struct(
                SymbolRef::new("Inline"),
                vec![TyArg::Ty(
                    TyKind::Struct(SymbolRef::new("Recorder"), Vec::new()).into()
                )],
            )
            .into(),
        )],
    ));
    // An inline `!pop.array` (`Array._array`) compares its elements as a
    // struct argument does: origins erase, element types and sizes stay
    // strict.
    let pop_array = |size: u64, origin: mojito_types::origin::Origin, element: Ty| -> Ty {
        let element = TyKind::Struct(
            SymbolRef::new("Storage"),
            vec![TyArg::Ty(element), TyArg::origin(origin)],
        )
        .into();
        TyKind::PopArray {
            size: mojito_types::types::ArraySize::Known(size),
            element,
        }
        .into()
    };
    assert!(fields_equivalent(
        &[(
            "_array".into(),
            pop_array(1, mojito_types::origin::Origin::Static, Ty::int())
        )],
        &[(
            "_array".into(),
            pop_array(1, mojito_types::origin::Origin::Unbound, Ty::int())
        )],
    ));
    assert!(!fields_equivalent(
        &[(
            "_array".into(),
            pop_array(1, mojito_types::origin::Origin::Static, Ty::int())
        )],
        &[(
            "_array".into(),
            pop_array(1, mojito_types::origin::Origin::Static, Ty::float64())
        )],
    ));
    assert!(!fields_equivalent(
        &[(
            "_array".into(),
            pop_array(1, mojito_types::origin::Origin::Static, Ty::int())
        )],
        &[(
            "_array".into(),
            pop_array(2, mojito_types::origin::Origin::Static, Ty::int())
        )],
    ));
    // Field names and non-pointer types stay strict.
    assert!(!fields_equivalent(
        &[("a".into(), Ty::int())],
        &[("b".into(), Ty::int())],
    ));
    assert!(!fields_equivalent(
        &[("a".into(), Ty::int())],
        &[("a".into(), Ty::float64())],
    ));
}

#[test]
fn substitution_resolves_nested_type_and_value_arguments() {
    let mut bindings = Bindings {
        structs: Rc::new(StructCatalog::generic(&["Buffer"])),
        ..Bindings::default()
    };
    bindings.types.insert(test_binder("T"), Ty::uint());
    bindings.bind_constant(
        mojito_types::param_expr::ParamRef {
            id: mojito_types::param_expr::ParamId::new("Holder", 1),
            name: "n".into(),
        },
        CtValue::Int(4),
    );
    let ty = Ty::new(TyKind::Struct(
        SymbolRef::new("Buffer"),
        vec![
            TyArg::Ty(
                TyKind::Param {
                    binder: mojito_types::param_expr::ParamRef {
                        id: mojito_types::param_expr::ParamId::new("$test:T", 0),
                        name: "T".into(),
                    },
                    bounds: vec![],
                    callable_bound: None,
                    trait_param: None,
                }
                .into(),
            ),
            TyArg::expr(ParamContext::detached().decl_ref(
                mojito_types::param_expr::ParamId::new("Holder", 1),
                "n",
                mojito_types::param_expr::MetaTy::int(),
            )),
        ],
    ));
    let substituted = substitute_ty(&ty, &bindings).unwrap();
    let TyKind::Struct(name, args) = substituted.kind() else {
        panic!()
    };
    assert!(name.contains("$mono$"));
    assert_eq!(
        **args,
        vec![TyArg::Ty(Ty::uint()), TyArg::value(CtValue::Int(4))]
    );
}

#[test]
fn value_binders_sharing_a_spelling_keep_their_own_solutions() {
    let mut bindings = Bindings {
        structs: Rc::new(StructCatalog::generic(&["Grid"])),
        ..Bindings::default()
    };
    let binder = |owner: &str| mojito_types::param_expr::ParamRef {
        id: mojito_types::param_expr::ParamId::new(owner, 0),
        name: "n".into(),
    };
    bindings.bind_constant(binder("Grid"), CtValue::Int(4));
    bindings.bind_constant(binder("Grid.resize"), CtValue::Int(9));
    let reference = |owner: &str| {
        TyArg::expr(ParamContext::detached().decl_ref(
            mojito_types::param_expr::ParamId::new(owner, 0),
            "n",
            mojito_types::param_expr::MetaTy::int(),
        ))
    };
    let ty = Ty::new(TyKind::Struct(
        SymbolRef::new("Grid"),
        vec![reference("Grid.resize"), reference("Grid")],
    ));
    let substituted = substitute_ty(&ty, &bindings).unwrap();
    let TyKind::Struct(_, args) = substituted.kind() else {
        panic!()
    };
    assert_eq!(
        **args,
        vec![TyArg::value(CtValue::Int(9)), TyArg::value(CtValue::Int(4))]
    );
}

#[test]
fn distinct_instantiations_split_into_owner_named_instances() {
    // The `List.grow` shape: `refresh` reaches `set` through the bare
    // in-body `self` receiver, which must carry the owner instance's
    // binding for `T` rather than the shared template spelling.
    let source = "struct Pairing[T: Copyable & Movable & Deinitable]:\n\
                  \x20   var value: Self.T\n\
                  \n\
                  \x20   def __init__(out self, var value: Self.T):\n\
                  \x20       self.value = value^\n\
                  \n\
                  \x20   def get(self) -> Self.T:\n\
                  \x20       return self.value.copy()\n\
                  \n\
                  \x20   def refresh(mut self, var value: Self.T):\n\
                  \x20       self.set(value^)\n\
                  \n\
                  \x20   def set(mut self, var value: Self.T):\n\
                  \x20       self.value = value^\n\
                  \n\
                  def main():\n\
                  \x20   var a = Pairing[Int](1)\n\
                  \x20   var b = Pairing[Bool](True)\n\
                  \x20   a.refresh(3)\n\
                  \x20   b.refresh(False)\n\
                  \x20   print(a.get())\n\
                  \x20   print(b.get())\n";
    let specialized = specialized_main(source);
    // The calls reach the template's methods, each instantiated under its
    // owner, as the constructor is.
    for expected in [
        "Pairing$mono$TInt.refresh",
        "Pairing$mono$TBool.refresh",
        "Pairing$mono$TInt.set",
        "Pairing$mono$TBool.set",
        "Pairing$mono$TInt.__init__",
        "Pairing$mono$TBool.__init__",
    ] {
        assert!(
            specialized
                .program
                .functions
                .iter()
                .any(|(name, _)| name == expected),
            "missing instance `{expected}`: {:?}",
            specialized
                .program
                .functions
                .iter()
                .map(|(name, _)| name)
                .collect::<Vec<_>>()
        );
    }
    let field_ty = |instance: &str| {
        specialized
            .program
            .declarations
            .structs
            .iter()
            .find(|decl| decl.name == instance)
            .unwrap_or_else(|| panic!("missing struct instance `{instance}`"))
            .fields[0]
            .1
            .clone()
    };
    assert_eq!(field_ty("Pairing$mono$TInt"), Ty::int());
    assert_eq!(field_ty("Pairing$mono$TBool"), Ty::bool());
    assert!(
        !specialized
            .program
            .declarations
            .structs
            .iter()
            .any(|decl| decl.name == "Pairing"),
        "the shared template declaration must not survive canonicalization"
    );
}

#[test]
fn binding_solutions_ignore_reference_origins() {
    let referent = Ty::int();
    let first = Ty::new(TyKind::Ref(mojito_types::origin::RefTy {
        referent: referent.clone(),
        origin: mojito_types::origin::Origin::Static,
        mutability: mojito_types::origin::Mutability::Immutable,
        address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
    }));
    let second = Ty::new(TyKind::Ref(mojito_types::origin::RefTy {
        referent,
        origin: mojito_types::origin::Origin::Untracked { mutable: false },
        mutability: mojito_types::origin::Mutability::Immutable,
        address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
    }));
    let mut bindings = Bindings::default();
    bind_type(&test_binder("T"), &first, &mut bindings).unwrap();
    bind_type(&test_binder("T"), &second, &mut bindings).unwrap();
    // The first solution stands; the instance erases its origins at
    // `enqueue`.
    assert_eq!(bindings.types.get(&test_binder("T")), Some(&first));
}

#[test]
fn a_homogeneous_variadic_has_one_instance_for_every_arity() {
    let source = "def total(*values: Int) -> Int:\n\
                  \x20   var acc: Int = 0\n\
                  \x20   for value in values:\n\
                  \x20       acc = acc + value\n\
                  \x20   return acc\n\
                  \n\
                  def count[T: Copyable](*values: T) -> Int:\n\
                  \x20   return len(values)\n\
                  \n\
                  def main():\n\
                  \x20   print(total(), total(7), total(1, 2, 3))\n\
                  \x20   print(count(1), count(1, 2), count(True), count(True, False, True))\n";
    let specialized = specialized_main(source);
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    let instances = |prefix: &str| {
        specialized
            .program
            .functions
            .iter()
            .map(|(name, _)| name.as_str())
            .filter(|name| name.starts_with(prefix))
            .collect::<Vec<_>>()
    };
    let totals = instances("total");
    assert_eq!(
        totals.len(),
        1,
        "one instance takes every arity: {totals:?}"
    );
    let counts = instances("count");
    assert_eq!(counts.len(), 2, "one instance per element type: {counts:?}");
    let total = function(&specialized, totals[0]);
    let collector = named_allocations(total, "values");
    assert!(
        collector.iter().any(|ty| matches!(ty.kind(),
            TyKind::Struct(name, _)
                if mojito_types::types::struct_template(name) == "VariadicList")),
        "the collector stays the run-time `VariadicList`: {collector:?}"
    );
}

#[test]
fn a_reflected_field_name_list_spells_its_collector_by_the_instance() {
    let source = "@fieldwise_init\n\
                  struct Point(ImplicitlyCopyable, Writable):\n\
                  \x20   var x: Int\n\
                  \n\
                  def main():\n\
                  \x20   print(String(Point(6)))\n";
    let compiled = mojito::Compiler::default()
        .with_snippet_module_scope()
        .compile_source(source, std::path::Path::new("mono_test.mojo"))
        .expect("compile the reflecting program");
    let concrete = compiled.concrete_mir().expect("elaborate the program");
    let (name, _) = concrete
        .program
        .functions
        .iter()
        .find(|(name, _)| name.starts_with("Writable.write_to$mono$TPoint"))
        .expect("the reflecting `write_to` instance");
    let template_spelled: Vec<String> = concrete
        .program
        .functions
        .iter()
        .flat_map(|(name, function)| {
            function
                .reg_types
                .values()
                .chain(function.var_tys.values())
                .map(ToString::to_string)
                .filter(|ty| ty.contains("VariadicList["))
                .map(move |ty| format!("{name}: {ty}"))
        })
        .collect();
    assert_eq!(
        template_spelled,
        Vec::<String>::new(),
        "`{name}` builds its field names' `VariadicList` as the instance its \
         initializer's parameter names"
    );
}

#[test]
fn subscript_value_parameters_join_the_accessor_instance_identity() {
    let source = "def main():\n\
                  \x20   var pair: Tuple[Int, Int] = (10, 32)\n\
                  \x20   print(pair[0] + pair[1])\n";
    // The accessor calls as the elaborator receives them, before the
    // pre-elaboration pipeline inlines the `@always_inline` accessor.
    let compiled = mojito::Compiler::default()
        .with_snippet_module_scope()
        .with_pre_elaboration(false)
        .compile_source(source, std::path::Path::new("mono_test.mojo"))
        .expect("compile tuple subscripts");
    let specialized = specialize(
        compiled.drop_elaborated_mir(),
        &["main".to_string()],
        host_target().as_ref(),
    )
    .expect("specialize tuple subscripts");
    let main = function(&specialized, "main");
    // A constant index is `Tuple.__getitem_param__`'s compile-time
    // parameter, so each index names its own accessor instance.
    let targets: std::collections::HashSet<&str> = nested_instructions(&main.body)
        .iter()
        .filter_map(|instruction| match instruction {
            MirInstr::MethodCall {
                resolved: Some(callee),
                ..
            }
            | MirInstr::Call {
                func: mojito_mir::mir::FuncRef(callee),
                ..
            } if callee.contains("__getitem_param__") => Some(callee.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        targets.len() >= 2,
        "distinct constant indexes must dispatch distinct accessor \
         instances: {targets:?} among {:?}",
        nested_instructions(&main.body)
            .iter()
            .filter_map(|instruction| match instruction {
                MirInstr::Call { func, .. } => Some(func.0.as_str()),
                MirInstr::MethodCall { resolved, .. } => resolved.as_deref(),
                _ => None,
            })
            .collect::<Vec<_>>()
    );
}

#[test]
fn specialized_programs_verify_over_erased_contracts() {
    // A capturing closure stored in an instance whose element contract
    // erased its environment, and an indirect call through a callable
    // contract over the owner's binder.
    let sources = [
        "def main():\n\
         \x20   var k = 3\n\
         \x20   var scaled = [lambda (x: Int) {k} -> Int: x * k]\n\
         \x20   print(scaled[0](2))\n",
        "def main():\n\
         \x20   var values: Array[Int, 2] = [1, 2]\n\
         \x20   values^.deinit_with(lambda (var element: Int): print(element))\n",
    ];
    for source in sources {
        let specialized = specialized_main(source);
        assert_eq!(
            mojito_mir::mir::verify::verify(&specialized.program),
            Vec::<String>::new()
        );
    }
}

#[test]
fn concrete_verification_rejects_a_symbolic_instantiated_argument() {
    let source = "def same[T: Copyable](value: T) -> T:\n\
         \x20   return value.copy()\n\
         def forward[T: Copyable](value: T) -> T:\n\
         \x20   return same[T](value)\n\
         def main():\n\
         \x20   print(forward(3))\n";
    let compiler = mojito::Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, std::path::Path::new("mono_test.mojo"))
        .expect("compile generic program");
    let parametric = compiled.drop_elaborated_mir();
    let findings = mojito_mir::mir::verify::verify_concrete(parametric);
    assert!(
        findings
            .iter()
            .any(|finding| finding.contains("instantiated argument keeps symbolic type `T`")),
        "a parametric call instantiates its callee at its binder: {findings:?}"
    );
    let specialized =
        specialize(parametric, &["main".to_string()], host_target().as_ref()).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
}

#[test]
fn concrete_verification_separates_elaborated_from_parametric_mir() {
    let source = "struct Box[T: Copyable & Deinitable]:\n\
         \x20   var value: Self.T\n\
         \x20   def __init__(out self, var value: Self.T):\n\
         \x20       self.value = value^\n\
         \x20   def get(self) -> Self.T:\n\
         \x20       return self.value.copy()\n\
         def main():\n\
         \x20   print(Box(3).get())\n";
    let compiler = mojito::Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, std::path::Path::new("mono_test.mojo"))
        .expect("compile generic program");
    let parametric = compiled.drop_elaborated_mir();
    assert_eq!(
        mojito_mir::mir::verify::verify(parametric),
        Vec::<String>::new()
    );
    let findings = mojito_mir::mir::verify::verify_concrete(parametric);
    assert!(
        findings
            .iter()
            .any(|finding| finding.contains("keeps symbolic type `T`")),
        "a parametric body names its binder: {findings:?}"
    );
    assert!(
        findings
            .iter()
            .any(|finding| finding.contains("keeps compile-time parameter `T`")),
        "a parametric declaration keeps its binder: {findings:?}"
    );
    let specialized =
        specialize(parametric, &["main".to_string()], host_target().as_ref()).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
}

const CONDITIONAL_MEMBERS: &str = "struct NoDefault(Movable):\n\
     \x20   var v: Int\n\
     \n\
     \x20   def __init__(out self, v: Int):\n\
     \x20       self.v = v\n\
     \n\
     struct Slot[T: Movable & Deinitable]:\n\
     \x20   var item: Self.T\n\
     \n\
     \x20   def __init__(out self) where conforms_to(Self.T, Defaultable):\n\
     \x20       self.item = Self.T()\n\
     \n\
     \x20   def __init__(out self, var item: Self.T):\n\
     \x20       self.item = item^\n\
     \n\
     def main():\n\
     \x20   var a = Slot[Int]()\n\
     \x20   print(a.item)\n\
     \x20   var b = Slot[NoDefault](NoDefault(7))\n\
     \x20   print(b.item.v)\n";

/// The nullary `Slot.__init__` overload's symbol.
fn nullary_slot_init() -> String {
    format!("Slot.__init__{}", mojito_symbol::symbol::OV_SEP)
}

/// The bindings of `Slot[argument]` over the compiled `CONDITIONAL_MEMBERS`.
fn slot_bindings(specializer: &Specializer<'_>, argument: Ty) -> Bindings {
    let template = &specializer.structs["Slot"];
    let mut bindings = specializer.base_bindings();
    bind_ty_args(&template.param_decls, &[TyArg::Ty(argument)], &mut bindings).unwrap();
    bindings
}

#[test]
fn discovered_member_its_instance_disproves_is_left_out() {
    let specialized = specialized_main(CONDITIONAL_MEMBERS);
    let nullary = |owner: &str| {
        let name = mojito_symbol::symbol::retarget_method_symbol(&nullary_slot_init(), owner)
            .expect("constructor symbol retargets");
        specialized
            .program
            .functions
            .iter()
            .any(|(known, _)| *known == name)
    };
    let owners: Vec<&str> = specialized
        .program
        .declarations
        .structs
        .iter()
        .map(|declaration| declaration.name.as_str())
        .filter(|name| name.starts_with("Slot$mono"))
        .collect();
    let [with, without] = ["Int", "NoDefault"].map(|argument| {
        *owners
            .iter()
            .find(|owner| owner.contains(argument))
            .unwrap_or_else(|| panic!("no `Slot[{argument}]` in {owners:?}"))
    });
    assert!(nullary(with), "`Slot[Int]` default-constructs");
    assert!(
        !nullary(without),
        "`Slot[NoDefault]` has no nullary constructor"
    );
    assert!(
        specialized
            .program
            .declarations
            .functions
            .iter()
            .all(|declaration| declaration.availability.is_empty()),
        "an instance's clauses are decided"
    );
}

#[test]
fn demanded_member_its_instance_disproves_is_an_error() {
    let compiler = mojito::Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(CONDITIONAL_MEMBERS, std::path::Path::new("mono_test.mojo"))
        .expect("compile conditional members");
    let program = compiled.drop_elaborated_mir();
    let mut specializer = Specializer::new(program, None);
    let available = slot_bindings(&specializer, Ty::int());
    specializer
        .enqueue(&nullary_slot_init(), available, Vec::new())
        .expect("`Int` is `Defaultable`");
    let unavailable = slot_bindings(
        &specializer,
        TyKind::Struct(SymbolRef::new("NoDefault"), Vec::new()).into(),
    );
    let error = specializer
        .enqueue(&nullary_slot_init(), unavailable, Vec::new())
        .unwrap_err();
    assert!(error.construct.contains("unavailable"), "{error}");
}

#[test]
fn available_member_that_does_not_materialize_is_an_error() {
    let compiler = mojito::Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(CONDITIONAL_MEMBERS, std::path::Path::new("mono_test.mojo"))
        .expect("compile conditional members");
    let program = compiled.drop_elaborated_mir();
    let mut specializer = Specializer::new(program, None);
    // The empty tuple is `Defaultable`, and `T()` has no construction for it.
    let bindings = slot_bindings(&specializer, TyKind::Tuple(Vec::new()).into());
    specializer
        .enqueue(&nullary_slot_init(), bindings, Vec::new())
        .expect("the clause holds");
    let error = specializer.run(&[]).unwrap_err();
    assert!(
        error.construct.contains("default-constructing `Tuple[]`"),
        "{error}"
    );
}

const TRIVIAL_AND_VALUE_MEMBERS: &str = "from std.traits import IsTriviallyCopyable\n\
     \n\
     @fieldwise_init\n\
     struct Point(Copyable):\n\
     \x20   var x: Int\n\
     \n\
     struct Tracked(Copyable):\n\
     \x20   var x: Int\n\
     \n\
     \x20   def __init__(out self, x: Int):\n\
     \x20       self.x = x\n\
     \n\
     \x20   def __init__(out self, *, copy: Self):\n\
     \x20       self.x = copy.x\n\
     \n\
     struct Cell[T: Copyable & Deinitable, n: Int]:\n\
     \x20   var item: Self.T\n\
     \n\
     \x20   def __init__(out self, var item: Self.T):\n\
     \x20       self.item = item^\n\
     \n\
     \x20   def bits(self) -> Int where IsTriviallyCopyable[Self.T]:\n\
     \x20       return Self.n\n\
     \n\
     \x20   def wide(self) -> Int where Self.n > 2:\n\
     \x20       return Self.n\n\
     \n\
     \x20   def tight(self) -> Int where Self.n + 1 == 3:\n\
     \x20       return Self.n\n\
     \n\
     def main():\n\
     \x20   var a = Cell[Point, 2](Point(1))\n\
     \x20   print(a.bits(), a.tight())\n\
     \x20   var b = Cell[Tracked, 5](Tracked(2))\n\
     \x20   print(b.wide())\n";

#[test]
fn trivial_value_and_pack_clauses_are_decided() {
    let compiler = mojito::Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(
            TRIVIAL_AND_VALUE_MEMBERS,
            std::path::Path::new("mono_test.mojo"),
        )
        .expect("compile trivial and value members");
    let program = compiled.drop_elaborated_mir();
    let specializer = Specializer::new(program, None);
    let cell = |argument: &str, n: i64| {
        let template = &specializer.structs["Cell"];
        let mut bindings = specializer.base_bindings();
        let arguments = [
            TyArg::Ty(TyKind::Struct(SymbolRef::new(argument), Vec::new()).into()),
            TyArg::value(CtValue::Int(n)),
        ];
        bind_ty_args(&template.param_decls, &arguments, &mut bindings).unwrap();
        bindings
    };
    let proven = |member: &str, bindings: &Bindings| match specializer
        .availability(&specializer.declarations[member], bindings)
    {
        Availability::Proven => true,
        Availability::Disproven(_) => false,
        Availability::Undecided => panic!("`{member}` stays undecided"),
    };
    assert!(
        proven("Cell.bits", &cell("Point", 2)),
        "fields of `Int` copy bitwise"
    );
    assert!(
        !proven("Cell.bits", &cell("Tracked", 2)),
        "a user copy is not trivial"
    );
    assert!(proven("Cell.wide", &cell("Point", 5)));
    assert!(!proven("Cell.wide", &cell("Point", 2)));
    assert!(proven("Cell.tight", &cell("Point", 2)));
    assert!(!proven("Cell.tight", &cell("Point", 5)));

    let pack = test_binder("Ts");
    let mut bindings = specializer.base_bindings();
    bindings.bind_constant(
        pack.clone(),
        CtValue::Tuple(
            [
                Ty::int(),
                TyKind::Struct(SymbolRef::new("Tracked"), Vec::new()).into(),
            ]
            .map(CtValue::Type)
            .to_vec(),
        ),
    );
    // A type parameter bound to a minted instance is the type its template
    // spelling names.
    let boxed = |name: &str, element: Ty| -> Ty {
        TyKind::Struct(SymbolRef::new(name), vec![TyArg::Ty(element)]).into()
    };
    let element = test_binder("T");
    bindings
        .types
        .insert(element.clone(), boxed("Box$mono$TInt", Ty::int()));
    let mut declaration = specializer.declarations["Cell.bits"].clone();
    let mut decide = |clause: GenericConstraint| {
        declaration.availability = vec![clause];
        match specializer.availability(&declaration, &bindings) {
            Availability::Proven => true,
            Availability::Disproven(_) => false,
            Availability::Undecided => panic!("a pack clause stays undecided"),
        }
    };
    let trivially = |all| GenericConstraint::PackPredicate {
        operand: ConstraintOperand::Param(pack.clone()),
        predicate: mojito_types::types::PackPredicateRef::Trivial(
            mojito_types::types::TrivialLifecycle::Copyable,
        ),
        all,
    };
    assert!(decide(trivially(false)), "`Int` copies bitwise");
    assert!(!decide(trivially(true)), "`Tracked` does not");
    assert!(decide(GenericConstraint::PackContains {
        operand: ConstraintOperand::Param(pack.clone()),
        element: ConstraintOperand::Type(Ty::int()),
    }));
    assert!(decide(GenericConstraint::Eq(
        ConstraintOperand::PackLength(Box::new(ConstraintOperand::Param(pack.clone()))),
        ConstraintOperand::Value(CtValue::IntLiteral(2.into())),
    )));
    // The variadic `Tuple` template answers by its elements.
    let tuple = |element: &str| {
        GenericConstraint::Trivial(
            mojito_types::types::TrivialLifecycle::Copyable,
            ConstraintOperand::Type(
                TyKind::Struct(
                    SymbolRef::new("Tuple"),
                    vec![
                        TyArg::Ty(Ty::int()),
                        TyArg::Ty(TyKind::Struct(SymbolRef::new(element), Vec::new()).into()),
                    ],
                )
                .into(),
            ),
        )
    };
    assert!(decide(tuple("Point")));
    assert!(!decide(tuple("Tracked")));
    let element_is = |ty: Ty| {
        GenericConstraint::Eq(
            ConstraintOperand::Param(element.clone()),
            ConstraintOperand::Type(ty),
        )
    };
    assert!(decide(element_is(boxed("Box", Ty::int()))));
    assert!(!decide(element_is(boxed("Box", Ty::bool()))));
}

#[test]
fn a_struct_conformance_is_decided_from_its_declaration_when_asked() {
    let source = "trait Named:\n\
         \x20   def name(self) -> String:\n\
         \x20       ...\n\
         \n\
         trait Titled(Named):\n\
         \x20   def title(self) -> String:\n\
         \x20       ...\n\
         \n\
         @fieldwise_init\n\
         struct Book(Copyable, Movable, Titled):\n\
         \x20   var n: Int\n\
         \n\
         \x20   def name(self) -> String:\n\
         \x20       return \"book\"\n\
         \n\
         \x20   def title(self) -> String:\n\
         \x20       return \"Book\"\n\
         \n\
         def main():\n\
         \x20   var xs: List[Int] = [1]\n\
         \x20   print(len(xs), Book(1).title())\n";
    let compiled = mojito::Compiler::default()
        .with_std_package(true)
        .compile_source(source, std::path::Path::new("mono_test.mojo"))
        .expect("compile conformance program");
    assert!(compiled.imported_package().is_some());
    let program = compiled.drop_elaborated_mir();
    let specializer = Specializer::new(program, None);
    let list = Ty::new(TyKind::Struct(
        SymbolRef::new("List"),
        vec![TyArg::Ty(Ty::int())],
    ));
    let book = Ty::new(TyKind::Struct(SymbolRef::new("Book"), Vec::new()));
    let conforms =
        |ty: &Ty, trait_name: &str| specializer.type_conforms(ty, trait_name, &mut HashSet::new());
    // The package answered no clause ahead of use: `List` decides
    // `Iterable` from its declared conformances.
    // `Iterable` is the bundled `std.iter` module's trait.
    let iterable = "__module$std$iter$Iterable";
    assert!(
        specializer.structs["List"]
            .conformances
            .iter()
            .all(|row| row.trait_name != iterable)
    );
    assert_eq!(conforms(&list, iterable), Some(true));
    assert_eq!(
        conforms(&list, "Absable"),
        Some(false),
        "an operation trait"
    );
    assert_eq!(
        conforms(&list, "Named"),
        Some(false),
        "the importer's trait"
    );
    assert_eq!(conforms(&book, "Named"), Some(true), "through `Titled`");
    assert_eq!(conforms(&book, "Hashable"), Some(false));
    assert_eq!(conforms(&book, "Copyable"), Some(true), "a lifecycle row");
}

#[test]
fn comptime_for_unrolls_one_copy_per_iteration() {
    // The template carries the loop as a `comptime.for` op; each instance
    // replaces it with one copy of the body per index value, the reads of the
    // index folded, and keeps no loop over the index.
    let source = "def total[n: Int]() -> Int:\n\
         \x20   var sum = 0\n\
         \x20   comptime for i in range(n):\n\
         \x20       sum += i\n\
         \x20   return sum\n\
         def main():\n\
         \x20   print(total[3]())\n";
    let compiler = mojito::Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, std::path::Path::new("mono_test.mojo"))
        .expect("compile the loop");
    let comptime_fors = |function: &MirFunction| {
        nested_instructions(&function.body)
            .into_iter()
            .filter(|instruction| matches!(instruction, MirInstr::ComptimeFor { .. }))
            .count()
    };
    let additions = |function: &MirFunction| {
        nested_instructions(&function.body)
            .into_iter()
            .filter(|instruction| {
                matches!(instruction, MirInstr::BinOp { .. })
                    || called_method(instruction, "__iadd__").is_some()
            })
            .count()
    };
    let template = compiled
        .drop_elaborated_mir()
        .functions
        .iter()
        .find(|(name, _)| name == "total")
        .map(|(_, function)| function)
        .expect("the template is emitted");
    assert_eq!(comptime_fors(template), 1);
    assert_eq!(additions(template), 1);
    let specialized = specialize(
        compiled.drop_elaborated_mir(),
        &["main".to_string()],
        host_target().as_ref(),
    )
    .expect("specialize the loop");
    let instance = specialized
        .program
        .functions
        .iter()
        .find(|(name, _)| name.starts_with("total$"))
        .map(|(_, function)| function)
        .expect("the instance is emitted");
    assert_eq!(comptime_fors(instance), 0);
    assert_eq!(additions(instance), 3, "one body copy per iteration");
    assert!(
        instance.body.instrs.iter().all(
            |instruction| !matches!(&**instruction, MirInstr::UseVar { var, .. }
                if instance.var_names.get(*var as usize).is_some_and(|name| name == "i"))
        ),
        "every read of the index folds to its value"
    );
}

#[test]
fn comptime_for_steps_an_iterator_one_copy_per_element() {
    // A loop over a user iterator keeps its `comptime.for` op in the
    // template; each instance steps the iterator through the `paramfor_*`
    // stubs and copies the body once per element.
    let source = "@fieldwise_init\n\
         struct Count(Iterator, Copyable):\n\
         \x20   comptime Element = Int\n\
         \x20   var n: Int\n\
         \x20   def __next__(mut self) raises StopIteration -> Int:\n\
         \x20       if self.n <= 0:\n\
         \x20           raise StopIteration()\n\
         \x20       self.n -= 1\n\
         \x20       return self.n\n\
         \x20   def __iter__(self) -> Self:\n\
         \x20       return self.copy()\n\
         def total[n: Int]() -> Int:\n\
         \x20   var sum = 0\n\
         \x20   comptime for x in Count(n):\n\
         \x20       sum += x\n\
         \x20   return sum\n\
         def main():\n\
         \x20   print(total[3]())\n";
    let compiler = mojito::Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, std::path::Path::new("mono_test.mojo"))
        .expect("compile the loop");
    let iterator_loops = |function: &MirFunction| {
        nested_instructions(&function.body)
            .into_iter()
            .filter(|instruction| matches!(instruction, MirInstr::ComptimeFor { .. }))
            .count()
    };
    let additions = |function: &MirFunction| {
        nested_instructions(&function.body)
            .into_iter()
            .filter(|instruction| {
                matches!(instruction, MirInstr::BinOp { .. })
                    || called_method(instruction, "__iadd__").is_some()
            })
            .count()
    };
    let template = compiled
        .drop_elaborated_mir()
        .functions
        .iter()
        .find(|(name, _)| name == "total")
        .map(|(_, function)| function)
        .expect("the template is emitted");
    assert_eq!(iterator_loops(template), 1);
    let specialized = specialize(
        compiled.drop_elaborated_mir(),
        &["main".to_string()],
        host_target().as_ref(),
    )
    .expect("specialize the loop");
    let instance = specialized
        .program
        .functions
        .iter()
        .find(|(name, _)| name.starts_with("total$"))
        .map(|(_, function)| function)
        .expect("the instance is emitted");
    assert_eq!(iterator_loops(instance), 0);
    assert_eq!(additions(instance), 3, "one body copy per element");
}

#[test]
fn comptime_for_index_typed_local_takes_a_slot_per_copy() {
    // A `var` whose type names the index is one allocation per copy, each
    // at its iteration's type, and the template's leaves the instance —
    // even when the range is empty.
    let source = "def bump[w: Int](mut x: SIMD[DType.int32, w]) -> Int:\n\
         \x20   x += 1\n\
         \x20   return w\n\
         def total[n: Int]() -> Int:\n\
         \x20   var sum = 0\n\
         \x20   comptime for i in range(1, n):\n\
         \x20       var v = SIMD[DType.int32, i](7)\n\
         \x20       sum += bump(v)\n\
         \x20   return sum\n\
         def main():\n\
         \x20   print(total[3]())\n\
         \x20   print(total[1]())\n";
    let compiler = mojito::Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, std::path::Path::new("mono_test.mojo"))
        .expect("compile the loop");
    let template = compiled
        .drop_elaborated_mir()
        .functions
        .iter()
        .find(|(name, _)| name == "total")
        .map(|(_, function)| function)
        .expect("the template is emitted");
    let index = nested_instructions(&template.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::ComptimeFor { binder, .. } => Some(binder.clone()),
            _ => None,
        })
        .expect("the template keeps the loop");
    assert!(
        named_allocations(template, "v")
            .into_iter()
            .any(|ty| mojito_types::types::names_binder(ty, &index)),
        "the template types `v` over the index"
    );
    let specialized = specialize(
        compiled.drop_elaborated_mir(),
        &["main".to_string()],
        host_target().as_ref(),
    )
    .expect("specialize the loop");
    let instance = |suffix: &str| {
        specialized
            .program
            .functions
            .iter()
            .find(|(candidate, _)| candidate.starts_with("total$") && candidate.ends_with(suffix))
            .map(|(_, function)| function)
            .expect("the instance is emitted")
    };
    let copies = |function: &MirFunction| -> Vec<Ty> {
        assert!(
            !nested_instructions(&function.body)
                .into_iter()
                .any(|instruction| matches!(instruction, MirInstr::ComptimeFor { .. })),
            "the loop is unrolled"
        );
        let mut types: Vec<Ty> = named_allocations(function, "v")
            .into_iter()
            .cloned()
            .collect();
        assert!(
            types
                .iter()
                .all(|ty| !mojito_types::types::names_binder(ty, &index)),
            "the template's allocation is retired"
        );
        types.sort_by_key(ToString::to_string);
        types
    };
    let widths: Vec<String> = copies(instance("V3"))
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(widths, ["Int32", "SIMD[DType.int32, 2]"]);
    assert!(copies(instance("V1")).is_empty());
}

#[test]
fn comptime_branch_selection_keeps_the_taken_arm() {
    // The template carries the region as a `comptime.if` op; each instance
    // keeps the taken arm alone, with the destroy drop elaboration placed in
    // it, and the untaken arm is gone.
    let source = "struct Thing(Movable):\n\
         \x20   var s: String\n\
         \x20   def __init__(out self, var s: String):\n\
         \x20       self.s = s^\n\
         \x20   def __del__(deinit self):\n\
         \x20       print(\"del\", self.s)\n\
         def consume(var t: Thing):\n\
         \x20   print(\"consume\", t.s)\n\
         def f[n: Int](flag: Bool):\n\
         \x20   var a = Thing(String(\"a\"))\n\
         \x20   comptime if n > 0:\n\
         \x20       consume(a^)\n\
         \x20   else:\n\
         \x20       print(\"else\")\n\
         \x20   if flag:\n\
         \x20       print(\"flag\")\n\
         def main():\n\
         \x20   f[1](True)\n";
    // No pipeline runs, so the instance holds the elaborator's selection
    // alone, not the library bodies the inliner splices in.
    let compiler = mojito::Compiler::default()
        .with_snippet_module_scope()
        .with_pre_elaboration(false);
    let compiled = compiler
        .compile_source(source, std::path::Path::new("mono_test.mojo"))
        .expect("compile the region");
    let template = compiled
        .drop_elaborated_mir()
        .functions
        .iter()
        .find(|(name, _)| name == "f")
        .map(|(_, function)| function)
        .expect("the template is emitted");
    let comptime_branches = |function: &MirFunction| {
        nested_instructions(&function.body)
            .into_iter()
            .filter(|instruction| matches!(instruction, MirInstr::ComptimeIf { .. }))
            .count()
    };
    let prints_else = |function: &MirFunction| {
        nested_instructions(&function.body)
            .into_iter()
            .any(|instruction| matches!(instruction, MirInstr::Const { k: mojito_mir::mir::Const::Str(text), .. } if text == "else"))
    };
    assert_eq!(comptime_branches(template), 1);
    assert!(prints_else(template));
    let specialized = specialize(
        compiled.drop_elaborated_mir(),
        &["main".to_string()],
        host_target().as_ref(),
    )
    .expect("specialize the region");
    let instance = specialized
        .program
        .functions
        .iter()
        .find(|(name, _)| name.starts_with("f$"))
        .map(|(_, function)| function)
        .expect("the instance is emitted");
    assert_eq!(comptime_branches(instance), 0);
    assert!(!prints_else(instance), "the untaken arm is gone");
    assert_eq!(
        nested_instructions(&instance.body)
            .into_iter()
            .filter(|instruction| matches!(instruction, MirInstr::If { .. }))
            .count(),
        1,
        "only the runtime `if` remains"
    );
}

#[test]
fn defaultable_pack_instance_builds_its_elements() {
    let source = "def build[*Ts: Movable & Defaultable & Writable & Deinitable]() -> Int:\n\
                  \x20   comptime for i in range(len(Ts)):\n\
                  \x20       var value = Ts[i]()\n\
                  \x20       print(value)\n\
                  \x20   return Ts.length\n\
                  \n\
                  def main():\n\
                  \x20   print(build[Int, Bool]())\n";
    let specialized = specialized_main(source);
    let (_, instance) = specialized
        .program
        .functions
        .iter()
        .find(|(name, _)| name.starts_with("build$mono$"))
        .expect("an instance of `build`");
    assert!(
        !instance.var_names.iter().any(|name| name == "*Ts"),
        "a type pack has no frame slot: {:?}",
        instance.var_names
    );
    let body = instructions(&instance.body);
    assert!(
        !body
            .iter()
            .any(|instruction| matches!(instruction, MirInstr::CallParam { recv: None, .. })),
        "each element construction is written as its type's default"
    );
    assert!(
        body.iter().any(|instruction| matches!(
            instruction,
            MirInstr::Const {
                k: Const::Bool(false),
                ..
            }
        )),
        "the `Bool` element constructs as `False`"
    );
}

#[test]
fn dispatched_copy_of_builtin_instance_is_value_copy() {
    let source = "def ident[T: Copyable](x: T) -> T:\n\
                  \x20   var y = x.copy()\n\
                  \x20   return y^\n\
                  \n\
                  def main():\n\
                  \x20   print(ident(3), ident(UInt8(7)), ident(String(\"s\")))\n";
    let specialized = specialized_main(source);
    let instances: Vec<_> = specialized
        .program
        .functions
        .iter()
        .filter(|(name, _)| name.starts_with("ident$mono$"))
        .collect();
    assert_eq!(instances.len(), 3, "one instance per argument type");
    for (name, instance) in instances {
        let body = instructions(&instance.body);
        let copy_call = body
            .iter()
            .find_map(|instruction| called_method(instruction, "copy").map(Some));
        // A `SIMD` (`Int`, `UInt8`) is the declared struct, whose `copy` is
        // its own member, as a `String`'s is.
        let param = &instance.param_types[0];
        let owner = if param.is_simd() {
            Some("SIMD.copy")
        } else {
            matches!(param.kind(), TyKind::Struct(..)).then_some("String.copy")
        };
        if let Some(owner) = owner {
            assert!(
                copy_call.is_some_and(|target| target.is_some_and(|t| t.contains(owner))),
                "{name}: a struct's copy stays its `copy` call"
            );
            continue;
        }
        assert_eq!(copy_call, None, "{name}: no dispatched copy call remains");
        assert!(
            body.iter()
                .any(|instruction| matches!(instruction, MirInstr::CopyValue { .. })),
            "{name}: the copy is a value copy"
        );
        assert!(
            !body
                .iter()
                .any(|instruction| matches!(instruction, MirInstr::DefVar { in_place: true, .. })),
            "{name}: a value copy's binding is not in place"
        );
    }
}

#[test]
fn dispatched_copy_through_reference_binding_is_value_copy() {
    let source = "def firsts[T: Copyable & Deinitable](*values: T) -> List[T]:\n\
                  \x20   var out = List[T]()\n\
                  \x20   for value in values:\n\
                  \x20       out.append(value.copy())\n\
                  \x20   return out^\n\
                  \n\
                  def main():\n\
                  \x20   print(len(firsts(1, 2)), len(firsts(String(\"x\"))))\n";
    let specialized = specialized_main(source);
    let instances: Vec<_> = specialized
        .program
        .functions
        .iter()
        .filter(|(name, _)| name.starts_with("firsts$mono$"))
        .collect();
    assert_eq!(instances.len(), 2, "one instance per element type");
    for (name, instance) in instances {
        // The copy sits in the loop's region.
        let body = nested_instructions(&instance.body);
        let copy_call = body
            .iter()
            .find_map(|instruction| called_method(instruction, "copy").map(Some));
        // An `Int` is the declared `SIMD` struct, whose `copy` is its own
        // member, as a `String`'s is.
        let owner = if name.contains("String") {
            Some("String.copy")
        } else {
            name.contains("TInt").then_some("SIMD.copy")
        };
        if let Some(owner) = owner {
            assert!(
                copy_call.is_some_and(|target| target.is_some_and(|t| t.contains(owner))),
                "{name}: a struct's copy stays its `copy` call"
            );
            continue;
        }
        assert_eq!(copy_call, None, "{name}: no dispatched copy call remains");
        assert!(
            body.iter()
                .any(|instruction| matches!(instruction, MirInstr::CopyValue { .. })),
            "{name}: the copy is a value copy"
        );
        for instruction in &body {
            if let MirInstr::LoadPlace { dest, place } = instruction
                && place.is_whole_root()
            {
                assert!(
                    !matches!(
                        instance.reg_types.get(&dest.0).map(Ty::kind),
                        Some(TyKind::Ref(..))
                    ),
                    "{name}: a whole-root load reads the referent, not the handle"
                );
            }
        }
    }
}

#[test]
fn a_destroy_witness_folds_to_the_instance_destructor_call() {
    let source = "from std.memory.alloc import unsafe_alloc\n\
                  \n\
                  struct Res(Movable, Deinitable):\n\
                  \x20   var id: Int\n\
                  \x20   def __init__(out self, id: Int):\n\
                  \x20       self.id = id\n\
                  \x20   def __deinit__(deinit self):\n\
                  \x20       print(\"deinit\", self.id)\n\
                  \n\
                  @no_inline\n\
                  def kill[T: Movable & Deinitable](var value: T):\n\
                  \x20   var p = unsafe_alloc[T](1)\n\
                  \x20   p.unsafe_write(value^)\n\
                  \x20   p.unsafe_deinit_pointee()\n\
                  \x20   p.unsafe_free()\n\
                  \n\
                  def main():\n\
                  \x20   kill(Res(1))\n\
                  \x20   kill(2)\n";
    let compiled = mojito::Compiler::default()
        .compile_source(source, std::path::Path::new("mono_test.mojo"))
        .expect("compile destroy program");
    let mir = compiled.drop_elaborated_mir();
    let is_destroy = |instruction: &&MirInstr| {
        matches!(instruction, MirInstr::CallParam { callee, .. }
            if mojito_mir::mir::is_destroy_witness(callee))
    };
    let (_, template) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "kill")
        .expect("the `kill` template");
    let template_body = nested_instructions(&template.body);
    assert!(
        template_body.iter().any(is_destroy),
        "the template destroys its `T` pointee through `Deinitable`'s witness"
    );
    assert!(
        !template_body
            .iter()
            .any(|instruction| matches!(instruction, MirInstr::PointerStorageDestroy { .. })),
        "a lowered template holds no storage destroy"
    );
    let specialized =
        specialize(mir, &["main".to_string()], host_target().as_ref()).expect("specialize");
    let instances: Vec<_> = specialized
        .program
        .functions
        .iter()
        .filter(|(name, _)| name.starts_with("kill$mono$"))
        .collect();
    assert_eq!(instances.len(), 2, "one instance per element type");
    let mut called = 0;
    for (name, instance) in instances {
        let body = nested_instructions(&instance.body);
        assert!(
            !body.iter().any(is_destroy)
                && !body.iter().any(|instruction| matches!(
                    instruction,
                    MirInstr::PointerStorageDestroy { .. }
                )),
            "{name}: the instance folds the witness"
        );
        called += body
            .iter()
            .filter(|instruction| {
                matches!(instruction, MirInstr::Call { func, .. } if func.0.contains("__deinit__"))
            })
            .count();
    }
    assert_eq!(called, 1, "only `Res`'s instance calls a destructor");
}

#[test]
fn reflected_field_type_construction_closes_per_unrolled_copy() {
    let source = "struct Zero(Copyable, Defaultable, Writable):\n\
                  \x20   var v: Int\n\
                  \x20   def __init__(out self):\n\
                  \x20       self.v = 0\n\
                  \x20   def write_to(self, mut writer: Some[Writer]):\n\
                  \x20       writer.write(\"Zero\")\n\
                  \n\
                  @fieldwise_init\n\
                  struct Holder(Copyable):\n\
                  \x20   var first: Zero\n\
                  \x20   var second: Float64\n\
                  \n\
                  def describe[T: AnyType]():\n\
                  \x20   comptime types = reflect[T].field_types()\n\
                  \x20   comptime for i in range(reflect[T].field_count()):\n\
                  \x20       comptime if conforms_to(types[i], Defaultable & Deinitable & Writable):\n\
                  \x20           print(types[i]())\n\
                  \n\
                  def main():\n\
                  \x20   describe[Holder]()\n";
    let compiled = mojito::Compiler::default()
        .with_snippet_module_scope()
        .compile_source(source, std::path::Path::new("mono_test.mojo"))
        .expect("compile reflection program");
    let mir = compiled.drop_elaborated_mir();
    let (_, template) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "describe")
        .expect("the `describe` template");
    // The construction sits in the `comptime for` and `comptime if` regions.
    assert!(
        nested_instructions(&template.body)
            .iter()
            .any(|instruction| matches!(instruction, MirInstr::CallParam { recv: None, .. })),
        "the template constructs the reflected field type"
    );
    let specialized =
        specialize(mir, &["main".to_string()], host_target().as_ref()).expect("specialize");
    let (_, instance) = specialized
        .program
        .functions
        .iter()
        .find(|(name, _)| name.starts_with("describe$mono$"))
        .expect("an instance of `describe`");
    let body = instructions(&instance.body);
    assert!(
        !body
            .iter()
            .any(|instruction| matches!(instruction, MirInstr::CallParam { recv: None, .. })),
        "each copy's construction is written as its field type's default"
    );
    assert!(
        body.iter().any(|instruction| matches!(
            instruction,
            MirInstr::Call { func, .. }
                if mojito_symbol::symbol::lifecycle_constructor(&func.0)
                    == Some(("Zero", "__init__"))
        )),
        "the `Zero` field constructs through the `__init__` its `Defaultable` witness names"
    );
    assert!(
        body.iter().any(|instruction| matches!(
            instruction,
            MirInstr::Const {
                k: Const::Float(value),
                ..
            } if *value == 0.0
        )),
        "the `Float64` field constructs as `0.0`"
    );
}

#[test]
fn method_call_spread_passes_the_bound_pack_itself() {
    let pack = Ty::new(TyKind::Tuple(vec![Ty::int(), Ty::bool()]));
    let collector = MirPlace::root(0, Some(pack.clone()));
    let mut call = dunder_method_call(
        Reg(3),
        Reg(1),
        "tagged",
        Some(SymbolRef::new("Sink.tagged")),
        None,
        vec![Reg(2), Reg(0)],
    );
    if let MirInstr::MethodCall { spread, .. } = &mut call {
        *spread = Some(1);
    }
    let mut function = MirFunction {
        body: MirBlock {
            instrs: vec![
                MirInstr::LoadPlace {
                    dest: Reg(0),
                    place: collector,
                }
                .into(),
                call.into(),
            ],
            term: MirTerm::Return(None),
        },
        n_regs: 4,
        n_vars: 1,
        var_names: vec!["a".into()],
        n_params: 1,
        param_types: vec![pack.clone()],
        owned_params: vec![false],
        deinit_params: vec![false],
        ref_params: vec![false],
        returns_reference: false,
        ref_bindings: std::collections::BTreeSet::new(),
        var_tys: HashMap::from([(0, pack.clone())]),
        ret_ty: Some(Ty::none()),
        raises: false,
        error_ty: None,
        error_slot: None,
        entry_regs: Vec::new(),
        spans: mojito_mir::mir::SpanTable::default(),
        reg_types: HashMap::from([(0, pack), (2, Ty::int())]),
        removed_params: Vec::new(),
        callee_removed_params: Vec::new(),
        callee_removed_args: Vec::new(),
        removed_args: Vec::new(),
        lowered_calls: Vec::new(),
        fresh_splices: Vec::new(),
    };
    let before = format!("{:?}", function.body.instrs);
    expand_pack_spreads("fwd", &mut function).expect("check the method-call spread");
    assert_eq!(
        format!("{:?}", function.body.instrs),
        before,
        "the call passes the caller's pack, read whole, at its spread position"
    );
}

#[test]
fn llvm_intrinsic_spread_passes_the_moved_pack_elements() {
    let int32 = mojito_types::types::canonical_simd_ty(mojito_ast::ast::Dtype::Int32, 1);

    let pack = Ty::new(TyKind::Tuple(vec![int32.clone(), Ty::bool()]));
    let mut function = MirFunction {
        body: MirBlock {
            instrs: vec![
                MirInstr::UseVar {
                    dest: Reg(0),
                    var: 0,
                    mode: mojito_mir::mir::UseMode::Move,
                    constructor: None,
                }
                .into(),
                MirInstr::CallLlvmIntrinsic {
                    dest: Some(Reg(1)),
                    intrinsic: Const::Value(CtValue::KgenString("llvm.ctlz".into())),
                    has_side_effect: Const::Value(CtValue::Bool(false)),
                    args: vec![Reg(0)],
                    spread: Some(0),
                }
                .into(),
                MirInstr::Drop {
                    reg: Reg(0),
                    destructor: None,
                }
                .into(),
            ],
            term: MirTerm::Return(Some(Reg(1))),
        },
        n_regs: 2,
        n_vars: 1,
        var_names: vec!["loaded_pack".into()],
        n_params: 0,
        param_types: Vec::new(),
        owned_params: Vec::new(),
        deinit_params: Vec::new(),
        ref_params: Vec::new(),
        returns_reference: false,
        ref_bindings: std::collections::BTreeSet::new(),
        var_tys: HashMap::from([(0, pack.clone())]),
        ret_ty: Some(int32.clone()),
        raises: false,
        error_ty: None,
        error_slot: None,
        entry_regs: Vec::new(),
        spans: mojito_mir::mir::SpanTable::default(),
        reg_types: HashMap::from([(0, pack), (1, int32)]),
        removed_params: Vec::new(),
        callee_removed_params: Vec::new(),
        callee_removed_args: Vec::new(),
        removed_args: Vec::new(),
        lowered_calls: Vec::new(),
        fresh_splices: Vec::new(),
    };
    expand_pack_spreads("llvm_intrinsic", &mut function).expect("expand the intrinsic's spread");
    let instrs = function.body.instructions();
    assert!(
        matches!(
            instrs.as_slice(),
            [
                MirInstr::MovePlace { dest: first, .. },
                MirInstr::MovePlace { dest: second, .. },
                MirInstr::CallLlvmIntrinsic { args, spread: None, .. },
                MirInstr::Drop { reg: drop_first, .. },
                MirInstr::Drop { reg: drop_second, .. },
            ] if *args == vec![*first, *second]
                && *drop_first == *first
                && *drop_second == *second
        ),
        "the call passes the moved pack's elements, which it then drops: {instrs:?}"
    );
    assert!(
        !function.reg_types.contains_key(&0),
        "the pack's read is gone"
    );
}

#[test]
fn spread_of_an_unbound_pack_is_the_instance_boundary() {
    let pack = Ty::new(TyKind::VariadicPack(Ty::int()));
    let collector = MirPlace::root(0, Some(pack.clone()));
    let mut call = dunder_method_call(
        Reg(3),
        Reg(1),
        "tagged",
        Some(SymbolRef::new("Sink.tagged")),
        None,
        vec![Reg(0)],
    );
    if let MirInstr::MethodCall { spread, .. } = &mut call {
        *spread = Some(0);
    }
    let mut function = MirFunction {
        body: MirBlock {
            instrs: vec![
                MirInstr::LoadPlace {
                    dest: Reg(0),
                    place: collector,
                }
                .into(),
                call.into(),
            ],
            term: MirTerm::Return(None),
        },
        n_regs: 4,
        n_vars: 1,
        var_names: vec!["a".into()],
        n_params: 1,
        param_types: vec![pack.clone()],
        owned_params: vec![false],
        deinit_params: vec![false],
        ref_params: vec![false],
        returns_reference: false,
        ref_bindings: std::collections::BTreeSet::new(),
        var_tys: HashMap::from([(0, pack.clone())]),
        ret_ty: Some(Ty::none()),
        raises: false,
        error_ty: None,
        error_slot: None,
        entry_regs: Vec::new(),
        spans: mojito_mir::mir::SpanTable::default(),
        reg_types: HashMap::from([(0, pack)]),
        removed_params: Vec::new(),
        callee_removed_params: Vec::new(),
        callee_removed_args: Vec::new(),
        removed_args: Vec::new(),
        lowered_calls: Vec::new(),
        fresh_splices: Vec::new(),
    };
    let error = expand_pack_spreads("fwd", &mut function)
        .expect_err("a spread of a pack the bindings leave open is unsupported");
    assert_eq!(error.construct, "a spread's pack is still a parameter");
}

#[test]
fn a_struct_pack_binds_element_by_element_or_whole() {
    let pack = ParamDecl::Type {
        id: mojito_types::param_expr::ParamId::new("$test:Row", 0),
        name: "*Ts".to_string(),
        bounds: Vec::new(),
        trait_param: None,
        callable_bound: None,
        default: None,
        infer_only: false,
        keyword_only: false,
        variadic: true,
        constraints: Vec::new(),
    };
    let elements = vec![Ty::int(), Ty::bool(), Ty::float64()];
    let expected = CtValue::Tuple(
        elements
            .iter()
            .map(|element| CtValue::Type(element.clone()))
            .collect(),
    );
    let elementwise: Vec<TyArg> = elements.iter().cloned().map(TyArg::Ty).collect();
    let whole = vec![TyArg::value(expected.clone())];
    let forwarded = vec![TyArg::Ty(TyKind::RuntimePack(elements.clone()).into())];
    for arguments in [elementwise, whole, forwarded] {
        let mut bindings = Bindings::default();
        bind_ty_args(std::slice::from_ref(&pack), &arguments, &mut bindings).unwrap();
        assert_eq!(
            bindings
                .values
                .get(&pack.binder())
                .and_then(ParamExpr::as_constant),
            Some(&expected)
        );
        assert_eq!(
            bindings.types.get(&pack.binder()),
            Some(&Ty::new(TyKind::RuntimePack(elements.clone())))
        );
    }
}

const FAILED_INSTANCE: &str = r"
struct S[n: Int]:
    def __init__(out self):
        pass

    def f(self):
        comptime for i in range(Self.n):
            comptime q = [1, 2][i]
            print(q)

def reaches():
    S[5]().f()

def main():
    S[2]().f()
";

#[test]
fn failed_method_instance_is_reported_only_where_reached() {
    let compiler = mojito::Compiler::default()
        .with_snippet_module_scope()
        .with_exports(["reaches"]);
    let compiled = compiler
        .compile_source(FAILED_INSTANCE, std::path::Path::new("mono_test.mojo"))
        .expect("the check accepts every instance");
    let mir = compiled.drop_elaborated_mir();
    specialize(mir, &["main".to_string()], host_target().as_ref())
        .expect("`main` reaches no failed instance");
    let error = specialize(mir, &["reaches".to_string()], host_target().as_ref())
        .expect_err("`reaches` instantiates `S[5].f`");
    assert_eq!(error.kind, MonoErrorKind::Instantiation, "{error}");
    assert!(error.construct.contains("out of bounds"), "{error}");
}

#[test]
fn string_bearing_value_parameter_is_materialized_into_its_slot() {
    // The instance stores its parameter value into the parameter's
    // allocation as one constant, which a backend thaws to its `String`
    // element at run time.
    let specialized = specialized_main(
        "\
def g[p: Tuple[Int, String]]():
    print(p[1])

def main():
    g[(1, \"a\")]()
",
    );
    let (_, instance) = specialized
        .program
        .functions
        .iter()
        .find(|(name, _)| name.starts_with("g$mono"))
        .expect("`g` was specialized");
    let instrs = nested_instructions(&instance.body);
    let constant = instrs.iter().find_map(|instruction| match instruction {
        MirInstr::Const {
            dest,
            k: Const::Value(CtValue::Tuple(elements)),
        } if matches!(elements.as_slice(), [CtValue::Int(1), CtValue::Str(text)] if text == "a") => {
            Some(*dest)
        }
        _ => None,
    });
    assert!(
        constant.is_some_and(|value| instrs.iter().any(|instruction| matches!(
            instruction,
            MirInstr::PopStore { value: stored, pointer }
                if *stored == value
                    && allocated_ty(instance, *pointer).is_some_and(|ty| matches!(
                        ty.kind(),
                        TyKind::Struct(name, _) if name.starts_with("Tuple")
                    ))
        ))),
        "the instance stores the value into the parameter's allocation: {instrs:?}"
    );
}

#[test]
fn generic_closure_through_binder_calls_its_storage_witness() {
    // A generic capture-list closure called through a closure-trait binder
    // with an explicit parameter devirtualizes to its storage's `__call__`
    // witness, which takes the closure's own parameter and forwards it.
    let source = "def invoke[F: def[n: Int](Int) -> Int](callback: F) -> Int:\n\
                  \x20   return callback[2](40)\n\
                  \n\
                  def main():\n\
                  \x20   var offset = 1\n\
                  \x20   def captured_add[n: Int](value: Int) {imm offset} -> Int:\n\
                  \x20       return value + n + offset\n\
                  \x20   print(invoke(captured_add))\n";
    let specialized = specialized_main(source);
    let (_, instance) = specialized
        .program
        .functions
        .iter()
        .find(|(name, _)| name.starts_with("invoke$mono"))
        .expect("`invoke` was specialized");
    let instrs = instructions(&instance.body);
    assert!(
        instrs.iter().any(|instruction| matches!(
            instruction,
            MirInstr::Call { func, .. } if func.0.contains("$__storage.__call__")
        )),
        "the call through the binder is the witness's method call: {instrs:?}"
    );
    assert!(
        !instrs
            .iter()
            .any(|instruction| matches!(instruction, MirInstr::CallIndirect { .. })),
        "no indirect call survives: {instrs:?}"
    );
}

#[test]
fn a_method_value_call_is_the_receiver_call_of_its_instance() {
    // A call through a capture-free value naming an instance method, a
    // generic method's instance, or a parametric struct's method is the
    // direct call of that instance, its receiver operand 0; a memory-only
    // `deinit` receiver is the storage the call consumes.
    let source = "struct P[T: Copyable & Deinitable](Copyable):\n\
                  \x20   var v: Self.T\n\
                  \x20   def __init__(out self, v: Self.T):\n\
                  \x20       self.v = v.copy()\n\
                  \x20   def get(self) -> Self.T:\n\
                  \x20       return self.v.copy()\n\
                  \n\
                  struct S(Copyable):\n\
                  \x20   var x: Int\n\
                  \x20   def __init__(out self, x: Int):\n\
                  \x20       self.x = x\n\
                  \x20   def get(self) -> Int:\n\
                  \x20       return self.x\n\
                  \x20   def gen[k: Int](self) -> Int:\n\
                  \x20       return self.x + k\n\
                  \x20   def take(deinit self) -> Int:\n\
                  \x20       return self.x\n\
                  \n\
                  def main():\n\
                  \x20   var s = S(41)\n\
                  \x20   var h = S.get\n\
                  \x20   print(h(s))\n\
                  \x20   var q = S.gen[3]\n\
                  \x20   print(q(s))\n\
                  \x20   var t = S.take\n\
                  \x20   print(t(S(7)))\n\
                  \x20   var p = P[Int](5)\n\
                  \x20   var pg = P[Int].get\n\
                  \x20   print(pg(p))\n";
    let specialized = specialized_main(source);
    let main = function(&specialized, "main");
    let instrs = nested_instructions(&main.body);
    assert!(
        !instrs
            .iter()
            .any(|instruction| matches!(instruction, MirInstr::CallIndirect { .. })),
        "no indirect call survives: {instrs:?}"
    );
    let called = |prefix: &str| {
        instrs.iter().find_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0.starts_with(prefix) => Some(args.clone()),
            _ => None,
        })
    };
    for prefix in ["S.get", "S.gen$", "P$mono$TInt.get"] {
        assert!(
            called(prefix).is_some_and(|args| args.len() == 1),
            "`{prefix}` is called directly with its receiver: {instrs:?}"
        );
    }
    let take = called("S.take").expect("`S.take` is called directly");
    assert!(
        main.reg_types
            .get(&take[0].0)
            .is_some_and(|ty| matches!(ty.kind(), TyKind::Ref(_))),
        "the `deinit` receiver is passed by its storage: {instrs:?}"
    );
}

/// Every struct origin argument `ty` carries, at any depth.
fn struct_origins(ty: &Ty) -> Vec<mojito_types::origin::Origin> {
    match ty.kind() {
        TyKind::Struct(_, arguments) => arguments
            .iter()
            .flat_map(|argument| match argument {
                TyArg::Ty(inner) => struct_origins(inner),
                TyArg::Origin(origin, ..) => vec![origin.clone()],
                TyArg::Val(_) => Vec::new(),
            })
            .collect(),
        TyKind::Ref(reference) => struct_origins(&reference.referent),
        pointer if let Some(element) = pointer.pointer_element() => struct_origins(element),
        _ => Vec::new(),
    }
}

#[test]
fn an_instance_binds_origin_erased_types() {
    use mojito_types::origin::Origin;
    let source = "def keep[T: Copyable](value: T) -> T:\n\
         \x20   return value.copy()\n\
         def first[o: Origin](s: Span[Int, o]) -> Int:\n\
         \x20   return s[0]\n\
         def left() -> Int:\n\
         \x20   var xs: List[Int] = [1, 2]\n\
         \x20   return first(keep(Span(xs)))\n\
         def right() -> Int:\n\
         \x20   var ys: List[Int] = [3]\n\
         \x20   return first(keep(Span(ys)))\n\
         def main():\n\
         \x20   print(left(), right())\n";
    let instances = |specialized: &SpecializedProgram, template: &str| {
        let mut found = specialized
            .program
            .functions
            .iter()
            .filter(|(name, _)| name.starts_with(template))
            .map(|(name, function)| {
                let mut regs = function.reg_types.iter().collect::<Vec<_>>();
                regs.sort_by_key(|(reg, _)| **reg);
                (
                    name.clone(),
                    function.param_types.clone(),
                    regs.into_iter()
                        .map(|(reg, ty)| (*reg, ty.clone()))
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        found
    };
    let first_run = specialized_main(source);
    let keep = instances(&first_run, "keep");
    let [(_, params, _)] = keep.as_slice() else {
        panic!("one `keep` instance across both callers' origins: {keep:?}");
    };
    assert!(
        params
            .iter()
            .flat_map(struct_origins)
            .all(|origin| origin == Origin::Unbound),
        "`keep`'s bound `T` carries no caller origin: {params:?}"
    );
    let first = instances(&first_run, "first");
    let [(_, params, _)] = first.as_slice() else {
        panic!("one `first` instance: {first:?}");
    };
    assert!(
        params
            .iter()
            .flat_map(struct_origins)
            .any(|origin| matches!(origin, Origin::Param(_))),
        "`first` keeps its own origin binder: {params:?}"
    );
    let second_run = specialized_main(source);
    assert_eq!(keep, instances(&second_run, "keep"));
    assert_eq!(first, instances(&second_run, "first"));
}

#[test]
fn a_method_instance_s_self_keeps_its_owner_s_origin_binders() {
    use mojito_types::origin::Origin;
    let source = "struct View[T: Copyable, origin: Origin[mut=False]](Copyable):\n\
         \x20   var p: Pointer[Self.T, Self.origin]\n\
         \x20   def __init__(out self, p: Pointer[Self.T, Self.origin]):\n\
         \x20       self.p = p\n\
         \x20   def same(self) -> Self:\n\
         \x20       return Self(self.p)\n\
         def main():\n\
         \x20   var x = 5\n\
         \x20   var v = View[Int, origin_of(x)](Pointer(to=x))\n\
         \x20   print(v.same().p[])\n";
    let specialized = specialized_main(source);
    let (_, same) = specialized
        .program
        .functions
        .iter()
        .find(|(name, _)| name.starts_with("View") && name.contains("same"))
        .expect("the `same` instance");
    let origins = same
        .param_types
        .iter()
        .chain(same.ret_ty.iter())
        .flat_map(struct_origins)
        .collect::<Vec<_>>();
    assert!(
        !origins.is_empty()
            && origins
                .iter()
                .all(|origin| matches!(origin, Origin::Param(_))),
        "`same`'s `Self` keeps `View`'s own origin binder: {origins:?}"
    );
}

/// Elaborate `source` from `main` with the parameters `removed` names
/// (function, parameter) removed by hand, beside those
/// `remove-unused-params` removed.
fn specialized_with_removed(
    source: &str,
    removed: &[(&str, &str)],
) -> Result<SpecializedProgram, MonoError> {
    let compiler = mojito::Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(source, std::path::Path::new("mono_test.mojo"))
        .expect("compile struct-parameter program");
    let mut program = compiled.drop_elaborated_mir().clone();
    for (function, parameter) in removed {
        let id = program
            .declarations
            .function(function)
            .and_then(|declaration| {
                declaration
                    .param_decls
                    .iter()
                    .find(|decl| decl.name() == *parameter)
            })
            .map_or_else(
                || panic!("`{function}` declares `{parameter}`"),
                |decl| decl.id().clone(),
            );
        program
            .functions
            .iter_mut()
            .find(|(name, _)| name == function)
            .unwrap_or_else(|| panic!("`{function}` has a body"))
            .1
            .removed_params
            .push(id);
    }
    specialize(&program, &["main".to_string()], host_target().as_ref())
}

/// The instances of `template` the concrete `main` calls, in call order.
fn main_callees(program: &SpecializedProgram, template: &str) -> Vec<String> {
    instructions(&function(program, "main").body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call { func, .. } if func.0.starts_with(&format!("{template}$mono")) => {
                Some(func.0.to_string())
            }
            _ => None,
        })
        .collect()
}

const BOX_SOURCE: &str = "struct Box[n: Int](Copyable, Movable):\n\
     \x20   var v: Int\n\
     \x20   def __init__(out self, v: Int):\n\
     \x20       self.v = v\n\
     def fb[n: Int](b: Box[n]) -> Int:\n\
     \x20   return b.v + 1\n\
     def main():\n\
     \x20   var b1 = Box[1](10)\n\
     \x20   var b2 = Box[2](20)\n\
     \x20   print(fb(b1))\n\
     \x20   print(fb(b2))\n";

#[test]
fn an_instance_erases_the_struct_argument_of_a_removed_parameter() {
    let specialized = specialized_with_removed(BOX_SOURCE, &[("fb", "n")])
        .expect("an instance takes an erased struct");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    let callees = main_callees(&specialized, "fb");
    assert_eq!(callees, ["fb$mono", "fb$mono"], "one `fb` for both boxes");
    let erased: Ty = TyKind::Struct(
        SymbolRef::new("Box$mono$V$5fREMOVED$5fARG"),
        vec![TyArg::value(CtValue::RemovedArg)],
    )
    .into();
    assert_eq!(function(&specialized, "fb$mono").param_types, [erased]);
    let declared = specialized
        .program
        .declarations
        .structs
        .iter()
        .find(|declaration| declaration.name == "Box$mono$V$5fREMOVED$5fARG")
        .expect("the erased instance is declared");
    assert_eq!(declared.fields, [("v".to_string(), Ty::int())]);
    // `remove-unused-params` removes `n` itself: `Box` lays out an `Int`
    // whatever `n` is.
    let removed = specialized_with_removed(BOX_SOURCE, &[]).expect("specialize");
    assert_eq!(main_callees(&removed, "fb"), ["fb$mono", "fb$mono"]);
}

#[test]
fn an_erased_argument_leaves_instances_apart_on_the_kept_ones() {
    let source = "struct Pair[a: Int, b: Int](Copyable, Movable):\n\
         \x20   var v: Int\n\
         \x20   def __init__(out self, v: Int):\n\
         \x20       self.v = v\n\
         def fp[a: Int, b: Int](p: Pair[a, b]) -> Int:\n\
         \x20   return a + p.v\n\
         def main():\n\
         \x20   print(fp(Pair[1, 2](10)))\n\
         \x20   print(fp(Pair[1, 5](20)))\n\
         \x20   print(fp(Pair[3, 2](30)))\n";
    let specialized =
        specialized_with_removed(source, &[("fp", "b")]).expect("an instance per kept `a`");
    let callees = main_callees(&specialized, "fp");
    assert_eq!(callees.len(), 3);
    assert_eq!(callees[0], callees[1], "`b` is erased: {callees:?}");
    assert_ne!(callees[0], callees[2], "`a` is kept: {callees:?}");
}

#[test]
fn an_erased_struct_whose_layout_reads_the_removed_parameter_is_an_error() {
    let source = "struct Arr[n: Int](Copyable, Movable):\n\
         \x20   var v: SIMD[DType.int64, Self.n]\n\
         \x20   def __init__(out self, v: Int):\n\
         \x20       self.v = SIMD[DType.int64, Self.n](v)\n\
         def fa[n: Int](a: Arr[n]) -> Int:\n\
         \x20   return Int(a.v[0])\n\
         def main():\n\
         \x20   print(fa(Arr[2](10)))\n";
    let Err(error) = specialized_with_removed(source, &[("fa", "n")]) else {
        panic!("`Arr`'s layout needs `n`");
    };
    assert!(
        error.construct.contains("lays out parameter `n`"),
        "{error:?}"
    );
}

#[test]
fn an_erased_pointer_field_points_to_none() {
    let source = "from std.memory.alloc import unsafe_alloc\n\
         struct PtrBox[T: Copyable & Deinitable](Copyable, Movable):\n\
         \x20   var k: Int\n\
         \x20   var p: Pointer[Self.T, MutUntrackedOrigin]\n\
         \x20   def __init__(out self, k: Int):\n\
         \x20       self.k = k\n\
         \x20       self.p = unsafe_alloc[Self.T](1)\n\
         def fpb[T: Copyable & Deinitable](p: PtrBox[T]) -> Int:\n\
         \x20   return p.k\n\
         def main():\n\
         \x20   print(fpb(PtrBox[Int](8)))\n\
         \x20   print(fpb(PtrBox[Float64](9)))\n";
    let specialized =
        specialized_with_removed(source, &[("fpb", "T")]).expect("one `fpb` for both boxes");
    assert_eq!(main_callees(&specialized, "fpb"), ["fpb$mono", "fpb$mono"]);
    let declared = specialized
        .program
        .declarations
        .structs
        .iter()
        .find(|declaration| {
            mojito_types::types::struct_template(&declaration.name) == "PtrBox"
                && declaration.name.contains("REMOVED")
        })
        .expect("the erased instance is declared");
    assert!(
        matches!(
            declared.fields.as_slice(),
            [(_, k), (_, p)] if *k == Ty::int()
                && p.pointer_element() == Some(&Ty::none())
        ),
        "the pointer field points to `None`: {:?}",
        declared.fields
    );
}

#[test]
fn a_struct_type_argument_erases_its_own_arguments() {
    let source = "struct Box[n: Int](Copyable, Movable):\n\
         \x20   var v: Int\n\
         \x20   def __init__(out self, v: Int):\n\
         \x20       self.v = v\n\
         def fl[n: Int](l: List[Box[n]]) -> Int:\n\
         \x20   return len(l)\n\
         def main():\n\
         \x20   var l1 = List[Box[1]]()\n\
         \x20   l1.append(Box[1](1))\n\
         \x20   var l2 = List[Box[2]]()\n\
         \x20   print(fl(l1))\n\
         \x20   print(fl(l2))\n";
    let specialized =
        specialized_with_removed(source, &[("fl", "n")]).expect("one `fl` for both lists");
    assert_eq!(main_callees(&specialized, "fl"), ["fl$mono", "fl$mono"]);
    let [param] = function(&specialized, "fl$mono").param_types.as_slice() else {
        panic!("`fl` takes one parameter");
    };
    let TyKind::Struct(name, arguments) = peel_refs(param).kind() else {
        panic!("`fl` takes a list: {param}");
    };
    assert!(
        mojito_types::types::struct_template(name) == "List"
            && matches!(
                arguments.first(),
                Some(TyArg::Ty(element))
                    if matches!(element.kind(), TyKind::Struct(element, _)
                        if element == "Box$mono$V$5fREMOVED$5fARG")
            ),
        "the list keeps its element type and erases the box's argument: {param}"
    );
}

/// The names of the instances of `template` the program holds, sorted.
fn instances_of(program: &SpecializedProgram, template: &str) -> Vec<String> {
    let mut names: Vec<String> = program
        .program
        .functions
        .iter()
        .map(|(name, _)| name.clone())
        .filter(|name| {
            name.strip_prefix(template)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('$'))
        })
        .collect();
    names.sort();
    names
}

#[test]
fn a_receiver_method_that_reads_no_struct_parameter_is_one_instance() {
    let source = "struct Box[n: Int](Copyable, Movable):\n\
         \x20   var v: Int\n\
         \x20   def __init__(out self, v: Int):\n\
         \x20       self.v = v\n\
         \x20   @no_inline\n\
         \x20   def get(self) -> Int:\n\
         \x20       return self.v\n\
         def main():\n\
         \x20   print(Box[1](1).get(), Box[2](2).get())\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    assert_eq!(instances_of(&specialized, "Box.get"), ["Box.get$mono"]);
    let [receiver] = function(&specialized, "Box.get$mono")
        .param_types
        .as_slice()
    else {
        panic!("`get` takes its receiver");
    };
    assert!(
        mojito_types::types::erases_an_argument(peel_refs(receiver)),
        "the receiver erases `n`: {receiver}"
    );
}

#[test]
fn a_method_call_on_a_field_reads_the_root_struct_s_layout() {
    let source = "struct SBox[n: Int](Movable):\n\
         \x20   var s: String\n\
         \x20   def __init__(out self, var s: String):\n\
         \x20       self.s = s^\n\
         \x20   @no_inline\n\
         \x20   def take(var self) -> Int:\n\
         \x20       return self.s.byte_length()\n\
         def main():\n\
         \x20   print(SBox[1](\"ab\").take(), SBox[2](\"abc\").take())\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    assert_eq!(instances_of(&specialized, "SBox.take"), ["SBox.take$mono"]);
}

/// A call of a member reads only the struct arguments the member kept, as
/// upstream's call passes the member's parameters as values: a method
/// call, a call on `self`, a subscript, an operator, and a prefix operator
/// whose member ignores `n` are one instance for every `n`, and a prefix
/// operator whose member reads `Self.n` one per `n`.
#[test]
fn a_member_call_reads_only_the_struct_arguments_the_member_kept() {
    let source = "struct NBox[n: Int](Copyable, Movable):\n\
         \x20   var v: Int\n\
         \x20   def __init__(out self, v: Int):\n\
         \x20       self.v = v\n\
         \x20   @no_inline\n\
         \x20   def get(self) -> Int:\n\
         \x20       return self.v\n\
         \x20   @no_inline\n\
         \x20   def twice(self) -> Int:\n\
         \x20       return self.get() + self.get()\n\
         \x20   @no_inline\n\
         \x20   def __getitem__(self, i: Int) -> Int:\n\
         \x20       return self.v + i\n\
         \x20   @no_inline\n\
         \x20   def __add__(self, o: Self) -> Int:\n\
         \x20       return self.v + o.v\n\
         \x20   @no_inline\n\
         \x20   def __neg__(self) -> Int:\n\
         \x20       return Self.n - self.v\n\
         \x20   @no_inline\n\
         \x20   def __invert__(self) -> Int:\n\
         \x20       return self.v + 1\n\
         @no_inline\n\
         def fg[n: Int](b: NBox[n]) -> Int:\n\
         \x20   return b.get()\n\
         @no_inline\n\
         def fsub[n: Int](b: NBox[n]) -> Int:\n\
         \x20   return b[3]\n\
         @no_inline\n\
         def fop[n: Int](b: NBox[n]) -> Int:\n\
         \x20   return b + b\n\
         @no_inline\n\
         def fneg[n: Int](b: NBox[n]) -> Int:\n\
         \x20   return -b\n\
         @no_inline\n\
         def finv[n: Int](b: NBox[n]) -> Int:\n\
         \x20   return ~b\n\
         def main():\n\
         \x20   print(fg(NBox[1](3)), fg(NBox[2](4)))\n\
         \x20   print(NBox[1](1).twice(), NBox[2](2).twice())\n\
         \x20   print(fsub(NBox[1](1)), fsub(NBox[2](2)))\n\
         \x20   print(fop(NBox[1](1)), fop(NBox[2](2)))\n\
         \x20   print(fneg(NBox[1](3)), fneg(NBox[2](4)))\n\
         \x20   print(finv(NBox[1](3)), finv(NBox[2](4)))\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    for template in ["fg", "fsub", "fop", "finv", "NBox.twice"] {
        assert_eq!(
            instances_of(&specialized, template),
            [format!("{template}$mono")]
        );
    }
    assert_eq!(
        instances_of(&specialized, "fneg"),
        ["fneg$mono$V1", "fneg$mono$V2"]
    );
}

/// An iteration step and a method whose result spells an erased type
/// argument read only the struct arguments the member kept too.
#[test]
fn an_iteration_and_an_erased_result_read_only_the_kept_arguments() {
    let source = "struct IntIter(Iterator, Movable):\n\
         \x20   comptime Element = Int\n\
         \x20   var i: Int\n\
         \x20   def __init__(out self, i: Int):\n\
         \x20       self.i = i\n\
         \x20   def __next__(mut self) raises StopIteration -> Int:\n\
         \x20       if self.i <= 0:\n\
         \x20           raise StopIteration()\n\
         \x20       self.i -= 1\n\
         \x20       return self.i\n\
         struct NBox[n: Int](Copyable, Movable):\n\
         \x20   var v: Int\n\
         \x20   def __init__(out self, v: Int):\n\
         \x20       self.v = v\n\
         \x20   @no_inline\n\
         \x20   def __iter__(self) -> IntIter:\n\
         \x20       return IntIter(self.v)\n\
         struct TBox[T: AnyType](Copyable, Movable):\n\
         \x20   var v: Int\n\
         \x20   def __init__(out self, v: Int):\n\
         \x20       self.v = v\n\
         \x20   @no_inline\n\
         \x20   def again(self) -> Self:\n\
         \x20       return self.copy()\n\
         @no_inline\n\
         def fit[n: Int](b: NBox[n]) -> Int:\n\
         \x20   var s = 0\n\
         \x20   for x in b:\n\
         \x20       s += x\n\
         \x20   return s\n\
         @no_inline\n\
         def ft[T: AnyType](b: TBox[T]) -> Int:\n\
         \x20   return b.again().v\n\
         def main():\n\
         \x20   print(fit(NBox[1](3)), fit(NBox[2](4)))\n\
         \x20   print(ft(TBox[Int](5)), ft(TBox[String](6)))\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    assert_eq!(instances_of(&specialized, "fit"), ["fit$mono"]);
    assert_eq!(instances_of(&specialized, "ft"), ["ft$mono"]);
    assert_eq!(
        instances_of(&specialized, "TBox.again"),
        ["TBox.again$mono"]
    );
}

/// A destructor or copy constructor that reads no struct parameter is one
/// instance for every instance of its struct, as on the pin, and each
/// struct instance's member table names it.
#[test]
fn a_destructor_that_reads_no_struct_parameter_is_one_instance() {
    let source = "struct DBox[n: Int](Movable):\n\
         \x20   var v: Int\n\
         \x20   def __init__(out self, v: Int):\n\
         \x20       self.v = v\n\
         \x20   def __del__(deinit self):\n\
         \x20       print(self.v)\n\
         def main():\n\
         \x20   var a = DBox[1](1)\n\
         \x20   var b = DBox[2](2)\n\
         \x20   print(a.v, b.v)\n";
    assert_one_member_instance(source, "DBox", "__deinit__", "DBox.__deinit__$mono");
}

/// `b.copy()` names the constructor it runs and nothing else copies, so
/// neither member table lists it.
#[test]
fn a_copy_constructor_that_reads_no_struct_parameter_is_one_instance() {
    let source = "struct CBox[n: Int](Copyable, Movable):\n\
         \x20   var v: Int\n\
         \x20   def __init__(out self, v: Int):\n\
         \x20       self.v = v\n\
         \x20   def __init__(out self, *, copy: Self):\n\
         \x20       self.v = copy.v + 100\n\
         def dup[n: Int](b: CBox[n]) -> Int:\n\
         \x20   var c = b.copy()\n\
         \x20   return c.v\n\
         def main():\n\
         \x20   print(dup(CBox[1](1)), dup(CBox[2](2)))\n";
    assert_one_instance_tabled(
        source,
        "CBox",
        "__copyinit__",
        "CBox.__copyinit__$mono",
        &[],
    );
}

/// A `CBox[n]` whose copy constructor adds `Self.n` when `reads_n`, and
/// whose `dup[n]` copy-constructs one explicitly.
fn copy_constructed_box_source(reads_n: bool) -> String {
    let added = if reads_n { " + Self.n" } else { "" };
    format!(
        "struct CBox[n: Int](Copyable, Movable):\n\
         \x20   var v: Int\n\
         \x20   def __init__(out self, v: Int):\n\
         \x20       self.v = v\n\
         \x20   def __init__(out self, *, copy: Self):\n\
         \x20       self.v = copy.v{added}\n\
         def dup[n: Int](b: CBox[n]) -> Int:\n\
         \x20   return CBox[n](copy=b).v\n\
         def main():\n\
         \x20   print(dup(CBox[1](1)), dup(CBox[2](2)))\n"
    )
}

/// `CBox[n](copy=b)` passes the struct's parameters as its copy
/// constructor's, which restates them as an `__init__` does, so a copy
/// constructor that reads none is one instance.
#[test]
fn a_copy_construction_whose_constructor_reads_no_struct_parameter_is_one_instance() {
    assert_one_instance_tabled(
        &copy_constructed_box_source(false),
        "CBox",
        "__copyinit__",
        "CBox.__copyinit__$mono",
        &[],
    );
}

#[test]
fn a_copy_construction_whose_constructor_reads_its_struct_parameter_keeps_one_instance_each() {
    let specialized =
        specialized_with_removed(&copy_constructed_box_source(true), &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    let mut instances = member_instances(&specialized, "CBox", "__copyinit__");
    instances.sort_unstable();
    assert_eq!(
        instances,
        ["CBox$mono$V1.__copyinit__", "CBox$mono$V2.__copyinit__"]
    );
}

/// A `WBox[n]` whose display and equality members read no struct
/// parameter.
const WBOX_SOURCE: &str = "@fieldwise_init\n\
     struct WBox[n: Int](Writable, Equatable, ImplicitlyCopyable):\n\
     \x20   var v: Int\n\
     \x20   @no_inline\n\
     \x20   def write_to(self, mut writer: Some[Writer]):\n\
     \x20       writer.write(\"W(\", self.v, \")\")\n\
     \x20   @no_inline\n\
     \x20   def __eq__(self, other: Self) -> Bool:\n\
     \x20       return self.v == other.v\n\
     def main():\n\
     \x20   var a = WBox[1](1)\n\
     \x20   var b = WBox[2](2)\n\
     \x20   print(a, b)\n\
     \x20   print(a == WBox[1](1), b == WBox[2](2))\n";

#[test]
fn a_display_member_that_reads_no_struct_parameter_is_one_instance() {
    // `print` hands `write_to` its `_FlushingWriteBuffer` writer, whose
    // type keys the instance (spelled by its digest); the struct's
    // parameter does not. The member's symbol spells its signature, as
    // `Writable`'s default `write_to` it suppresses shares its name.
    assert_one_member_instance(
        WBOX_SOURCE,
        "WBox",
        "write_to",
        "WBox.write_to$ov$Some$u5B$Writer$u5D$$Writer$mono$Hb7a64299eb99d55b1276f52cef18ab63",
    );
}

#[test]
fn an_equality_member_that_reads_no_struct_parameter_is_one_instance() {
    assert_one_member_instance(WBOX_SOURCE, "WBox", "__eq__", "WBox.__eq__$mono");
}

#[test]
fn a_hash_member_that_hashes_a_field_is_one_instance() {
    let source = "from std.hash import Hasher\n\
         @fieldwise_init\n\
         struct HBox[n: Int](Hashable, ImplicitlyCopyable):\n\
         \x20   var v: Int\n\
         \x20   @no_inline\n\
         \x20   def __hash__[H: Hasher](self, mut hasher: H):\n\
         \x20       self.v.__hash__(hasher)\n\
         def main():\n\
         \x20   print(hash(HBox[1](1)) == hash(HBox[2](1)))\n";
    assert_one_member_instance(
        source,
        "HBox",
        "__hash__",
        "HBox.__hash__$mono$H8375ce2a1d878cae418f69604fdf800d",
    );
}

#[test]
fn a_trait_requirement_that_reads_no_struct_parameter_is_one_table_instance() {
    let source = "trait Flier:\n\
         \x20   def fly(self) -> Int:\n\
         \x20       ...\n\
         @fieldwise_init\n\
         struct FBox[n: Int](Flier, ImplicitlyCopyable):\n\
         \x20   var v: Int\n\
         \x20   @no_inline\n\
         \x20   def fly(self) -> Int:\n\
         \x20       return self.v\n\
         def soar[F: Flier](f: F) -> Int:\n\
         \x20   return f.fly()\n\
         def main():\n\
         \x20   print(soar(FBox[1](1)), soar(FBox[2](2)))\n";
    assert_one_member_instance(source, "FBox", "fly", "FBox.fly$mono");
}

#[test]
fn a_displayed_simd_value_tables_its_display_members_in_its_instance() {
    let source = "def main():\n\
         \x20   print(SIMD[DType.int32, 4](1, 2, 3, 4))\n\
         \x20   print(Int8(3))\n\
         \x20   print(repr(Float32(0.5)))\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    let program = &specialized.program;
    // `print` writes through its `_FlushingWriteBuffer`; `repr` into a
    // `String`.
    for (dtype, width, member, writer) in [
        (
            mojito_ast::ast::Dtype::Int32,
            4,
            "write_to",
            "_FlushingWriteBuffer",
        ),
        (
            mojito_ast::ast::Dtype::Int8,
            1,
            "write_to",
            "_FlushingWriteBuffer",
        ),
        (
            mojito_ast::ast::Dtype::Float32,
            1,
            "write_repr_to",
            "String",
        ),
    ] {
        let ty = mojito_types::types::canonical_simd_ty(dtype, width);
        let name = mojito_symbol::symbol::member_table_name(&ty).expect("a closed SIMD names one");
        let declaration = program
            .declarations
            .structure(&name)
            .unwrap_or_else(|| panic!("`{name}` is declared"));
        let table: Vec<&str> = declaration
            .members_of(member)
            .map(|entry| entry.symbol.as_str())
            .collect();
        let [instance] = table.as_slice() else {
            panic!("`{name}` tables one `{member}`, got {table:?}");
        };
        let (_, function) = program
            .functions
            .iter()
            .find(|(name, _)| name == instance)
            .unwrap_or_else(|| panic!("`{instance}` is materialized"));
        let written = peel_refs(&function.param_types[1])
            .kind()
            .as_non_simd_struct()
            .and_then(|(name, _)| {
                mojito_types::types::struct_template(name)
                    .rsplit('$')
                    .next()
            });
        assert_eq!(
            written,
            Some(writer),
            "`{instance}` writes to the `{writer}` writer"
        );
    }
}

#[test]
fn a_string_literal_tables_its_members_in_its_text_s_instance() {
    let source = "def main():\n\
         \x20   var s = String()\n\
         \x20   \"hi\".write_repr_to(s)\n\
         \x20   \"a(b\".write_repr_to(s)\n\
         \x20   \"a)b\".write_repr_to(s)\n\
         \x20   print(s)\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    let program = &specialized.program;
    let mut instances = Vec::new();
    for text in ["hi", "a(b", "a)b"] {
        let ty = Ty::string_literal_of(text);
        let name = mojito_symbol::symbol::member_table_name(&ty).expect("a known text names one");
        let (_, arguments) = name
            .split_once("$mono")
            .expect("the text's instance spells its value");
        // The field-less receiver is an unused argument, so each call names
        // its member's reduced generator, which spells the text's value.
        let named: Vec<&str> = program
            .functions
            .iter()
            .map(|(function, _)| function.as_str())
            .filter(|function| {
                function.starts_with("StringLiteral.write_repr_to")
                    && function.contains(&format!("$mono{arguments}"))
            })
            .collect();
        let [instance] = named.as_slice() else {
            panic!("`{name}` has one `write_repr_to` instance, got {named:?}");
        };
        // An instance the program declares tables that member.
        if let Some(declaration) = program.declarations.structure(&name) {
            assert!(declaration.fields.is_empty(), "`{name}` is field-less");
            assert!(
                declaration
                    .members_of("write_repr_to")
                    .all(|entry| entry.symbol == *instance),
                "`{name}` tables its own `write_repr_to`"
            );
        }
        instances.push(*instance);
    }
    instances.sort_unstable();
    instances.dedup();
    assert_eq!(instances.len(), 3, "each text has its own instance");
}

#[test]
fn an_undisplayed_simd_type_declares_its_instance() {
    let source = "@no_inline\n\
         def bump(x: Int32) -> Int32:\n\
         \x20   return x + 2\n\
         def main():\n\
         \x20   var x = bump(Int32(1))\n\
         \x20   _ = x\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    let ty = mojito_types::types::canonical_simd_ty(mojito_ast::ast::Dtype::Int32, 1);
    let name = mojito_symbol::symbol::member_table_name(&ty).expect("a closed SIMD names one");
    let declaration = specialized
        .program
        .declarations
        .structure(&name)
        .unwrap_or_else(|| panic!("`{name}` is declared"));
    assert_eq!(
        declaration.fields,
        [(
            mojito_types::ct::MLIR_VALUE_FIELD.to_string(),
            mojito_types::types::kgen_simd_ty(mojito_ast::ast::Dtype::Int32, 1)
        )]
    );
}

/// `source`'s `owner[1]` and `owner[2]` share one owner-less `instance` of
/// their `member`, which both member tables name.
fn assert_one_member_instance(source: &str, owner: &str, member: &str, instance: &str) {
    assert_one_instance_tabled(source, owner, member, instance, &[instance]);
}

/// `source`'s `owner[1]` and `owner[2]` share one owner-less `instance` of
/// their `member`, and each member table names `table` for it.
fn assert_one_instance_tabled(
    source: &str,
    owner: &str,
    member: &str,
    instance: &str,
    table: &[&str],
) {
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    assert_eq!(member_instances(&specialized, owner, member), [instance]);
    for argument in ["V1", "V2"] {
        let name = format!("{owner}$mono${argument}");
        let declaration = specialized
            .program
            .declarations
            .structure(&name)
            .unwrap_or_else(|| panic!("`{name}` is declared"));
        assert_eq!(
            declaration
                .members_of(member)
                .map(|entry| entry.symbol.as_str())
                .collect::<Vec<_>>(),
            table,
            "`{name}`'s member table"
        );
    }
}

/// The concrete instances of `owner`'s method `member`, owner-less or
/// owned by one of `owner`'s instances.
fn member_instances<'s>(
    specialized: &'s SpecializedProgram,
    owner: &str,
    member: &str,
) -> Vec<&'s str> {
    specialized
        .program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| {
            mojito_symbol::symbol::split_method_symbol(name).is_some_and(|(of, method)| {
                (of == owner || of.starts_with(&format!("{owner}$mono$")))
                    && method.split('$').next() == Some(member)
            })
        })
        .collect()
}

/// The callees of `name`'s `call` instructions.
fn callees<'s>(specialized: &'s SpecializedProgram, name: &str) -> Vec<&'s str> {
    instructions(&function(specialized, name).body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call { func, .. } => Some(func.0.as_str()),
            _ => None,
        })
        .collect()
}

/// A `Box[n]` whose constructor stores `v`, plus `n` when `reads_n`.
fn constructed_box_source(reads_n: bool) -> String {
    format!(
        "struct Box[n: Int](Movable):\n\
         \x20   var v: Int\n\
         \x20   @no_inline\n\
         \x20   def __init__(out self, v: Int):\n\
         \x20       self.v = v{}\n\
         def main():\n\
         \x20   var a = Box[1](1)\n\
         \x20   var b = Box[2](2)\n\
         \x20   print(a.v, b.v)\n",
        if reads_n { " + Self.n" } else { "" }
    )
}

/// A constructor that reads no struct parameter is one instance for every
/// struct instance, and each construction names it, as upstream's direct
/// call names the reduced constructor.
#[test]
fn a_constructor_that_reads_no_struct_parameter_is_one_instance() {
    let specialized =
        specialized_with_removed(&constructed_box_source(false), &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    assert_eq!(
        member_instances(&specialized, "Box", "__init__"),
        ["Box.__init__$mono"]
    );
    assert_eq!(
        callees(&specialized, "main")
            .into_iter()
            .filter(|callee| callee.starts_with("Box"))
            .collect::<Vec<_>>(),
        ["Box.__init__$mono", "Box.__init__$mono"]
    );
}

#[test]
fn a_constructor_that_reads_its_struct_parameter_keeps_one_instance_per_struct_instance() {
    let specialized =
        specialized_with_removed(&constructed_box_source(true), &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    let mut instances = member_instances(&specialized, "Box", "__init__");
    instances.sort_unstable();
    assert_eq!(instances, ["Box$mono$V1.__init__", "Box$mono$V2.__init__"]);
    assert_eq!(
        callees(&specialized, "main")
            .into_iter()
            .filter(|callee| callee.starts_with("Box"))
            .collect::<Vec<_>>(),
        ["Box$mono$V1.__init__", "Box$mono$V2.__init__"]
    );
}

/// A direct call of a function whose argument its body never uses names
/// the generator with that argument removed, and passes nothing for it; a
/// function value of it names the full generator, as upstream keeps the
/// original beside its `_REMOVED_ARG` clone.
#[test]
fn a_direct_call_names_the_generator_without_its_unused_argument() {
    let source = "@no_inline\n\
     def g(x: Int) -> Int:\n\
     \x20   return 8\n\
     def h(x: Int) -> Int:\n\
     \x20   return x\n\
     def main() raises:\n\
     \x20   var f = g\n\
     \x20   if Int(String(\"1\")) > 5:\n\
     \x20       f = h\n\
     \x20   print(f(1), g(2))\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    assert_eq!(function(&specialized, "g").n_params, 1);
    assert_eq!(function(&specialized, "g$REMOVED$ARG").n_params, 0);
    let direct = instructions(&function(&specialized, "main").body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0 == "g$REMOVED$ARG" => Some(args.len()),
            _ => None,
        });
    assert_eq!(direct, Some(0), "the direct call passes no argument");
}

/// A method whose body never uses its receiver leaves the generator a
/// resolved method call names without it, as upstream's
/// `k3(q::Holder)_REMOVED_ARG()`: the call passes no receiver, and nothing
/// left reads the struct's parameter, so every owner instance shares it.
#[test]
fn a_method_call_names_the_generator_without_its_unused_receiver() {
    let source = "struct Grid[n: Int](Copyable, Movable):\n\
     \x20   var k: Int\n\
     \x20   def __init__(out self, k: Int):\n\
     \x20       self.k = k\n\
     \x20   @no_inline\n\
     \x20   def k3(self) -> Int:\n\
     \x20       return 3\n\
     def main() raises:\n\
     \x20   var g1 = Grid[1](7)\n\
     \x20   var g2 = Grid[2](8)\n\
     \x20   print(g1.k3(), g2.k3())\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    let name = "Grid.k3$REMOVED$ARG$mono";
    assert_eq!(function(&specialized, name).n_params, 0);
    let declaration = specialized
        .program
        .declarations
        .functions
        .iter()
        .find(|declaration| declaration.lowered_name == name)
        .expect("the instance is declared");
    assert!(!declaration.has_receiver);
    let calls = instructions(&function(&specialized, "main").body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0 == name => Some(args.len()),
            MirInstr::MethodCall { method, .. } if method == "k3" => Some(usize::MAX),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(calls, [0, 0], "each call passes no receiver");
}

/// The names of `program`'s functions that contain `part`, sorted.
fn functions_naming(program: &SpecializedProgram, part: &str) -> Vec<String> {
    let mut names: Vec<String> = program
        .program
        .functions
        .iter()
        .map(|(name, _)| name.clone())
        .filter(|name| name.contains(part))
        .collect();
    names.sort();
    names
}

/// A call names the generator without its callee's unused arguments, a
/// clone no backend reaches from the type, so no struct's member table
/// records it: `g + 1` names `G.__add__`'s reduced instance alone.
#[test]
fn a_reduced_instance_is_no_member_table_entry() {
    let source = "struct G[n: Int](Copyable, Movable):\n\
     \x20   var v: SIMD[DType.int64, Self.n]\n\
     \x20   def __init__(out self, x: Int):\n\
     \x20       self.v = SIMD[DType.int64, Self.n](x)\n\
     \x20   @no_inline\n\
     \x20   def __add__(self, o: Int) -> Int:\n\
     \x20       return 1\n\
     def main() raises:\n\
     \x20   print(G[1](1) + 1, G[2](2) + 1)\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    assert_eq!(
        functions_naming(&specialized, "G.__add__"),
        ["G.__add__$REMOVED$ARG$mono"]
    );
    let entries: Vec<&str> = specialized
        .program
        .declarations
        .structs
        .iter()
        .flat_map(|declaration| &declaration.members)
        .map(|entry| entry.symbol.as_str())
        .filter(|symbol| symbol.contains("$REMOVED$ARG"))
        .collect();
    assert_eq!(entries, Vec::<&str>::new());
}

/// `len` and `==` are calls of `__len__` and `__eq__`, as upstream's
/// library code calls them, so each names its member's generator without
/// the receiver it never reads: one instance for every `n`.
#[test]
fn a_protocol_member_call_names_its_reduced_generator() {
    let source = "struct L[n: Int](Sized, Equatable, Copyable, Movable):\n\
     \x20   var v: SIMD[DType.int64, Self.n]\n\
     \x20   def __init__(out self, x: Int):\n\
     \x20       self.v = SIMD[DType.int64, Self.n](x)\n\
     \x20   @no_inline\n\
     \x20   def __len__(self) -> Int:\n\
     \x20       return 4\n\
     \x20   @no_inline\n\
     \x20   def __eq__(self, other: Self) -> Bool:\n\
     \x20       return True\n\
     def main() raises:\n\
     \x20   print(len(L[1](1)), len(L[2](2)))\n\
     \x20   print(L[1](1) == L[1](2), L[2](1) != L[2](2))\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    assert_eq!(
        functions_naming(&specialized, "L.__len__"),
        ["L.__len__$REMOVED$ARG$mono"]
    );
    assert_eq!(
        functions_naming(&specialized, "L.__eq__"),
        ["L.__eq__$REMOVED$ARG$mono"]
    );
}

/// A subscript store is the call of its setter, so one whose setter never
/// reads the value passes none: each store becomes the `__setitem__` call
/// of the generator without it, passing the receiver and the index alone.
#[test]
fn a_subscript_store_sheds_the_setters_unused_value() {
    let source = "struct S[n: Int](Copyable, Movable):\n\
     \x20   var v: SIMD[DType.int64, Self.n]\n\
     \x20   var last: Int\n\
     \x20   def __init__(out self, x: Int):\n\
     \x20       self.v = SIMD[DType.int64, Self.n](x)\n\
     \x20       self.last = 0\n\
     \x20   def __getitem__(self, i: Int) -> Int:\n\
     \x20       return self.last\n\
     \x20   @no_inline\n\
     \x20   def __setitem__(mut self, i: Int, v: Int):\n\
     \x20       self.last = i\n\
     def main() raises:\n\
     \x20   var s = S[1](1)\n\
     \x20   var r = S[2](2)\n\
     \x20   s[3] = 7\n\
     \x20   r[4] = 8\n\
     \x20   print(s.last, r.last)\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    let stores = instructions(&function(&specialized, "main").body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. }
                if called_method(instruction, "__setitem__").is_some() =>
            {
                Some((func.0.to_string(), args.len()))
            }
            MirInstr::MultiSet { .. } | MirInstr::MethodCall { .. } => {
                Some((String::new(), usize::MAX))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        stores,
        [
            ("S$mono$V1.__setitem__$REMOVED$ARG".to_string(), 2),
            ("S$mono$V2.__setitem__$REMOVED$ARG".to_string(), 2),
        ]
    );
}

/// A subscript is the call of its accessor, so one whose accessor never
/// reads `self` names the generator without it, one for every `n`, as the
/// `call` of it passing the index alone.
#[test]
fn a_subscript_names_the_accessor_without_its_unused_receiver() {
    let source = "struct Arr[n: Int](Copyable, Movable):\n\
     \x20   var v: SIMD[DType.int64, Self.n]\n\
     \x20   def __init__(out self, x: Int):\n\
     \x20       self.v = SIMD[DType.int64, Self.n](x)\n\
     \x20   @no_inline\n\
     \x20   def __getitem__(self, i: Int) -> Int:\n\
     \x20       return i\n\
     def main() raises:\n\
     \x20   var a = Arr[1](1)\n\
     \x20   var b = Arr[2](2)\n\
     \x20   print(a[3], b[4])\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    let name = "Arr.__getitem__$REMOVED$ARG$mono";
    assert_eq!(functions_naming(&specialized, "Arr.__getitem__"), [name]);
    let reads = instructions(&function(&specialized, "main").body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0 == name => Some(args.len()),
            MirInstr::Index { call: Some(_), .. } | MirInstr::MultiIndex { call: Some(_), .. } => {
                Some(usize::MAX)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(reads, [1, 1], "each read calls the accessor with its index");
}

/// A subscript is the call of its accessor, as upstream's `a[i]` is the
/// `kgen.call` of `__getitem__`: a read, a multi-index read, and a store
/// each become the `call` of the accessor's instance, the receiver its
/// operand 0 and the indexes, then a store's value, after it.
#[test]
fn a_subscript_is_the_receiver_call_of_its_accessor() {
    let source = "struct G(Copyable, Movable):\n\
     \x20   var base: Int\n\
     \x20   def __init__(out self, base: Int):\n\
     \x20       self.base = base\n\
     \x20   @no_inline\n\
     \x20   def __getitem__(self, i: Int) -> Int:\n\
     \x20       return self.base + i\n\
     \x20   @no_inline\n\
     \x20   def __getitem__(self, i: Int, j: Int) -> Int:\n\
     \x20       return self.base + i * j\n\
     \x20   @no_inline\n\
     \x20   def __setitem__(mut self, i: Int, v: Int):\n\
     \x20       self.base = i + v\n\
     def main() raises:\n\
     \x20   var g = G(1)\n\
     \x20   g[2] = 3\n\
     \x20   print(g[4], g[5, 6])\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    let calls = instructions(&function(&specialized, "main").body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call { args, .. } => ["__getitem__", "__setitem__"]
                .into_iter()
                .find_map(|method| called_method(instruction, method))
                .map(|callee| (callee.split('$').next().map(str::to_string), args.len())),
            MirInstr::Index { call: Some(_), .. }
            | MirInstr::MultiIndex { .. }
            | MirInstr::MultiSet { .. } => Some((None, usize::MAX)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        calls,
        [
            (Some("G.__setitem__".to_string()), 3),
            (Some("G.__getitem__".to_string()), 2),
            (Some("G.__getitem__".to_string()), 3),
        ]
    );
}

/// `print`'s library body calls `write_to`, a call the elaborator
/// rewrites, so display reaches the generator that removed `n`: one
/// reduced instance over a layout that reads no `n`, never one per `n`.
#[test]
fn a_printed_member_is_one_reduced_instance() {
    let source = "@fieldwise_init\n\
     struct W[n: Int](Writable, Copyable, Movable):\n\
     \x20   var x: Int\n\
     \x20   def write_to(self, mut writer: Some[Writer]):\n\
     \x20       writer.write(\"w\")\n\
     def main() raises:\n\
     \x20   print(W[1](1), W[2](2))\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    let instances = functions_naming(&specialized, "W.write_to");
    assert_eq!(instances.len(), 1, "{instances:?}");
    // `write_to` is overloaded with the stub of `Writable`'s default it
    // provides, so its symbol spells its signature before the reduction.
    assert!(
        instances[0].starts_with("W.write_to$ov$") && instances[0].contains("$REMOVED$ARG$mono"),
        "{instances:?}"
    );
}

/// An argument a body only forwards to a callee's removed argument is
/// unused too, as upstream rewrote the call first: `fwd` has one reduced
/// instance for every `n`, and its call of `fa`'s passes no argument.
#[test]
fn a_forward_to_a_removed_argument_leaves_one_reduced_instance() {
    let source = "@fieldwise_init\n\
     struct Arr[n: Int](Copyable, Movable):\n\
     \x20   var v: SIMD[DType.int64, Self.n]\n\
     @no_inline\n\
     def fa[n: Int](a: Arr[n]) -> Int:\n\
     \x20   return 3\n\
     @no_inline\n\
     def fwd[n: Int](a: Arr[n]) -> Int:\n\
     \x20   return fa(a) + 1\n\
     def main() raises:\n\
     \x20   var a1 = Arr[1](SIMD[DType.int64, 1](1))\n\
     \x20   var a2 = Arr[2](SIMD[DType.int64, 2](2))\n\
     \x20   print(fwd(a1), fwd(a2))\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    let forwards = specialized
        .program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| name.starts_with("fwd"))
        .collect::<Vec<_>>();
    assert_eq!(forwards, ["fwd$REMOVED$ARG$mono"]);
    let call = instructions(&function(&specialized, "fwd$REMOVED$ARG$mono").body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0.starts_with("fa") => {
                Some((func.0.to_string(), args.len()))
            }
            _ => None,
        });
    assert_eq!(call, Some(("fa$REMOVED$ARG$mono".to_string(), 0)));
}

/// A call omitting a removed argument evaluates no default for it, as
/// upstream's rewritten call passes nothing: `ign(1)` evaluates no
/// `$default$ign$s`, whose value's destruction runs no code, while
/// `used(1)` evaluates its own, once, at compile time, and no call of
/// either default function remains.
#[test]
fn a_removed_argument_left_out_evaluates_no_default() {
    let source = "def make() -> Int:\n\
     \x20   print(\"make\")\n\
     \x20   return 4\n\
     @no_inline\n\
     def ign(a: Int, s: Int = make()) -> Int:\n\
     \x20   return a\n\
     @no_inline\n\
     def used(a: Int, s: Int = make()) -> Int:\n\
     \x20   return a + s\n\
     def main() raises:\n\
     \x20   print(ign(1), used(1))\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    assert_eq!(specialized.compile_time_output, "make\n");
    let defaults = instructions(&function(&specialized, "main").body)
        .into_iter()
        .filter(|instruction| {
            matches!(instruction, MirInstr::Call { func, .. } if func.0.starts_with("$default$"))
        })
        .count();
    assert_eq!(defaults, 0);
}

#[test]
fn a_nested_body_ignoring_its_argument_is_called_as_its_reduced_generator() {
    let source = "@no_inline\n\
     def apply(f: def(Int) thin -> Int) -> Int:\n\
     \x20   return f(4)\n\
     def outer(k: Int) -> Int:\n\
     \x20   @no_inline\n\
     \x20   def cap(x: Int) {imm k} -> Int:\n\
     \x20       return k + 1\n\
     \x20   @no_inline\n\
     \x20   def ign(x: Int) -> Int:\n\
     \x20       return 3\n\
     \x20   var f = ign\n\
     \x20   return cap(1) + cap(2) + f(5) + apply(ign)\n\
     def main() raises:\n\
     \x20   print(outer(2))\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    let mut nested = specialized
        .program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| name.starts_with("outer$"))
        .collect::<Vec<_>>();
    nested.sort_unstable();
    // `ign` escapes into `apply`, so its full instance stays beside the
    // reduced one its call through `f` names; `cap`, its storage's
    // method, is only called, on that storage, which it takes as its
    // receiver.
    assert_eq!(
        nested,
        [
            "outer$cap$__storage.cap$REMOVED$ARG$mono",
            "outer$ign",
            "outer$ign$REMOVED$ARG"
        ]
    );
    let calls = instructions(&function(&specialized, "outer").body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } => Some((func.0.to_string(), args.len())),
            MirInstr::MethodCall {
                resolved: Some(resolved),
                args,
                ..
            } => Some((resolved.to_string(), args.len())),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        calls,
        [
            ("outer$cap$__storage.cap$REMOVED$ARG$mono".to_string(), 1),
            ("outer$cap$__storage.cap$REMOVED$ARG$mono".to_string(), 1),
            ("outer$ign$REMOVED$ARG".to_string(), 0),
            ("apply".to_string(), 1),
        ]
    );
}

#[test]
fn an_unread_borrowed_pack_leaves_one_reduced_instance_for_every_arity() {
    let source = "@no_inline\n\
     def fw(k: Int, *args: Int) -> Int:\n\
     \x20   return k\n\
     def main() raises:\n\
     \x20   print(fw(1, 2), fw(1, 2, 3))\n";
    let specialized = specialized_with_removed(source, &[]).expect("specialize");
    assert_eq!(
        mojito_mir::mir::verify::verify_concrete(&specialized.program),
        Vec::<String>::new()
    );
    let instances = specialized
        .program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| name.starts_with("fw"))
        .collect::<Vec<_>>();
    assert_eq!(instances, ["fw$REMOVED$ARG"]);
    let calls = instructions(&function(&specialized, "main").body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0.starts_with("fw") => Some(args.len()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(calls, [1, 1]);
}

#[test]
fn conformance_bracket_argument_keys_its_instance_by_the_answer() {
    let source = "def f[c: Bool]():\n\
                  \x20   print(c)\n\
                  \n\
                  struct Plain:\n\
                  \x20   var x: Int\n\
                  \n\
                  \x20   def __init__(out self):\n\
                  \x20       self.x = 1\n\
                  \n\
                  def g[T: AnyType]():\n\
                  \x20   f[conforms_to(T, Copyable)]()\n\
                  \n\
                  def main():\n\
                  \x20   g[Int]()\n\
                  \x20   g[Plain]()\n";
    let specialized = specialized_main(source);
    let mut instances: Vec<&str> = specialized
        .program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| name.starts_with("f$mono"))
        .collect();
    instances.sort_unstable();
    // `Int` conforms and `Plain` does not.
    assert_eq!(instances, ["f$mono$Vfalse", "f$mono$Vtrue"]);
}

#[test]
fn a_closed_origin_mutability_keys_its_struct_instance() {
    let source = "struct Q[mut: Bool, //, origin: Origin[mut=mut]]:\n\
         \x20   var n: Int\n\
         \x20   def __init__(out self, n: Int):\n\
         \x20       self.n = n\n\
         \x20   def h(self) -> Bool:\n\
         \x20       return Self.origin.mut\n\
         def main():\n\
         \x20   var x = 1\n\
         \x20   print(Q[origin_of(x)](4).h())\n\
         \x20   print(Q[ImmAnyOrigin](4).h())\n";
    let specialized = specialized_main(source);
    let instances = |slot: &str| {
        specialized
            .program
            .declarations
            .structs
            .iter()
            .any(|declaration| declaration.name == format!("Q$mono${slot}"))
    };
    assert!(
        instances("Vtrue") && instances("Vfalse"),
        "`Q[True, o]` and `Q[False, o]` are two instances: {:?}",
        specialized
            .program
            .declarations
            .structs
            .iter()
            .map(|declaration| &declaration.name)
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_pointer_mutability_keys_its_member_and_generic_instances() {
    let source = "def show[T: Writable](t: T) -> String:\n\
         \x20   return repr(t)\n\
         def main():\n\
         \x20   var x = 1\n\
         \x20   var p = Pointer(to=x)\n\
         \x20   var q = Pointer(to=x).as_imm()\n\
         \x20   var s = String()\n\
         \x20   p.write_repr_to(s)\n\
         \x20   q.write_repr_to(s)\n\
         \x20   print(s, show(p), show(q))\n";
    let specialized = specialized_main(source);
    let instances = |prefix: &str| {
        let mut names: Vec<&str> = specialized
            .program
            .functions
            .iter()
            .map(|(name, _)| name.as_str())
            .filter(|name| name.starts_with(prefix))
            .collect();
        names.sort_unstable();
        names
    };
    // The member keeps `mut`, which leads its key; the generic instance
    // spells it in the pointer's instance symbol.
    let members = instances("Pointer.write_repr_to");
    assert!(
        members.iter().any(|name| name.contains("$Vtrue$"))
            && members.iter().any(|name| name.contains("$Vfalse$")),
        "`Pointer.write_repr_to` has one instance per mutability: {members:?}"
    );
    assert_eq!(
        instances("show$mono"),
        [
            "show$mono$TPointer$Vfalse$Int",
            "show$mono$TPointer$Vtrue$Int"
        ]
    );
}
