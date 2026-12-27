#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito::CompiledProgram;
use mojito_checked::declaration::TraitDeclaration;
use mojito_dialect::export::{binary_operator, body_removals, ordered_ops};
use mojito_dialect::hlcf::ops::{ComptimeForOp, ComptimeIfOp, IfOp};
use mojito_dialect::kgen::call::{CallIndirectOp, CallOp, CallOpInterface, CallParamOp};
use mojito_dialect::kgen::constant::ParamConstantOp;
use mojito_dialect::kgen::decl::undeclared_signature;
use mojito_dialect::kgen::declared_params::DeclaredParams;
use mojito_dialect::kgen::module::{Callee, KgenModule, struct_decls};
use mojito_dialect::kgen::ops::{ExternGeneratorOp, FuncOp, Signature};
use mojito_dialect::kgen::param::boolean::cond;
use mojito_dialect::kgen::param::domain::spelled_type;
use mojito_dialect::kgen::param::import_param;
use mojito_dialect::kgen::param::struct_value::apply;
use mojito_dialect::kgen::param::value::{PayloadValue, import_value};
use mojito_dialect::kgen::parameter_evaluator::parameter_references;
use mojito_dialect::kgen::pog::{BodyConstraint, ConstraintOwner, import_constraint};
use mojito_dialect::kgen::types::{GeneratorType, PointerType};
use mojito_dialect::lifecycle_rules::StructTable;
use mojito_dialect::lit::ops::TryOp;
use mojito_dialect::lit::origin::OriginPayload;
use mojito_dialect::lit::structs::StructDeclOp;
use mojito_dialect::lit::types::{MetaType, StructType, TraitType};
use mojito_dialect::mojito::lifecycle::PointerDestroyOp;
use mojito_dialect::mojito::slot::{peeled, referent};
use mojito_dialect::pliron::builtin::ops::ModuleOp;
use mojito_dialect::pliron::context::Ptr;
use mojito_dialect::pliron::location::Location;
use mojito_dialect::pliron::op::Op;
use mojito_dialect::pliron::operation::{Operation, verify_operation};
use mojito_dialect::pliron::r#type::Typed;
use mojito_dialect::pliron::value::Value;
use mojito_dialect::pop::memory::{StackAllocationOp, StoreOp};
use mojito_dialect::transforms::ensure_no_parameters::ensure_no_parameters;
use mojito_dialect::transforms::lower_lit_types::module_functions;
use mojito_dialect::type_facts::{erases_an_argument, pointer_or_lit_ref};
use mojito_dialect::types::{PayloadTyArg, dyn_cast, import_ty_args, import_type, isa};
use mojito_types::ct::CtValue;
use mojito_types::origin::{Mutability, Origin, OriginParamId};
use mojito_types::param_expr::ParamContext;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    AddressSpaceSlot, ConstraintOperand, GenericConstraint, OriginKind, Ty, TyArg, TyKind,
};
use std::path::Path;

/// A module of function ops and what it declares: a program's generators,
/// as the elaborator reads them, or the instances it made of them.
struct Program {
    ctx: Context,
    module: ModuleOp,
    /// What the elaboration's compile-time applications wrote.
    compile_time_output: String,
}

impl Program {
    /// The generators of `compiled`, once the passes before the elaborator
    /// have run.
    fn generators(compiled: &CompiledProgram) -> Self {
        let (ctx, module) = compiled
            .module_at(mojito::ModuleStage::Elaborable)
            .expect("the passes before the elaborator run");
        Self::read(ctx, module)
    }

    /// The generators `text`, a module importing no package, spells.
    fn parsed(text: &str) -> Self {
        let mut ctx = registered();
        let module = mojito_dialect::print::parse_module(&mut ctx, text)
            .unwrap_or_else(|error| panic!("{}", error.disp(&ctx)));
        Self::read(ctx, module)
    }

    /// The generators, as the specializer looks one up.
    fn generator_module(&self) -> GeneratorModule<'_> {
        GeneratorModule::of_module(&self.ctx, self.module, None)
            .unwrap_or_else(|error| panic!("{}", error.disp(&self.ctx)))
    }

    /// The specializer of `generators`, this program's, for no target,
    /// behind them the bodies of `package`.
    fn specializer<'a>(
        &self,
        generators: &GeneratorModule<'a>,
        package: Option<&'a PackageBodies>,
    ) -> Specializer<'a> {
        Specializer::new(&self.ctx, generators, package, None)
    }

    fn read(ctx: Context, module: ModuleOp) -> Self {
        verify_operation(module.get_operation(), &ctx)
            .unwrap_or_else(|error| panic!("{}", error.disp(&ctx)));
        Self {
            ctx,
            module,
            compile_time_output: String::new(),
        }
    }

    /// The instances the elaborator makes of these generators from `root`,
    /// the package they import holding `package`. No instance names a
    /// parameter.
    fn elaborate(self, package: Option<&PackageBodies>, root: &str) -> Result<Self, MonoError> {
        let Self {
            mut ctx, module, ..
        } = self;
        let elaborated = crate::native::elaborate::elaborate_module(
            &mut ctx,
            &|_| None,
            None,
            module,
            package,
            &[root.to_string()],
            crate::native::elaborate::ElaboratorOptions {
                target: NativeTarget::host().as_ref(),
                optimize_interpreter: false,
            },
        )
        .and_then(crate::native::elaborate::Elaborated::whole)?;
        let instances = Self::read(ctx, elaborated.module);
        ensure_no_parameters(&instances.ctx, instances.module)
            .unwrap_or_else(|error| panic!("{}", error.disp(&instances.ctx)));
        Ok(Self {
            compile_time_output: elaborated.compile_time_output,
            ..instances
        })
    }

    /// Each function and its name, in the module's order.
    fn functions(&self) -> Vec<(String, Ptr<Operation>)> {
        module_functions(&self.ctx, self.module)
            .into_iter()
            .map(|op| {
                let signature = Signature::of(&self.ctx, op)
                    .unwrap_or_else(|error| panic!("{}", error.disp(&self.ctx)));
                (signature.symbol, op)
            })
            .collect()
    }

    /// The names of the functions `named` holds of, sorted.
    fn names(&self, named: impl Fn(&str) -> bool) -> Vec<String> {
        let mut names: Vec<String> = self
            .functions()
            .into_iter()
            .map(|(name, _)| name)
            .filter(|name| named(name))
            .collect();
        names.sort();
        names
    }

    /// The names of `template`'s instances, sorted.
    fn instances(&self, template: &str) -> Vec<String> {
        self.names(|name| {
            name.strip_prefix(template)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('$'))
        })
    }

    /// The name of `template`'s one instance.
    fn instance(&self, template: &str) -> String {
        let instances = self.instances(template);
        let [instance] = instances.as_slice() else {
            panic!("`{template}` has one instance: {instances:?}");
        };
        instance.clone()
    }

    fn defines(&self, name: &str) -> bool {
        self.functions().iter().any(|(known, _)| known == name)
    }

    fn function(&self, name: &str) -> Ptr<Operation> {
        self.functions()
            .into_iter()
            .find_map(|(known, op)| (known == name).then_some(op))
            .unwrap_or_else(|| panic!("no `{name}`: {:?}", self.names(|_| true)))
    }

    /// What the function `name`'s op declares.
    fn declaration(&self, name: &str) -> Callee {
        Callee::of(&self.ctx, self.function(name))
            .unwrap_or_else(|error| panic!("{}", error.disp(&self.ctx)))
            .unwrap_or_else(|| panic!("`{name}` is declared"))
    }

    /// The `!kgen.generator` a call of the function `name` is typed by.
    fn generator(&self, name: &str) -> GeneratorType {
        dyn_cast::<GeneratorType>(&self.ctx, self.declaration(name).signature)
            .map(|generator| generator.clone())
            .expect("a function's signature is a generator")
    }

    /// The structs the module itself declares, in its order.
    fn structs(&self) -> Vec<(String, StructDeclOp)> {
        struct_decls(&self.ctx, self.module)
            .unwrap_or_else(|error| panic!("{}", error.disp(&self.ctx)))
    }

    /// The module's own declaration of the struct `name`.
    fn structure(&self, name: &str) -> StructDeclOp {
        self.structs()
            .into_iter()
            .find_map(|(known, declaration)| (known == name).then_some(declaration))
            .unwrap_or_else(|| panic!("`{name}` is declared: {:?}", self.struct_names()))
    }

    fn struct_names(&self) -> Vec<String> {
        self.structs().into_iter().map(|(name, _)| name).collect()
    }

    /// The fields of the struct `name`.
    fn fields(&self, name: &str) -> Vec<(String, TypeHandle)> {
        self.structure(name).fields(&self.ctx)
    }

    /// The symbols the struct `declaration` tables for the member `base`:
    /// each overload and instance of it.
    fn members_of(&self, declaration: StructDeclOp, base: &str) -> Vec<String> {
        declaration
            .members(&self.ctx)
            .into_iter()
            .filter(|(member, _)| member.split('$').next() == Some(base))
            .map(|(_, symbol)| symbol)
            .collect()
    }

    /// Each op of type `T` in the function `name`, at any depth.
    fn ops<T: Op>(&self, name: &str) -> Vec<T> {
        ordered_ops(&self.ctx, self.function(name))
            .into_iter()
            .filter_map(|op| Operation::get_op::<T>(op, &self.ctx))
            .collect()
    }

    /// The callee of each `kgen.call` in the function `name`, at any depth,
    /// and how many arguments it passes.
    fn calls(&self, name: &str) -> Vec<(String, usize)> {
        self.ops::<CallOp>(name)
            .into_iter()
            .map(|call| {
                let callee = call.callee(&self.ctx).expect("a call names its callee");
                (callee.symbol, call.arguments(&self.ctx).len())
            })
            .collect()
    }

    /// The callees of `name`'s calls of the method `method`.
    fn method_callees(&self, name: &str, method: &str) -> Vec<String> {
        self.calls(name)
            .into_iter()
            .map(|(callee, _)| callee)
            .filter(|callee| is_method(callee, method))
            .collect()
    }

    /// Each closed constant the function `name` materializes, and the value
    /// that holds it.
    fn constants(&self, name: &str) -> Vec<(PayloadValue, Value)> {
        self.ops::<ParamConstantOp>(name)
            .into_iter()
            .filter_map(|op| {
                let constant = op.constant(&self.ctx).expect("a constant holds its value");
                let value = op.get_operation().deref(&self.ctx).get_result(0);
                Some((constant.closed(&self.ctx)?.clone(), value))
            })
            .collect()
    }

    fn holds_constant(&self, name: &str, constant: &PayloadValue) -> bool {
        self.constants(name)
            .iter()
            .any(|(known, _)| known == constant)
    }

    /// How many ops of the function `name` apply `+`, or call the
    /// `__iadd__` a `+=` is.
    fn additions(&self, name: &str) -> usize {
        let added = ordered_ops(&self.ctx, self.function(name))
            .into_iter()
            .filter(|op| binary_operator(&self.ctx, *op).is_some())
            .count();
        added + self.method_callees(name, "__iadd__").len()
    }

    /// The type `ty` as a diagnostic spells it.
    fn spelled(&self, ty: TypeHandle) -> String {
        spelled_type(&self.ctx, ty)
    }

    /// The type of the value the address or the value `value` holds: a
    /// by-address argument is a `!kgen.pointer` to it.
    fn value_ty(&self, value: Value) -> TypeHandle {
        let ty = value.get_type(&self.ctx);
        dyn_cast::<PointerType>(&self.ctx, ty).map_or(ty, |pointer| pointer.element)
    }

    /// Each of `types` as a diagnostic spells it.
    fn all_spelled(&self, types: &[TypeHandle]) -> Vec<String> {
        types.iter().map(|ty| self.spelled(*ty)).collect()
    }

    /// Whether `ty` is a struct whose template is `template`.
    fn is_struct(&self, ty: TypeHandle, template: &str) -> bool {
        dyn_cast::<StructType>(&self.ctx, ty).is_some_and(|applied| {
            mojito_types::types::struct_template(&applied.symbol) == template
        })
    }

    /// The type of the value each argument of the instance `name` passes.
    fn param_tys(&self, name: &str) -> Vec<TypeHandle> {
        let op = self.function(name);
        let function =
            Operation::get_op::<FuncOp>(op, &self.ctx).expect("an instance is a `kgen.func`");
        function
            .body(&self.ctx)
            .deref(&self.ctx)
            .arguments()
            .map(|argument| self.value_ty(argument))
            .collect()
    }

    /// The type of each value the ops of the function `name` make.
    fn value_tys(&self, name: &str) -> Vec<TypeHandle> {
        ordered_ops(&self.ctx, self.function(name))
            .into_iter()
            .flat_map(|op| op.deref(&self.ctx).results().collect::<Vec<_>>())
            .map(|value| value.get_type(&self.ctx))
            .collect()
    }

    /// The type of the value `allocation`, a `pop.stack_allocation`, holds.
    fn allocated_ty(&self, allocation: StackAllocationOp) -> TypeHandle {
        self.value_ty(allocation.get_operation().deref(&self.ctx).get_result(0))
    }

    /// The types of the values the function `name`'s allocations of the
    /// variable `variable` hold, one per allocation.
    fn named_allocations(&self, name: &str, variable: &str) -> Vec<TypeHandle> {
        self.ops::<StackAllocationOp>(name)
            .into_iter()
            .filter(|op| {
                matches!(op.get_operation().deref(&self.ctx).loc(),
                    Location::Named { name, .. } if name == variable)
            })
            .map(|op| self.allocated_ty(op))
            .collect()
    }

    /// The allocation the address `value` is of, through each op that only
    /// converts it.
    fn allocation(&self, value: Value) -> Option<StackAllocationOp> {
        let op = value.defining_op()?;
        Operation::get_op::<StackAllocationOp>(op, &self.ctx).or_else(|| {
            let mut operands = op.deref(&self.ctx).operands().collect::<Vec<_>>();
            let operand = operands.pop().filter(|_| operands.is_empty())?;
            self.allocation(operand)
        })
    }

    /// The type of the storage a `for` loop of the function `name` keeps
    /// its iterator in, apart from its iterable: the allocation whose
    /// address each `__next__` call receives.
    fn iterator_storage(&self, name: &str) -> TypeHandle {
        self.ops::<CallOp>(name)
            .into_iter()
            .find(|call| {
                call.callee(&self.ctx)
                    .is_some_and(|callee| is_method(&callee.symbol, "__next__"))
            })
            .and_then(|step| self.allocation(*step.arguments(&self.ctx).first()?))
            .map(|allocation| self.allocated_ty(allocation))
            .expect("the loop keeps its iterator in an allocation of its own")
    }
}

/// A context the dialects are registered in.
fn registered() -> Context {
    let mut ctx = Context::new();
    mojito_dialect::register(&mut ctx).expect("register the dialects");
    ctx
}

/// The type `ty` as `ctx` holds it.
fn held(ctx: &Context, ty: &Ty) -> TypeHandle {
    import_type(ctx, ty).expect("the type imports")
}

/// Whether `ty` names the parameter `binder`.
fn names_param(ctx: &Context, ty: TypeHandle, binder: &ParamRef) -> bool {
    parameter_references(ctx, &PayloadTyArg::Ty(ty))
        .expect("the replacer lists the type")
        .iter()
        .any(|named| *binder.id.owner == *named.owner && binder.id.slot as u64 == named.slot)
}

/// The attribute a value binder takes of `value`.
fn held_value(ctx: &Context, value: &CtValue) -> ParamKey {
    let value = import_value(ctx, value).expect("the value imports");
    elaborated_constant(ctx, value).expect("a closed value")
}

/// The type `ty` closed under `bindings`.
fn closed_ty(ctx: &Context, ty: &Ty, bindings: &Bindings) -> Result<TypeHandle, MonoError> {
    close_type(ctx, held(ctx, ty), bindings)
}

/// The bindings of the struct `name` applied to `arguments`.
fn struct_bindings(
    ctx: &Context,
    specializer: &Specializer<'_>,
    name: &str,
    arguments: &[TyArg],
) -> Bindings {
    let mut bindings = specializer.base_bindings();
    specializer
        .bind_struct(ctx, name, &held_args(ctx, arguments), &mut bindings)
        .expect("the arguments bind");
    bindings
}

/// The arguments `arguments` as `ctx` holds them.
fn held_args(ctx: &Context, arguments: &[TyArg]) -> Vec<PayloadTyArg> {
    import_ty_args(ctx, arguments).expect("the arguments import")
}

/// `source`, a snippet, compiled.
fn compiled(source: &str) -> CompiledProgram {
    mojito::Compiler::default()
        .with_snippet_module_scope()
        .compile_source(source, Path::new("mono_test.mojo"))
        .unwrap_or_else(|error| panic!("{error}"))
}

/// The instances `compiled` has from `root`.
fn elaborated(compiled: &CompiledProgram, root: &str) -> Result<Program, MonoError> {
    let package = compiled.imported_package().map(|package| &package.bodies);
    Program::generators(compiled).elaborate(package, root)
}

/// The instances `source` has from `main`.
fn specialized_main(source: &str) -> Program {
    elaborated(&compiled(source), "main").expect("the program elaborates")
}

/// The program `source` runs as: its instances once the passes after the
/// elaborator have run.
fn finished_main(source: &str) -> Program {
    let (ctx, module) = compiled(source)
        .module_at(mojito::ModuleStage::Concrete)
        .unwrap_or_else(|error| panic!("{error}"));
    Program::read(ctx, module)
}

/// Whether the function `callee` is a method `method`, an overload or an
/// instance of it included.
fn is_method(callee: &str, method: &str) -> bool {
    mojito_symbol::symbol::split_method_symbol(callee)
        .is_some_and(|(_, member)| member.split('$').next() == Some(method))
}

fn test_binder(name: &str) -> ParamRef {
    ParamRef {
        id: mojito_types::param_expr::ParamId::new(&format!("$test:{name}"), 0),
        name: name.into(),
    }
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
    let iterator = specialized.iterator_storage("main");
    assert!(
        specialized.is_struct(iterator, "RangeIter"),
        "the split iterator storage must be typed by its `__iter__`: {}",
        specialized.spelled(iterator)
    );
    for method in ["__iter__", "__next__"] {
        let callees = specialized.method_callees("main", method);
        assert!(!callees.is_empty(), "the loop calls its `{method}`");
        for callee in callees {
            assert!(
                specialized.defines(&callee),
                "`{method}` `{callee}` must name a specialized function"
            );
        }
    }
}

#[test]
fn raising_range_iteration_types_the_slot_and_reaches_its_operations() {
    let specialized = specialized_main("def main():\n    for x in range(3):\n        print(x)\n");
    let iterator = specialized.iterator_storage("main");
    assert!(
        isa::<StructType>(&specialized.ctx, iterator),
        "the range iterator storage must be struct-typed: {}",
        specialized.spelled(iterator)
    );
    // A `__next__` call the loop's `try` holds names its instance.
    assert!(
        !specialized.ops::<TryOp>("main").is_empty(),
        "range iteration steps inside a `try`"
    );
    let steps = specialized.method_callees("main", "__next__");
    assert!(!steps.is_empty(), "the loop steps its iterator");
    for target in steps {
        assert!(
            specialized.defines(&target),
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
    let first_count = specialized.instance("first_count");
    let steps = specialized.method_callees(&first_count, "__iter__");
    assert!(
        !steps.is_empty()
            && !steps
                .iter()
                .any(|step| step.starts_with("__trait_dispatch.")),
        "a dispatch `__iter__` must resolve statically post-mono: {steps:?}"
    );
    let iterator = specialized.iterator_storage(&first_count);
    assert!(
        specialized.is_struct(iterator, "CountIter"),
        "the dispatched iterator storage must be concretely typed: {}",
        specialized.spelled(iterator)
    );
}

#[test]
fn parameterized_associated_type_resolves_from_the_conformer_member() {
    let source = "def count[C: Iterable](items: C) -> Int:\n\
                  \x20   var it = items.__iter__()\n    return 1\n\n\
                  def main():\n    var l: List[Int] = [3, 4, 5]\n    print(count(l))\n";
    let specialized = specialized_main(source);
    let count = specialized.instance("count");
    let its = specialized.named_allocations(&count, "it");
    let [it] = its.as_slice() else {
        panic!("`it` has one allocation, not {}", its.len());
    };
    assert!(
        dyn_cast::<StructType>(&specialized.ctx, *it)
            .is_some_and(|applied| applied.symbol.contains("_ListIter")),
        "`C.IteratorType[o]` must resolve to the List iterator instance: {}",
        specialized.spelled(*it)
    );
}

#[test]
fn dependent_lambda_calls_specialize_once_per_index_and_element_type() {
    let source = include_str!("../../../../../assets/ok/lambda_generic_comptime.mojo");
    let specialized = specialized_main(source);
    let lambda_instances =
        specialized.names(|name| name.contains("$$lambda$") && name.contains("$mono$"));
    assert!(
        lambda_instances.len() >= 2,
        "explicit and callable-bound lambdas need specialized lifted bodies: {lambda_instances:?}"
    );
    for (name, _) in specialized.functions() {
        assert!(
            specialized.ops::<CallIndirectOp>(&name).is_empty(),
            "`{name}` calls each lambda directly"
        );
    }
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
    let ctx = registered();
    let mut bindings = Bindings::default();
    bind_type(
        &ctx,
        &binder("outer"),
        held(&ctx, &Ty::int()),
        &mut bindings,
    )
    .unwrap();
    bind_type(
        &ctx,
        &binder("contract"),
        held(&ctx, &Ty::bool()),
        &mut bindings,
    )
    .unwrap();
    assert_eq!(
        closed_ty(&ctx, &parameter("outer"), &bindings).unwrap(),
        held(&ctx, &Ty::int())
    );
    assert_eq!(
        closed_ty(&ctx, &parameter("contract"), &bindings).unwrap(),
        held(&ctx, &Ty::bool())
    );
    assert!(closed_ty(&ctx, &parameter("unbound"), &bindings).is_err());
}

#[test]
fn a_binder_keeps_its_first_binding() {
    // A binder has one source, the call's record; a second binding of the
    // same binder (a struct prefix the receiver restates) is not a second
    // answer to reconcile, and the first stands.
    let ctx = registered();
    let mut bindings = Bindings::default();
    for ty in [Ty::int(), Ty::float64()] {
        bind_type(&ctx, &test_binder("T"), held(&ctx, &ty), &mut bindings).unwrap();
    }
    assert_eq!(
        bindings.types.get(&test_binder("T")),
        Some(&held(&ctx, &Ty::int()))
    );
    // A symbolic solution is no binding.
    let parameter = Ty::new(TyKind::Param {
        binder: test_binder("U"),
        bounds: vec![],
        callable_bound: None,
        trait_param: None,
    });
    assert!(
        bind_type(
            &ctx,
            &test_binder("V"),
            held(&ctx, &parameter),
            &mut bindings
        )
        .is_err()
    );
    // A value binder keeps its first value too, unless that was an erased
    // argument, which names no value.
    let mut bindings = Bindings::default();
    let erased = CtValue::RemovedArg;
    for value in [&erased, &CtValue::Int(2), &CtValue::Int(3), &erased] {
        let argument = ParamContext::detached()
            .constant(value.clone())
            .expect("a constant");
        let argument = import_param(&ctx, &argument)
            .expect("the argument imports")
            .0;
        bind_value(&ctx, &test_binder("n"), argument, &mut bindings).unwrap();
    }
    assert_eq!(
        bindings.values.get(&test_binder("n")).copied(),
        Some(held_value(&ctx, &CtValue::Int(2)))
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
    let ctx = registered();
    let mut bindings = Bindings::default();
    let (pattern, receiver) = (held(&ctx, &pattern), held(&ctx, &Ty::bool()));
    super::infer::bind_trait_self(&ctx, pattern, receiver, &mut bindings).unwrap();
    assert_eq!(bindings.types.get(&self_binder), Some(&receiver));
    let mut bindings = Bindings::default();
    let list = Ty::new(TyKind::Struct(
        SymbolRef::new("List"),
        vec![TyArg::Ty(Ty::int())],
    ));
    let list = held(&ctx, &list);
    super::infer::bind_trait_self(&ctx, list, list, &mut bindings).unwrap();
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
        specialized.defines("Box$mono$TInt.__init__"),
        "the constructor instance must materialize under the owner instance: {:?}",
        specialized.names(|_| true)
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
    let finished = finished_main(source);
    let count = finished.instance("count");
    assert_eq!(
        finished.method_callees(&count, "__len__"),
        Vec::<String>::new(),
        "the pack's `__len__` must not stay a method call"
    );
    assert!(
        finished.holds_constant(&count, &PayloadValue::Int(3)),
        "the pack's length must be the constant 3: {:?}",
        finished.constants(&count)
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
    let resolved = specialized.method_callees("main", "__len__");
    assert!(
        !resolved.is_empty(),
        "the `@inline(.always)` library `len` must inline to a resolved `__len__` call"
    );
    for callee in resolved {
        assert!(
            specialized.defines(&callee),
            "the inlined target `{callee}` must be a specialized function"
        );
    }
    let overload = format!("len{}", mojito_symbol::symbol::OV_SEP);
    assert!(
        !specialized
            .calls("main")
            .iter()
            .any(|(callee, _)| callee == "len" || callee.starts_with(&overload)),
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
    let ctx = registered();
    let equivalent = |left: &[(&str, Ty)], right: &[(&str, Ty)]| {
        let [left, right] = [left, right].map(|fields| {
            fields
                .iter()
                .map(|(name, ty)| ((*name).to_string(), held(&ctx, ty)))
                .collect::<Vec<_>>()
        });
        fields_equivalent(&ctx, &left, &right)
    };
    // The `ThinAllocation`/`List` shape: fields differing only behind a
    // pointer are one opaque word and drop inertly — benign to share.
    assert!(equivalent(
        &[("ptr", pointer(Ty::int()))],
        &[("ptr", pointer(Ty::float64()))],
    ));
    // A payload-carrying difference (a struct holding its argument
    // inline) is a genuine layout/lifecycle hazard.
    assert!(!equivalent(
        &[(
            "_storage",
            TyKind::Struct(SymbolRef::new("Inline"), vec![TyArg::Ty(Ty::int())]).into(),
        )],
        &[(
            "_storage",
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
    assert!(equivalent(
        &[(
            "_array",
            pop_array(1, mojito_types::origin::Origin::Static, Ty::int())
        )],
        &[(
            "_array",
            pop_array(1, mojito_types::origin::Origin::Unbound, Ty::int())
        )],
    ));
    assert!(!equivalent(
        &[(
            "_array",
            pop_array(1, mojito_types::origin::Origin::Static, Ty::int())
        )],
        &[(
            "_array",
            pop_array(1, mojito_types::origin::Origin::Static, Ty::float64())
        )],
    ));
    assert!(!equivalent(
        &[(
            "_array",
            pop_array(1, mojito_types::origin::Origin::Static, Ty::int())
        )],
        &[(
            "_array",
            pop_array(2, mojito_types::origin::Origin::Static, Ty::int())
        )],
    ));
    // Field names and non-pointer types stay strict.
    assert!(!equivalent(&[("a", Ty::int())], &[("b", Ty::int())],));
    assert!(!equivalent(&[("a", Ty::int())], &[("a", Ty::float64())],));
}

#[test]
fn substitution_resolves_nested_type_and_value_arguments() {
    let program = Program::generators(&compiled(
        "@fieldwise_init\nstruct Buffer[T: AnyType, n: Int]:\n    var size: Int\n\n    @no_inline\n    def get(self) -> Int:\n        return self.size\n\ndef main():\n    print(Buffer[Int, 1](3).get())\n",
    ));
    let generators = program.generator_module();
    let mut bindings = program.specializer(&generators, None).base_bindings();
    let ctx = &program.ctx;
    bindings
        .types
        .insert(test_binder("T"), held(ctx, &Ty::uint()));
    bindings.values.insert(
        mojito_types::param_expr::ParamRef {
            id: mojito_types::param_expr::ParamId::new("Holder", 1),
            name: "n".into(),
        },
        held_value(ctx, &CtValue::Int(4)),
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
    let substituted = closed_ty(ctx, &ty, &bindings).unwrap();
    let applied = dyn_cast::<StructType>(ctx, substituted).expect("a struct");
    assert!(applied.symbol.contains("$mono$"));
    let expected = [TyArg::Ty(Ty::uint()), TyArg::value(CtValue::Int(4))];
    assert_eq!(applied.args, import_ty_args(ctx, &expected).unwrap());
}

#[test]
fn value_binders_sharing_a_spelling_keep_their_own_solutions() {
    let program = Program::generators(&compiled(
        "@fieldwise_init\nstruct Grid[n: Int, m: Int]:\n    var size: Int\n\n    @no_inline\n    def get(self) -> Int:\n        return self.size\n\ndef main():\n    print(Grid[1, 2](3).get())\n",
    ));
    let generators = program.generator_module();
    let mut bindings = program.specializer(&generators, None).base_bindings();
    let ctx = &program.ctx;
    let binder = |owner: &str| mojito_types::param_expr::ParamRef {
        id: mojito_types::param_expr::ParamId::new(owner, 0),
        name: "n".into(),
    };
    for (owner, value) in [("Grid", 4), ("Grid.resize", 9)] {
        let value = held_value(ctx, &CtValue::Int(value));
        bindings.values.insert(binder(owner), value);
    }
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
    let substituted = closed_ty(ctx, &ty, &bindings).unwrap();
    let applied = dyn_cast::<StructType>(ctx, substituted).expect("a struct");
    let expected = [TyArg::value(CtValue::Int(9)), TyArg::value(CtValue::Int(4))];
    assert_eq!(applied.args, import_ty_args(ctx, &expected).unwrap());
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
            specialized.defines(expected),
            "missing instance `{expected}`: {:?}",
            specialized.names(|_| true)
        );
    }
    let field_ty = |instance: &str| specialized.fields(instance)[0].1;
    for (instance, ty) in [
        ("Pairing$mono$TInt", Ty::int()),
        ("Pairing$mono$TBool", Ty::bool()),
    ] {
        assert_eq!(field_ty(instance), held(&specialized.ctx, &ty));
    }
    assert!(
        !specialized
            .struct_names()
            .iter()
            .any(|name| name == "Pairing"),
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
    let ctx = registered();
    let mut bindings = Bindings::default();
    for solution in [&first, &second] {
        bind_type(&ctx, &test_binder("T"), held(&ctx, solution), &mut bindings).unwrap();
    }
    // The first solution stands; the instance erases its origins at
    // `enqueue`.
    assert_eq!(
        bindings.types.get(&test_binder("T")),
        Some(&held(&ctx, &first))
    );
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
    let total = specialized.instance("total");
    let counts = specialized.instances("count");
    assert_eq!(counts.len(), 2, "one instance per element type: {counts:?}");
    let collector = specialized.named_allocations(&total, "values");
    assert!(
        collector
            .iter()
            .any(|ty| specialized.is_struct(*ty, "VariadicList")),
        "the collector stays the run-time `VariadicList`: {:?}",
        specialized.all_spelled(&collector)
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
    let finished = finished_main(source);
    let writers = finished.names(|name| name.starts_with("Writable.write_to$mono$TPoint"));
    assert!(!writers.is_empty(), "the reflecting `write_to` instance");
    let template_spelled: Vec<String> = finished
        .functions()
        .iter()
        .flat_map(|(name, _)| {
            finished
                .param_tys(name)
                .into_iter()
                .chain(finished.value_tys(name))
                .map(|ty| finished.spelled(ty))
                .filter(|ty| ty.contains("VariadicList["))
                .map(move |ty| format!("{name}: {ty}"))
        })
        .collect();
    assert_eq!(
        template_spelled,
        Vec::<String>::new(),
        "{writers:?} build their field names' `VariadicList` as the instance its \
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
        .compile_source(source, Path::new("mono_test.mojo"))
        .expect("compile tuple subscripts");
    let specialized = elaborated(&compiled, "main").expect("specialize tuple subscripts");
    // A constant index is `Tuple.__getitem_param__`'s compile-time
    // parameter, so each index names its own accessor instance.
    let targets: HashSet<String> = specialized
        .calls("main")
        .into_iter()
        .map(|(callee, _)| callee)
        .filter(|callee| callee.contains("__getitem_param__"))
        .collect();
    assert!(
        targets.len() >= 2,
        "distinct constant indexes must dispatch distinct accessor \
         instances: {targets:?} among {:?}",
        specialized.calls("main")
    );
}

#[test]
fn specialized_programs_verify_over_erased_contracts() {
    // A capturing closure stored in an instance whose element contract
    // erased its environment, and an indirect call through a callable
    // contract over the owner's binder.
    for source in [
        "def main():\n\
         \x20   var k = 3\n\
         \x20   var scaled = [lambda (x: Int) {k} -> Int: x * k]\n\
         \x20   print(scaled[0](2))\n",
        "def main():\n\
         \x20   var values: Array[Int, 2] = [1, 2]\n\
         \x20   values^.deinit_with(lambda (var element: Int): print(element))\n",
    ] {
        specialized_main(source);
    }
}

#[test]
fn an_elaborated_module_names_no_parameter() {
    let source = "struct Box[T: Copyable & Deinitable]:\n\
         \x20   var value: Self.T\n\
         \x20   def __init__(out self, var value: Self.T):\n\
         \x20       self.value = value^\n\
         \x20   def get(self) -> Self.T:\n\
         \x20       return self.value.copy()\n\
         def main():\n\
         \x20   print(Box(3).get())\n";
    let parametric = Program::generators(&compiled(source));
    let refusal = ensure_no_parameters(&parametric.ctx, parametric.module)
        .expect_err("a template's module declares its parameters")
        .disp(&parametric.ctx)
        .to_string();
    assert!(refusal.contains("`Box`: "), "{refusal}");
    let specialized = parametric
        .elaborate(
            compiled(source)
                .imported_package()
                .map(|package| &package.bodies),
            "main",
        )
        .expect("specialize");
    assert_eq!(
        specialized.instances("Box"),
        ["Box$mono$TInt.__init__", "Box$mono$TInt.get"],
        "each method is an instance of its owner's"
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

#[test]
fn discovered_member_its_instance_disproves_is_left_out() {
    let specialized = specialized_main(CONDITIONAL_MEMBERS);
    let nullary = |owner: &str| {
        let name = mojito_symbol::symbol::retarget_method_symbol(&nullary_slot_init(), owner)
            .expect("constructor symbol retargets");
        specialized.defines(&name)
    };
    let owners: Vec<String> = specialized
        .struct_names()
        .into_iter()
        .filter(|name| name.starts_with("Slot$mono"))
        .collect();
    let [with, without] = ["Int", "NoDefault"].map(|argument| {
        owners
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
            .names(|_| true)
            .iter()
            .flat_map(|name| specialized.generator(name).params.body_constraints)
            .all(|constraint| constraint.decl != ConstraintOwner::Function),
        "an instance's clauses are decided"
    );
}

#[test]
fn an_application_that_waits_hides_the_one_its_value_decides_against() {
    // `f() or g()`, which `cond(f(), True, g())` is.
    let mut ctx = registered();
    let symbols = KgenModule::default();
    for name in ["f", "g"] {
        let signature = undeclared_signature(&ctx, name).expect("it has a signature");
        let symbol = name.try_into().expect("it is an identifier");
        let op = ExternGeneratorOp::new(&mut ctx, symbol, &signature).expect("it is a function");
        symbols
            .insert(&ctx, op.get_operation())
            .expect("it carries its symbol");
    }
    let bool_ty = held(&ctx, &Ty::bool());
    let applied = |function: &str| apply(&ctx, function, Vec::new(), bool_ty);
    let holds = ParamAttr::constant(&ctx, bool_ty, PayloadValue::Bool(true)).0;
    let either = cond(&ctx, [applied("f"), holds, applied("g")]).expect("both arms are `Bool`");
    let applications = Rc::new(Applications {
        module: Rc::new(symbols),
        answered: RefCell::default(),
        pending: RefCell::default(),
    });
    let bindings = Bindings {
        applications: Some(Rc::clone(&applications)),
        ..Bindings::default()
    };
    assert!(evaluator::evaluate(&ctx, either, &bindings).is_err());
    let first = ("f".to_string(), Vec::new());
    assert_eq!(applications.pending.take(), std::slice::from_ref(&first));
    applications
        .answered
        .borrow_mut()
        .insert(first, PayloadValue::Bool(true));
    assert_eq!(
        evaluator::evaluate(&ctx, either, &bindings).expect("`f()` decides it"),
        PayloadValue::Bool(true)
    );
    assert!(applications.pending.borrow().is_empty());
}

#[test]
fn a_constant_declared_at_two_types_demands_one_instance() {
    let source = "def width[n: Int]() -> Int:\n\
                  \x20   return n\n\
                  \n\
                  def main():\n\
                  \x20   print(width[3]())\n";
    let program = Program::generators(&compiled(source));
    let generators = program.generator_module();
    let mut specializer = program.specializer(&generators, None);
    let named = ["Movable", "AnyType"].map(|bound| {
        let bound = TraitType::get(&program.ctx, vec![bound.into()]).into();
        let ty = MetaType::get(&program.ctx, bound).into();
        let value = PayloadValue::Type(held(&program.ctx, &Ty::int()));
        let argument = ParamAttr::constant(&program.ctx, ty, value).0;
        specializer
            .enqueue(
                &program.ctx,
                "width",
                Bindings::default(),
                vec![PayloadTyArg::Val(argument)],
            )
            .expect("one instance answers both")
    });
    assert_eq!(named[0], named[1]);
    assert_eq!(specializer.instances.len(), 1);
}

#[test]
fn demanded_member_its_instance_disproves_is_an_error() {
    let program = Program::generators(&compiled(CONDITIONAL_MEMBERS));
    let generators = program.generator_module();
    let mut specializer = program.specializer(&generators, None);
    let available = struct_bindings(&program.ctx, &specializer, "Slot", &[TyArg::Ty(Ty::int())]);
    specializer
        .enqueue(&program.ctx, &nullary_slot_init(), available, Vec::new())
        .expect("`Int` is `Defaultable`");
    let unavailable = struct_bindings(
        &program.ctx,
        &specializer,
        "Slot",
        &[TyArg::Ty(
            TyKind::Struct(SymbolRef::new("NoDefault"), Vec::new()).into(),
        )],
    );
    let error = specializer
        .enqueue(&program.ctx, &nullary_slot_init(), unavailable, Vec::new())
        .unwrap_err();
    assert!(error.construct.contains("unavailable"), "{error}");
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
    let program = Program::generators(&compiled(TRIVIAL_AND_VALUE_MEMBERS));
    let generators = program.generator_module();
    let specializer = program.specializer(&generators, None);
    let cell = |argument: &str, n: i64| {
        let arguments = [
            TyArg::Ty(TyKind::Struct(SymbolRef::new(argument), Vec::new()).into()),
            TyArg::value(CtValue::Int(n)),
        ];
        struct_bindings(&program.ctx, &specializer, "Cell", &arguments)
    };
    let callee = |member: &str| {
        let callee = specializer.struct_catalog.callee(&program.ctx, member);
        callee.expect("it reads").expect("it is declared")
    };
    let proven = |member: &str, bindings: &Bindings| match specializer.availability(
        &program.ctx,
        callee(member).signature,
        bindings,
    ) {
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
    let elements = [
        Ty::int(),
        TyKind::Struct(SymbolRef::new("Tracked"), Vec::new()).into(),
    ];
    let elements = CtValue::Tuple(elements.map(CtValue::Type).to_vec());
    bindings
        .values
        .insert(pack.clone(), held_value(&program.ctx, &elements));
    // A type parameter bound to a minted instance is the type its template
    // spelling names.
    let boxed = |name: &str, element: Ty| -> Ty {
        TyKind::Struct(SymbolRef::new(name), vec![TyArg::Ty(element)]).into()
    };
    let element = test_binder("T");
    let minted = held(&program.ctx, &boxed("Box$mono$TInt", Ty::int()));
    bindings.types.insert(element.clone(), minted);
    let decide = |clause: GenericConstraint| {
        let mut generator = program.generator("Cell.bits");
        generator.params.body_constraints = vec![BodyConstraint {
            decl: ConstraintOwner::Function,
            constraint: import_constraint(&program.ctx, &clause).expect("the clause imports"),
        }];
        let signature = GeneratorType::get(
            &program.ctx,
            generator.inputs,
            generator.body,
            generator.params,
            generator.decls,
        )
        .into();
        match specializer.availability(&program.ctx, signature, &bindings) {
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
        .compile_source(source, Path::new("mono_test.mojo"))
        .expect("compile conformance program");
    let package = compiled
        .imported_package()
        .map(|package| &package.bodies)
        .expect("the program imports the package");
    let program = Program::generators(&compiled);
    let generators = program.generator_module();
    let specializer = program.specializer(&generators, Some(package));
    let list = Ty::new(TyKind::Struct(
        SymbolRef::new("List"),
        vec![TyArg::Ty(Ty::int())],
    ));
    let book = Ty::new(TyKind::Struct(SymbolRef::new("Book"), Vec::new()));
    let conforms = |ty: &Ty, trait_name: &str| {
        let visiting = availability::Visiting::default();
        specializer.type_conforms(&program.ctx, held(&program.ctx, ty), trait_name, &visiting)
    };
    // The package answered no clause ahead of use: `List` decides
    // `Iterable` from its declared conformances.
    // `Iterable` is the bundled `std.iter` module's trait.
    let iterable = "__module$std$iter$Iterable";
    assert!(
        specializer
            .struct_catalog
            .op("List")
            .expect("the package declares `List`")
            .conformance(&program.ctx, iterable)
            .is_none()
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
    // The template carries the loop as a `hlcf.comptime_for` op; each instance
    // replaces it with one copy of the body per index value, the reads of the
    // index folded, and keeps no loop over the index.
    let source = "def total[n: Int]() -> Int:\n\
         \x20   var sum = 0\n\
         \x20   comptime for i in range(n):\n\
         \x20       sum += i\n\
         \x20   return sum\n\
         def main():\n\
         \x20   print(total[3]())\n";
    let compiled = compiled(source);
    let template = Program::generators(&compiled);
    assert_eq!(template.ops::<ComptimeForOp>("total").len(), 1);
    assert_eq!(template.additions("total"), 1);
    let specialized = elaborated(&compiled, "main").expect("specialize the loop");
    let instance = specialized.instance("total");
    assert_eq!(specialized.ops::<ComptimeForOp>(&instance).len(), 0);
    assert_eq!(
        specialized.additions(&instance),
        3,
        "one body copy per iteration"
    );
    for index in 0..3 {
        assert!(
            specialized.holds_constant(&instance, &PayloadValue::Int(index)),
            "every read of the index folds to its value: {:?}",
            specialized.constants(&instance)
        );
    }
}

#[test]
fn comptime_for_steps_an_iterator_one_copy_per_element() {
    // A loop over a user iterator keeps its `hlcf.comptime_for` op in the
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
    let compiled = compiled(source);
    let template = Program::generators(&compiled);
    assert_eq!(template.ops::<ComptimeForOp>("total").len(), 1);
    let specialized = elaborated(&compiled, "main").expect("specialize the loop");
    let instance = specialized.instance("total");
    assert_eq!(specialized.ops::<ComptimeForOp>(&instance).len(), 0);
    assert_eq!(
        specialized.additions(&instance),
        3,
        "one body copy per element"
    );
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
    let compiled = compiled(source);
    let template = Program::generators(&compiled);
    let loops = template.ops::<ComptimeForOp>("total");
    let [unrolled] = loops.as_slice() else {
        panic!("the template keeps the loop");
    };
    let index = unrolled
        .sequence(&template.ctx)
        .and_then(|sequence| sequence.param_decl.reference())
        .unwrap_or_else(|error| panic!("{}", error.disp(&template.ctx)));
    assert!(
        template
            .named_allocations("total", "v")
            .iter()
            .any(|ty| names_param(&template.ctx, *ty, &index)),
        "the template types `v` over the index"
    );
    let specialized = elaborated(&compiled, "main").expect("specialize the loop");
    let copies = |instance: &str| -> Vec<String> {
        assert!(
            specialized.ops::<ComptimeForOp>(instance).is_empty(),
            "the loop is unrolled"
        );
        let types = specialized.named_allocations(instance, "v");
        assert!(
            types
                .iter()
                .all(|ty| !names_param(&specialized.ctx, *ty, &index)),
            "the template's allocation is retired"
        );
        let mut types: Vec<String> = specialized.all_spelled(&types);
        types.sort();
        types
    };
    let instances = specialized.instances("total");
    let instance = |suffix: &str| {
        instances
            .iter()
            .find(|name| name.ends_with(suffix))
            .unwrap_or_else(|| panic!("no `{suffix}` among {instances:?}"))
    };
    assert_eq!(copies(instance("V3")), ["Int32", "SIMD[DType.int32, 2]"]);
    assert_eq!(copies(instance("V1")), Vec::<String>::new());
}

#[test]
fn comptime_branch_selection_keeps_the_taken_arm() {
    // The template carries the region as a `hlcf.comptime_if` op; each
    // instance keeps the taken arm alone, with the destroy drop elaboration
    // placed in it, and the untaken arm is gone.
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
        .compile_source(source, Path::new("mono_test.mojo"))
        .expect("compile the region");
    let printed = PayloadValue::Str("else".to_string());
    let template = Program::generators(&compiled);
    assert_eq!(template.ops::<ComptimeIfOp>("f").len(), 1);
    assert!(template.holds_constant("f", &printed));
    let specialized = elaborated(&compiled, "main").expect("specialize the region");
    let instance = specialized.instance("f");
    assert_eq!(specialized.ops::<ComptimeIfOp>(&instance).len(), 0);
    assert!(
        !specialized.holds_constant(&instance, &printed),
        "the untaken arm is gone"
    );
    assert_eq!(
        specialized.ops::<IfOp>(&instance).len(),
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
    let instance = specialized.instance("build");
    assert!(
        specialized.ops::<CallParamOp>(&instance).is_empty(),
        "each element construction is written as its type's default"
    );
    assert!(
        specialized.holds_constant(&instance, &PayloadValue::Bool(false)),
        "the `Bool` element constructs as `False`: {:?}",
        specialized.constants(&instance)
    );
}

/// An `Int` or a `UInt8` is the declared `SIMD` struct, whose `copy` is its
/// own member, as a `String`'s is: a copy dispatched through `Copyable` is a
/// call of it.
#[test]
fn a_dispatched_copy_is_the_call_of_the_struct_s_own() {
    let source = "def ident[T: Copyable](x: T) -> T:\n\
                  \x20   var y = x.copy()\n\
                  \x20   return y^\n\
                  \n\
                  def main():\n\
                  \x20   print(ident(3), ident(UInt8(7)), ident(String(\"s\")))\n";
    let specialized = specialized_main(source);
    let instances = specialized.instances("ident");
    assert_eq!(instances.len(), 3, "one instance per argument type");
    for name in instances {
        let owner = if specialized.is_struct(specialized.param_tys(&name)[0], "SIMD") {
            "SIMD"
        } else {
            "String"
        };
        assert_copies_by_its_own(&specialized, &name, owner);
    }
}

#[test]
fn a_dispatched_copy_through_a_reference_is_the_call_of_the_struct_s_own() {
    let source = "def firsts[T: Copyable & Deinitable](*values: T) -> List[T]:\n\
                  \x20   var out = List[T]()\n\
                  \x20   for value in values:\n\
                  \x20       out.append(value.copy())\n\
                  \x20   return out^\n\
                  \n\
                  def main():\n\
                  \x20   print(len(firsts(1, 2)), len(firsts(String(\"x\"))))\n";
    let specialized = specialized_main(source);
    assert_copies_by_its_own(&specialized, "firsts$mono$TInt", "SIMD");
    assert_copies_by_its_own(&specialized, "firsts$mono$TString", "String");
}

/// The function `name` copies its one value by calling the `copy` of the
/// value's struct, `owner`.
fn assert_copies_by_its_own(specialized: &Program, name: &str, owner: &str) {
    let copies = specialized.method_callees(name, "copy");
    let [copy] = copies.as_slice() else {
        panic!("`{name}` copies one value: {copies:?}");
    };
    assert!(
        copy.contains(&format!("{owner}.copy")) && specialized.defines(copy),
        "`{name}` copies a `{owner}` by `{copy}`"
    );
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
        .compile_source(source, Path::new("mono_test.mojo"))
        .expect("compile destroy program");
    let destroys = |program: &Program, name: &str| {
        program
            .ops::<CallParamOp>(name)
            .into_iter()
            .filter_map(|call| call.callee(&program.ctx))
            .filter(|callee| callee.witness_name == TraitDeclaration::deinitializer().dispatch)
            .count()
    };
    let template = Program::generators(&compiled);
    assert_eq!(
        destroys(&template, "kill"),
        1,
        "the template destroys its `T` pointee through `Deinitable`'s witness"
    );
    assert!(
        template.ops::<PointerDestroyOp>("kill").is_empty(),
        "a lowered template holds no storage destroy"
    );
    let specialized = elaborated(&compiled, "main").expect("specialize");
    let instances = specialized.instances("kill");
    assert_eq!(instances.len(), 2, "one instance per element type");
    let mut called = Vec::new();
    for name in instances {
        assert_eq!(
            destroys(&specialized, &name),
            0,
            "{name}: the instance folds the witness"
        );
        assert!(specialized.ops::<PointerDestroyOp>(&name).is_empty());
        called.extend(specialized.method_callees(&name, "__deinit__"));
    }
    assert_eq!(
        called,
        ["Res.__deinit__"],
        "only `Res`'s instance calls a destructor"
    );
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
    let compiled = compiled(source);
    // The construction sits in the `comptime for` and `comptime if` regions.
    let constructions = |program: &Program, name: &str| {
        program
            .ops::<CallParamOp>(name)
            .into_iter()
            .filter_map(|call| call.callee(&program.ctx))
            .filter(|callee| callee.witness_name.contains(".__init__"))
            .count()
    };
    assert_eq!(
        constructions(&Program::generators(&compiled), "describe"),
        1,
        "the template constructs the reflected field type"
    );
    let specialized = elaborated(&compiled, "main").expect("specialize");
    let instance = specialized.instance("describe");
    assert_eq!(
        constructions(&specialized, &instance),
        0,
        "each copy's construction is written as its field type's default"
    );
    assert!(
        specialized.calls(&instance).iter().any(|(callee, _)| {
            mojito_symbol::symbol::lifecycle_constructor(callee) == Some(("Zero", "__init__"))
        }),
        "the `Zero` field constructs through the `__init__` its `Defaultable` witness names"
    );
    assert!(
        specialized.holds_constant(&instance, &PayloadValue::Float(0.0_f64.to_bits())),
        "the `Float64` field constructs as `0.0`: {:?}",
        specialized.constants(&instance)
    );
}

#[test]
fn a_struct_pack_binds_element_by_element_or_whole() {
    let program = Program::generators(&compiled(
        "@fieldwise_init\nstruct Row[*Ts: AnyType]:\n    var size: Int\n\n    @no_inline\n    def get(self) -> Int:\n        return self.size\n\ndef main():\n    print(Row[Int](3).get())\n",
    ));
    let generators = program.generator_module();
    let specializer = program.specializer(&generators, None);
    let ctx = &program.ctx;
    let generic = specializer.struct_catalog.params(ctx, "Row");
    let generic = generic.expect("`Row` declares its pack");
    let pack = DeclaredParams::new(ctx, &generic).params()[0].reference();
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
        let bindings = struct_bindings(ctx, &specializer, "Row", &arguments);
        assert_eq!(
            bindings.values.get(&pack).copied(),
            Some(held_value(ctx, &expected))
        );
        assert_eq!(
            bindings.types.get(&pack),
            Some(&held(ctx, &Ty::new(TyKind::RuntimePack(elements.clone()))))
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
    // An export is a root of the program's own elaboration, which would
    // refuse it whole, so each function is elaborated apart here.
    let compiled = mojito::Compiler::default()
        .with_snippet_module_scope()
        .with_exports(["reaches"])
        .compile_source(FAILED_INSTANCE, Path::new("mono_test.mojo"))
        .expect("the check accepts every instance");
    elaborated(&compiled, "main").expect("`main` reaches no failed instance");
    let error = elaborated(&compiled, "reaches")
        .map(|_| ())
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
    let instance = specialized.instance("g");
    let constants = specialized.constants(&instance);
    let value = constants
        .iter()
        .find_map(|(constant, value)| match constant {
            PayloadValue::Tuple(elements)
                if matches!(elements.as_slice(),
                    [PayloadValue::Int(1), PayloadValue::Str(text)] if text == "a") =>
            {
                Some(*value)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("the parameter's value is one constant: {constants:?}"));
    let stored: Vec<TypeHandle> = specialized
        .ops::<StoreOp>(&instance)
        .into_iter()
        .filter_map(|store| {
            let operands: Vec<Value> = store
                .get_operation()
                .deref(&specialized.ctx)
                .operands()
                .collect();
            let [_, address] = *operands.as_slice() else {
                return None;
            };
            operands.contains(&value).then_some(address)
        })
        .filter_map(|address| specialized.allocation(address))
        .map(|allocation| specialized.allocated_ty(allocation))
        .collect();
    assert!(
        matches!(stored.as_slice(), [ty] if specialized.is_struct(*ty, "Tuple")),
        "the instance stores the value into the parameter's allocation: {:?}",
        specialized.all_spelled(&stored)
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
    let instance = specialized.instance("invoke");
    let calls = specialized.calls(&instance);
    assert!(
        calls
            .iter()
            .any(|(callee, _)| callee.contains("$__storage.__call__")),
        "the call through the binder is the witness's method call: {calls:?}"
    );
    assert!(
        specialized.ops::<CallIndirectOp>(&instance).is_empty(),
        "no indirect call survives"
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
    assert!(
        specialized.ops::<CallIndirectOp>("main").is_empty(),
        "no indirect call survives"
    );
    let calls = specialized.calls("main");
    for prefix in ["S.get", "S.gen$", "P$mono$TInt.get", "S.take"] {
        assert!(
            calls
                .iter()
                .any(|(callee, passed)| callee.starts_with(prefix) && *passed == 1),
            "`{prefix}` is called directly with its receiver: {calls:?}"
        );
    }
    let take = specialized
        .ops::<CallOp>("main")
        .into_iter()
        .find(|call| {
            call.callee(&specialized.ctx)
                .is_some_and(|callee| callee.symbol.starts_with("S.take"))
        })
        .expect("`S.take` is called directly");
    let receiver = take.arguments(&specialized.ctx)[0].get_type(&specialized.ctx);
    assert!(
        referent(&specialized.ctx, receiver).is_some(),
        "the `deinit` receiver is passed by its storage: {}",
        specialized.spelled(receiver)
    );
}

/// Every struct origin argument each of `types` carries, at any depth.
fn struct_origins<'c>(ctx: &'c Context, types: &[TypeHandle]) -> Vec<&'c OriginPayload> {
    types
        .iter()
        .flat_map(|&ty| {
            let held = referent(ctx, ty).or_else(|| Some(pointer_or_lit_ref(ctx, ty)?.referent));
            if let Some(held) = held {
                return struct_origins(ctx, &[held]);
            }
            let applied = dyn_cast::<StructType>(ctx, ty);
            applied.map_or_default(|applied| {
                applied
                    .args
                    .iter()
                    .flat_map(|argument| match argument {
                        PayloadTyArg::Ty(inner) => struct_origins(ctx, &[*inner]),
                        PayloadTyArg::Origin { origin, .. } => vec![origin.get(ctx)],
                        PayloadTyArg::Val(_) => Vec::new(),
                    })
                    .collect()
            })
        })
        .collect()
}

#[test]
fn an_instance_binds_origin_erased_types() {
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
    let param_tys = |specialized: &Program, template: &str| {
        specialized.param_tys(&specialized.instance(template))
    };
    // The text of each type the one instance of `template` names, its
    // parameters' first.
    let types = |specialized: &Program, template: &str| -> Vec<String> {
        param_tys(specialized, template)
            .into_iter()
            .chain(specialized.value_tys(&specialized.instance(template)))
            .map(|ty| ty.disp(&specialized.ctx).to_string())
            .collect()
    };
    let first_run = specialized_main(source);
    let keep = param_tys(&first_run, "keep");
    let origins = struct_origins(&first_run.ctx, &keep);
    assert!(
        !origins.is_empty()
            && origins
                .iter()
                .all(|origin| matches!(origin, OriginPayload::Unbound)),
        "`keep`'s bound `T` carries no caller origin: {:?}",
        first_run.all_spelled(&keep)
    );
    let first = param_tys(&first_run, "first");
    assert!(
        struct_origins(&first_run.ctx, &first)
            .iter()
            .any(|origin| matches!(origin, OriginPayload::Binder(_))),
        "`first` keeps its own origin binder: {:?}",
        first_run.all_spelled(&first)
    );
    let second_run = specialized_main(source);
    for template in ["keep", "first"] {
        assert_eq!(types(&first_run, template), types(&second_run, template));
    }
}

#[test]
fn a_method_instance_s_self_keeps_its_owner_s_origin_binders() {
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
    let names = specialized.names(|name| name.starts_with("View") && name.contains("same"));
    let [name] = names.as_slice() else {
        panic!("one `same` instance: {names:?}");
    };
    let mut types = specialized.param_tys(name);
    types.push(specialized.declaration(name).results.returned);
    let origins = struct_origins(&specialized.ctx, &types);
    assert!(
        !origins.is_empty()
            && origins
                .iter()
                .all(|origin| matches!(origin, OriginPayload::Binder(_))),
        "`same`'s `Self` keeps `View`'s own origin binder: {origins:?}"
    );
}

/// The instances `source` has from `main`, whose generator `function`
/// `remove-unused-params` removed the parameter `removed` from.
fn specialized_with_removed(source: &str, function: &str, removed: &str) -> Program {
    let compiled = compiled(source);
    let generators = Program::generators(&compiled);
    let (_, removals) = body_removals(&generators.ctx, generators.function(function));
    let generator = generators.generator(function);
    let id = DeclaredParams::new(&generators.ctx, &generator)
        .params()
        .iter()
        .find(|param| param.pog.name == removed)
        .unwrap_or_else(|| panic!("`{function}` declares `{removed}`"))
        .param_id();
    assert!(
        removals.contains(&id),
        "`{function}` removed `{removed}`: {removals:?}"
    );
    let package = compiled.imported_package().map(|package| &package.bodies);
    generators
        .elaborate(package, "main")
        .expect("the program elaborates")
}

#[test]
fn a_direct_call_takes_the_clone_made_of_a_generator_that_removed_an_argument() {
    let generators = Program::parsed(include_str!("tests/removed_argument.mlir"));
    let clone = mojito_symbol::symbol::removed_argument_symbol("first");
    assert!(!generators.defines(&clone), "the pass made no clone");
    let headers = generators.generator_module().headers(&generators.ctx);
    let header = &headers["first"];
    assert_eq!((header.n_params, &*header.removed_args), (2, &[1][..]));

    let specialized = generators
        .elaborate(None, "main")
        .expect("elaborate the clone");
    assert_eq!(specialized.param_tys(&clone).len(), 1);
    assert_eq!(specialized.calls("main"), [(clone, 1)]);
}

/// The instances of `template` the concrete `main` calls, in call order.
fn main_callees(program: &Program, template: &str) -> Vec<String> {
    program
        .calls("main")
        .into_iter()
        .map(|(callee, _)| callee)
        .filter(|callee| callee.starts_with(&format!("{template}$mono")))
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
    // `remove-unused-params` removes `n`: `Box` lays out an `Int` whatever
    // `n` is.
    let specialized = specialized_with_removed(BOX_SOURCE, "fb", "n");
    let callees = main_callees(&specialized, "fb");
    assert_eq!(callees, ["fb$mono", "fb$mono"], "one `fb` for both boxes");
    let erased: Ty = TyKind::Struct(
        SymbolRef::new("Box$mono$V$5fREMOVED$5fARG"),
        vec![TyArg::value(CtValue::RemovedArg)],
    )
    .into();
    let ctx = &specialized.ctx;
    assert_eq!(specialized.param_tys("fb$mono"), [held(ctx, &erased)]);
    let fields = specialized.fields("Box$mono$V$5fREMOVED$5fARG");
    assert_eq!(fields, [("v".to_string(), held(ctx, &Ty::int()))]);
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
    let specialized = specialized_with_removed(source, "fp", "b");
    let callees = main_callees(&specialized, "fp");
    assert_eq!(callees.len(), 3);
    assert_eq!(callees[0], callees[1], "`b` is erased: {callees:?}");
    assert_ne!(callees[0], callees[2], "`a` is kept: {callees:?}");
}

#[test]
fn an_erased_struct_whose_layout_reads_the_removed_parameter_is_an_error() {
    let error = Program::parsed(include_str!("tests/erased_layout.mlir"))
        .elaborate(None, "main")
        .map(|_| ())
        .expect_err("`Arr`'s layout needs `n`");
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
    let specialized = specialized_with_removed(source, "fpb", "T");
    assert_eq!(main_callees(&specialized, "fpb"), ["fpb$mono", "fpb$mono"]);
    let erased = specialized
        .struct_names()
        .into_iter()
        .find(|name| {
            mojito_types::types::struct_template(name) == "PtrBox" && name.contains("REMOVED")
        })
        .expect("the erased instance is declared");
    let ctx = &specialized.ctx;
    let fields: Vec<TypeHandle> = specialized
        .fields(&erased)
        .into_iter()
        .map(|(_, ty)| ty)
        .collect();
    let [k, p] = fields.as_slice() else {
        panic!(
            "`PtrBox` has two fields: {:?}",
            specialized.all_spelled(&fields)
        );
    };
    assert_eq!(*k, held(ctx, &Ty::int()));
    assert_eq!(
        pointer_or_lit_ref(ctx, *p).map(|pointer| pointer.referent),
        Some(held(ctx, &Ty::none())),
        "the pointer field points to `None`: {}",
        specialized.spelled(*p)
    );
}

/// One instance serves every origin its struct is applied to, and the fields a
/// teardown reads of a type have the origins that type gives, wherever its
/// arguments hold them.
#[test]
fn a_type_s_fields_have_its_own_origins() {
    let source = "struct View[mut: Bool, //, T: Copyable & Deinitable, o: Origin[mut=mut]](Copyable):\n\
         \x20   var p: Pointer[Self.T, Self.o]\n\
         \x20   def __init__(out self, p: Pointer[Self.T, Self.o]):\n\
         \x20       self.p = p\n\
         def main():\n\
         \x20   var x = 3\n\
         \x20   print(View(Pointer(to=x)).p[])\n";
    let Program {
        mut ctx, module, ..
    } = Program::generators(&compiled(source));
    let generators = GeneratorModule::of_module(&ctx, module, None).expect("the module reads");
    let mut specializer = Specializer::new(&ctx, &generators, None, None);
    let pointer = |origin: u32, pointee: Ty| {
        Ty::pointer(
            pointee,
            Origin::Param(OriginParamId(origin)),
            &Mutability::Immutable,
            AddressSpaceSlot::GENERIC,
        )
    };
    // `View[Pointer[Int, inner], outer]`, and the type of its field.
    let [first, second] = [(3, 7), (7, 3)].map(|(inner, outer)| {
        let argument = pointer(inner, Ty::int());
        // `o`, and the MLIR origin declared beside it.
        let origin = TyArg::Origin(Origin::Param(OriginParamId(outer)), OriginKind::Origin);
        let arguments = vec![
            TyArg::value(CtValue::Bool(false)),
            origin.clone(),
            TyArg::Ty(argument.clone()),
            origin,
        ];
        let view = Ty::from(TyKind::Struct(
            SymbolRef::new("View$mono$TPointer$Vfalse$Int"),
            arguments,
        ));
        [view, pointer(outer, argument)].map(|ty| held(&ctx, &ty))
    });
    specializer
        .discover_struct_stack(&mut ctx, "main", vec![(first[0], true)])
        .map_err(|(error, _)| error)
        .expect("the instance is declared");
    for [view, field] in [first, second] {
        let fields = specializer.declared_fields(&ctx, view).expect("closed");
        assert_eq!(
            fields
                .iter()
                .map(|ty| ty.disp(&ctx).to_string())
                .collect::<Vec<_>>(),
            [field.disp(&ctx).to_string()]
        );
    }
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
    let specialized = specialized_with_removed(source, "fl", "n");
    assert_eq!(main_callees(&specialized, "fl"), ["fl$mono", "fl$mono"]);
    let params = specialized.param_tys("fl$mono");
    let [param] = params.as_slice() else {
        panic!("`fl` takes one parameter");
    };
    let ctx = &specialized.ctx;
    let list = peeled(ctx, *param);
    let element = dyn_cast::<StructType>(ctx, list).and_then(|list| match list.args.first() {
        Some(PayloadTyArg::Ty(element)) => Some(*element),
        _ => None,
    });
    assert!(
        specialized.is_struct(list, "List")
            && element.is_some_and(|element| {
                dyn_cast::<StructType>(ctx, element)
                    .is_some_and(|element| element.symbol == "Box$mono$V$5fREMOVED$5fARG")
            }),
        "the list keeps its element type and erases the box's argument: {}",
        specialized.spelled(*param)
    );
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
    let specialized = specialized_main(source);
    assert_eq!(specialized.instances("Box.get"), ["Box.get$mono"]);
    let params = specialized.param_tys("Box.get$mono");
    let [receiver] = params.as_slice() else {
        panic!("`get` takes its receiver");
    };
    assert!(
        erases_an_argument(&specialized.ctx, peeled(&specialized.ctx, *receiver)),
        "the receiver erases `n`: {}",
        specialized.spelled(*receiver)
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
    let specialized = specialized_main(source);
    assert_eq!(specialized.instances("SBox.take"), ["SBox.take$mono"]);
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
    let specialized = specialized_main(source);
    for template in ["fg", "fsub", "fop", "finv", "NBox.twice"] {
        assert_eq!(
            specialized.instances(template),
            [format!("{template}$mono")]
        );
    }
    assert_eq!(
        specialized.instances("fneg"),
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
    let specialized = specialized_main(source);
    assert_eq!(specialized.instances("fit"), ["fit$mono"]);
    assert_eq!(specialized.instances("ft"), ["ft$mono"]);
    assert_eq!(specialized.instances("TBox.again"), ["TBox.again$mono"]);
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
    let specialized = specialized_main(&copy_constructed_box_source(true));
    let instances = member_instances(&specialized, "CBox", "__copyinit__");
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
    let specialized = specialized_main(source);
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
        let name = table_name(&specialized, &ty).expect("a closed SIMD names one");
        let table = specialized.members_of(specialized.structure(&name), member);
        let [instance] = table.as_slice() else {
            panic!("`{name}` tables one `{member}`, got {table:?}");
        };
        let params = specialized.param_tys(instance);
        let written = peeled(&specialized.ctx, params[1]);
        let written = dyn_cast::<StructType>(&specialized.ctx, written)
            .map(|written| mojito_types::types::struct_template(&written.symbol).to_string())
            .expect("the writer is a struct");
        assert_eq!(
            written.rsplit('$').next(),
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
    let specialized = specialized_main(source);
    let mut instances = HashSet::new();
    for text in ["hi", "a(b", "a)b"] {
        let ty = Ty::string_literal_of(text);
        let name = table_name(&specialized, &ty).expect("a known text names one");
        // The field-less receiver is an unused argument, so each call names
        // its member's reduced generator under the text's own instance.
        let member = format!("{name}.write_repr_to");
        let named = specialized
            .names(|function| function.starts_with(&member) && function.contains("$REMOVED$ARG"));
        let [instance] = named.as_slice() else {
            panic!("`{name}` has one `write_repr_to` instance, got {named:?}");
        };
        // An instance the program declares tables that member.
        if specialized.struct_names().contains(&name) {
            assert!(
                specialized.fields(&name).is_empty(),
                "`{name}` is field-less"
            );
            assert!(
                specialized
                    .members_of(specialized.structure(&name), "write_repr_to")
                    .iter()
                    .all(|symbol| symbol == instance),
                "`{name}` tables its own `write_repr_to`"
            );
        }
        instances.insert(instance.clone());
    }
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
    let specialized = specialized_main(source);
    let ty = mojito_types::types::canonical_simd_ty(mojito_ast::ast::Dtype::Int32, 1);
    let name = table_name(&specialized, &ty).expect("a closed SIMD names one");
    assert_eq!(
        specialized.fields(&name),
        [(
            mojito_types::ct::MLIR_VALUE_FIELD.to_string(),
            held(
                &specialized.ctx,
                &mojito_types::types::kgen_simd_ty(mojito_ast::ast::Dtype::Int32, 1)
            )
        )]
    );
}

/// The struct declaration whose member table a value of type `ty` is read
/// through.
fn table_name(specialized: &Program, ty: &Ty) -> Option<String> {
    let ty = import_type(&specialized.ctx, ty).expect("imports");
    mojito_dialect::mangling::member_table_name(&specialized.ctx, ty)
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
    let specialized = specialized_main(source);
    assert_eq!(member_instances(&specialized, owner, member), [instance]);
    for argument in ["V1", "V2"] {
        let name = format!("{owner}$mono${argument}");
        assert_eq!(
            specialized.members_of(specialized.structure(&name), member),
            table,
            "`{name}`'s member table"
        );
    }
}

/// The concrete instances of `owner`'s method `member`, owner-less or
/// owned by one of `owner`'s instances, sorted.
fn member_instances(specialized: &Program, owner: &str, member: &str) -> Vec<String> {
    specialized.names(|name| {
        mojito_symbol::symbol::split_method_symbol(name).is_some_and(|(of, method)| {
            (of == owner || of.starts_with(&format!("{owner}$mono$")))
                && method.split('$').next() == Some(member)
        })
    })
}

/// The callees of `main`'s calls of functions whose names start with
/// `prefix`, in call order.
fn main_calls_of(specialized: &Program, prefix: &str) -> Vec<String> {
    specialized
        .calls("main")
        .into_iter()
        .map(|(callee, _)| callee)
        .filter(|callee| callee.starts_with(prefix))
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
    let specialized = specialized_main(&constructed_box_source(false));
    assert_eq!(
        member_instances(&specialized, "Box", "__init__"),
        ["Box.__init__$mono"]
    );
    assert_eq!(
        main_calls_of(&specialized, "Box"),
        ["Box.__init__$mono", "Box.__init__$mono"]
    );
}

#[test]
fn a_constructor_that_reads_its_struct_parameter_keeps_one_instance_per_struct_instance() {
    let specialized = specialized_main(&constructed_box_source(true));
    let instances = member_instances(&specialized, "Box", "__init__");
    assert_eq!(instances, ["Box$mono$V1.__init__", "Box$mono$V2.__init__"]);
    assert_eq!(
        main_calls_of(&specialized, "Box"),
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
    let specialized = specialized_main(source);
    assert_eq!(specialized.param_tys("g").len(), 1);
    assert_eq!(specialized.param_tys("g$REMOVED$ARG").len(), 0);
    assert!(
        specialized
            .calls("main")
            .contains(&("g$REMOVED$ARG".to_string(), 0)),
        "the direct call passes no argument"
    );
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
    let specialized = specialized_main(source);
    let name = "Grid.k3$REMOVED$ARG$mono";
    assert_eq!(specialized.param_tys(name).len(), 0);
    assert!(specialized.declaration(name).operands.receiver.is_none());
    let calls = calls_of(&specialized, "main", "Grid.k3");
    assert_eq!(
        calls,
        [(name.to_string(), 0), (name.to_string(), 0)],
        "each call passes no receiver"
    );
}

/// The calls the function `caller` makes of functions whose names contain
/// `part`, each with how many arguments it passes, in call order.
fn calls_of(specialized: &Program, caller: &str, part: &str) -> Vec<(String, usize)> {
    let mut calls = specialized.calls(caller);
    calls.retain(|(callee, _)| callee.contains(part));
    calls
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
    let specialized = specialized_main(source);
    assert_eq!(
        specialized.names(|name| name.contains("G.__add__")),
        ["G.__add__$REMOVED$ARG$mono"]
    );
    let entries: Vec<String> = specialized
        .structs()
        .into_iter()
        .flat_map(|(_, declaration)| declaration.members(&specialized.ctx))
        .map(|(_, symbol)| symbol)
        .filter(|symbol| symbol.contains("$REMOVED$ARG"))
        .collect();
    assert_eq!(entries, Vec::<String>::new());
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
    let specialized = specialized_main(source);
    assert_eq!(
        specialized.names(|name| name.contains("L.__len__")),
        ["L.__len__$REMOVED$ARG$mono"]
    );
    assert_eq!(
        specialized.names(|name| name.contains("L.__eq__")),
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
    let specialized = specialized_main(source);
    assert_eq!(
        calls_of(&specialized, "main", "__setitem__"),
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
    let specialized = specialized_main(source);
    let name = "Arr.__getitem__$REMOVED$ARG$mono";
    assert_eq!(
        specialized.names(|name| name.contains("Arr.__getitem__")),
        [name]
    );
    assert_eq!(
        calls_of(&specialized, "main", "__getitem__"),
        [(name.to_string(), 1), (name.to_string(), 1)],
        "each read calls the accessor with its index"
    );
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
    let specialized = specialized_main(source);
    let calls = calls_of(&specialized, "main", "item__")
        .into_iter()
        .map(|(callee, passed)| {
            let method = callee.split('$').next().unwrap_or(&callee);
            (method.to_string(), passed)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        calls,
        [
            ("G.__setitem__".to_string(), 3),
            ("G.__getitem__".to_string(), 2),
            ("G.__getitem__".to_string(), 3),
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
    let specialized = specialized_main(source);
    let instances = specialized.names(|name| name.contains("W.write_to"));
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
    let specialized = specialized_main(source);
    assert_eq!(specialized.instances("fwd"), ["fwd$REMOVED$ARG$mono"]);
    assert_eq!(
        calls_of(&specialized, "fwd$REMOVED$ARG$mono", "fa"),
        [("fa$REMOVED$ARG$mono".to_string(), 0)]
    );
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
    let specialized = specialized_main(source);
    assert_eq!(specialized.compile_time_output, "make\n");
    assert_eq!(calls_of(&specialized, "main", "$default$"), []);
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
    let specialized = specialized_main(source);
    // `ign` escapes into `apply`, so its full instance stays beside the
    // reduced one its call through `f` names; `cap`, its storage's
    // method, is only called, on that storage, which it takes as its
    // receiver.
    assert_eq!(
        specialized.names(|name| name.starts_with("outer$")),
        [
            "outer$cap$__storage.cap$REMOVED$ARG$mono",
            "outer$ign",
            "outer$ign$REMOVED$ARG"
        ]
    );
    assert_eq!(
        specialized.calls("outer"),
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
    let specialized = specialized_main(source);
    let name = "fw$REMOVED$ARG";
    assert_eq!(specialized.instances("fw"), [name]);
    assert_eq!(
        calls_of(&specialized, "main", "fw"),
        [(name.to_string(), 1), (name.to_string(), 1)]
    );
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
    // `Int` conforms and `Plain` does not.
    assert_eq!(
        specialized.instances("f"),
        ["f$mono$Vfalse", "f$mono$Vtrue"]
    );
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
    let structs = specialized.struct_names();
    assert!(
        ["Q$mono$Vtrue", "Q$mono$Vfalse"]
            .iter()
            .all(|instance| structs.iter().any(|name| name == instance)),
        "`Q[True, o]` and `Q[False, o]` are two instances: {structs:?}"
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
    // The member keeps `mut`, which leads its key; the generic instance
    // spells it in the pointer's instance symbol.
    let members = specialized.instances("Pointer.write_repr_to");
    assert!(
        members.iter().any(|name| name.contains("$Vtrue$"))
            && members.iter().any(|name| name.contains("$Vfalse$")),
        "`Pointer.write_repr_to` has one instance per mutability: {members:?}"
    );
    assert_eq!(
        specialized.instances("show"),
        [
            "show$mono$TPointer$Vfalse$Int",
            "show$mono$TPointer$Vtrue$Int"
        ]
    );
}
