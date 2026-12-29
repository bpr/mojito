//! Replacement over handles gives what the check's copies give.

use super::*;

use std::collections::HashMap;

use mojito_types::ct::MLIR_VALUE_FIELD;
use mojito_types::origin::{ElementIndex, Mutability, OriginParamId, OriginSeg, RefTy};
use mojito_types::param_expr::ParamBindings;
use mojito_types::types::{
    AddressSpaceSlot, CallableDefault, LitOriginMut, OriginMutability, is_symbolic,
    replace_parameters, substitute,
};
use pliron::builtin::types::FP64Type;

use crate::kgen::parameter_evaluator::{ParameterEvaluator, parameter_references};
use crate::kgen::parameter_replacer::{ParameterReplacer, Replacing};
use crate::lit::origin::recast;
use crate::lit::types::OriginMutSlot;
use crate::types::{PayloadAddressSpace, PayloadTyArg};

struct Nothing;

impl ParameterReplacer for Nothing {}

/// Every type the crate's tests build.
fn every_type(params: &ParamContext) -> Vec<Ty> {
    let mut types = crate::types::tests::samples(params);
    types.extend(crate::kgen::func::tests::samples(params));
    types.extend(shapes(params));
    types
}

/// Parameters bound in both forms.
struct Bound {
    checked: ParamBindings,
    built: ParameterEvaluator<'static>,
}

impl Bound {
    fn new() -> Self {
        Self {
            checked: ParamBindings::new(),
            built: ParameterEvaluator::new(),
        }
    }

    fn push_frame(&mut self, ctx: &Context, slots: Vec<Option<ParamExpr>>) {
        let keys = slots.iter().map(|slot| {
            slot.as_ref()
                .map(|value| import_key(ctx, value).expect("imports"))
        });
        self.built.append_index_binding(keys.collect());
        self.checked.push_frame(slots);
    }

    /// Whether both forms replace in `expr`, which must give one parameter or
    /// one error.
    fn agrees(
        &self,
        params: &ParamContext,
        ctx: &Context,
        expr: &ParamExpr,
        key: ParamKey,
    ) -> bool {
        let checked = params.replace(expr, &self.checked);
        let replaced = checked.is_ok();
        assert_one(ctx, checked, self.built.rebound_param(ctx, key), || {
            format!("{expr:?} at {:?}", self.checked)
        });
        replaced
    }

    fn bind(&mut self, ctx: &Context, id: &ParamId, value: &ParamExpr) {
        let key = import_key(ctx, value).expect("imports");
        self.built.set_decl_binding(&id.owner, id.slot as u64, key);
        self.checked.bind(id.clone(), value.clone());
        if value.meta().is_type() {
            let ty = DependentType::resolve(value.clone());
            self.checked.bind_type(id.clone(), ty);
        }
        if let Some(CtValue::Tuple(values)) = value.as_constant()
            && let Some(types) = values
                .iter()
                .map(|value| match value {
                    CtValue::Type(ty) => Some(ty.clone()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
        {
            let pack = TyKind::RuntimePack(types).into();
            self.checked.bind_type(id.clone(), pack);
        }
    }
}

/// A closed and an open value for a parameter of the type `meta`.
fn arguments(params: &ParamContext, meta: &MetaTy) -> Vec<ParamExpr> {
    let constant = |value| params.constant(value).expect("constant");
    let ints = |of: fn(i64) -> CtValue| (1..3).map(of).collect();
    match meta {
        MetaTy::Type | MetaTy::Trait(_) => vec![
            params.type_shape(Ty::bool()),
            params.decl_ref(ParamId::new("v", 0), "U", MetaTy::Type),
        ],
        MetaTy::ParamList(element) if element.is_type() => vec![
            constant(CtValue::Tuple(vec![
                CtValue::Type(Ty::int()),
                CtValue::Type(Ty::bool()),
            ])),
            params.decl_ref(ParamId::new("v", 1), "Us", MetaTy::type_list()),
        ],
        MetaTy::ParamList(element) if **element == MetaTy::int() => {
            vec![constant(CtValue::Tuple(ints(CtValue::Int)))]
        }
        MetaTy::Value(ty) if *meta == MetaTy::int() => vec![
            constant(CtValue::Int(2)),
            constant(CtValue::IntLiteral(2.into())),
            value_binder(params, 90, "j", ty.clone()),
            params.index_ref(0, 0, meta.clone()),
        ],
        MetaTy::Value(ty) if *meta == MetaTy::bool() => vec![
            constant(CtValue::Bool(true)),
            value_binder(params, 91, "b", ty.clone()),
        ],
        MetaTy::Value(ty) => vec![value_binder(params, 92, "w", ty.clone())],
        _ => Vec::new(),
    }
}

/// Each parameter `expr` or the types within it name, with its type.
fn named(expr: &ParamExpr) -> Vec<(ParamId, MetaTy)> {
    let mut found = Vec::new();
    expr.visit(&mut |node| {
        if let ParamKind::DeclRef(reference) = node.kind() {
            found.push((reference.id.clone(), node.meta().clone()));
        }
    });
    found
}

#[test]
fn a_walk_that_replaces_nothing_gives_back_each_handle() {
    let params = ParamContext::shared();
    let ctx = context();
    let mut walk = Replacing::new(&ctx, &Nothing);
    let mut exprs = every_operand(&params);
    exprs.extend(lists(&params));
    for (expr, key) in keyed(&ctx, exprs) {
        assert_eq!(walk.param(key), Ok(key), "{expr:?}");
    }
    for ty in every_type(&params) {
        let handle = import_type(&ctx, &ty).expect("imports");
        assert_eq!(walk.ty(handle), Ok(handle), "{ty:?}");
    }
    for origin in crate::lit::origin::tests::samples(&params) {
        let key = import_origin(&ctx, &origin).expect("imports");
        assert_eq!(walk.origin(key), Ok(key), "{origin:?}");
    }
    let foreign = FP64Type::get(&ctx).into();
    assert!(matches!(walk.ty(foreign), Err(ParamError::Unsupported(_))));
}

/// Every parameter the crate's tests build, in the form the check's
/// constructors give it, with every type among them as its shape.
pub(super) fn every_canonical(params: &ParamContext) -> Vec<ParamExpr> {
    let mut exprs = every_operand(params);
    exprs.extend(lists(params));
    exprs.extend(
        every_type(params)
            .into_iter()
            .map(|ty| params.type_shape(ty)),
    );
    let unbound = ParamBindings::new();
    exprs
        .iter()
        .filter_map(|expr| params.replace(expr, &unbound).ok())
        .collect()
}

#[test]
fn bound_parameters_are_replaced_as_the_checks_are() {
    let params = ParamContext::shared();
    let ctx = context();
    let mut replaced = 0;
    for (expr, key) in keyed(&ctx, every_canonical(&params)) {
        let names = named(&expr);
        let mut all = Bound::new();
        for (id, meta) in &names {
            let values = arguments(&params, meta);
            for value in &values {
                let mut bound = Bound::new();
                bound.bind(&ctx, id, value);
                bound.agrees(&params, &ctx, &expr, key);
                replaced += 1;
            }
            if let Some(value) = values.first() {
                all.bind(&ctx, id, value);
            }
        }
        all.agrees(&params, &ctx, &expr, key);
    }
    assert!(replaced > 300, "{replaced} bindings");
}

/// A signature's slot is bound at its own depth alone, and the value bound
/// inside a tabulation is raised past the tabulation's index.
#[test]
fn bound_indices_are_replaced_as_the_checks_are() {
    let params = ParamContext::shared();
    let ctx = context();
    let values = arguments(&params, &MetaTy::int());
    let mut replaced = 0;
    for (expr, key) in keyed(&ctx, every_canonical(&params)) {
        for value in &values {
            for inner in [None, Some(value)] {
                let mut bound = Bound::new();
                let slots = vec![Some(value.clone()), Some(value.clone())];
                bound.push_frame(&ctx, slots);
                if let Some(inner) = inner {
                    bound.push_frame(&ctx, vec![Some(inner.clone())]);
                }
                bound.agrees(&params, &ctx, &expr, key);
                replaced += 1;
            }
        }
    }
    let outer = params.index_ref(1, 0, MetaTy::int());
    let sum = params
        .infix(InfixOp::Add, &outer, &params.tabulate_index())
        .expect("a sum");
    let n = value_binder(&params, 66, "n", Ty::int());
    let nested = params.list_tabulate(&n, &sum).expect("a list");
    for value in &values[..3] {
        let mut bound = Bound::new();
        bound.push_frame(&ctx, vec![Some(value.clone())]);
        let key = import_key(&ctx, &nested).expect("imports");
        bound.agrees(&params, &ctx, &nested, key);
        let replaced = bound.built.rebound_param(&ctx, key).expect("replaces");
        assert_ne!(replaced, key, "{value} is bound at the index's depth");
    }
    assert!(replaced > 1000, "{replaced} bindings");
}

/// A value is typed by the parameter it is bound to: each value at each type.
#[test]
fn bound_values_are_typed_as_the_checks_are() {
    let params = ParamContext::shared();
    let ctx = context();
    let id = ParamId::new("d", 0);
    let unbound = ParamBindings::new();
    let mut metas: Vec<MetaTy> = every_type(&params)
        .iter()
        .filter_map(|ty| replace_parameters(&params, ty, &unbound, 0).ok())
        // A generator's binder is spelled as its declaration by the check
        // alone, which the sample over six of them spells apart.
        .filter(|ty| ty.as_generator().is_none_or(|own| own.params.len() < 2))
        .map(MetaTy::value)
        .collect();
    metas.extend(kinds());
    metas.extend(
        kinds()
            .into_iter()
            .map(|kind| MetaTy::ParamList(Box::new(kind))),
    );
    metas.extend(read_constants().iter().map(MetaTy::of_value));
    metas.extend(lists(&params).iter().map(|list| list.meta().clone()));
    metas.extend(
        [
            mojito_types::types::dict_type(Ty::int(), Ty::bool()),
            mojito_types::types::set_type(Ty::int()),
            mojito_types::types::list_type(Ty::uint()),
            mojito_types::types::tuple_type(vec![Ty::int(), Ty::bool()]),
            struct_ty(LangItem::String.linked()),
            Ty::uint(),
            Ty::float64(),
            Ty::none(),
        ]
        .map(MetaTy::value),
    );
    let values = keyed(&ctx, every_canonical(&params));
    let (mut held, mut refused) = (0, 0);
    for meta in metas {
        let reference = params.decl_ref(id.clone(), "d", meta);
        let key = import_key(&ctx, &reference).expect("imports");
        for (value, _) in &values {
            let mut bound = Bound::new();
            bound.bind(&ctx, &id, value);
            if bound.agrees(&params, &ctx, &reference, key) {
                held += 1;
            } else {
                refused += 1;
            }
        }
    }
    assert!(
        held > 1000 && refused > 1000,
        "{held} held, {refused} refused"
    );
}

/// Both forms of a fold of one list give one parameter or one error.
#[test]
fn lists_are_tabulated_reversed_and_mapped_as_the_checks_are() {
    let params = ParamContext::shared();
    let ctx = context();
    let canonical: Vec<_> = lists(&params)
        .iter()
        .filter_map(|list| params.replace(list, &ParamBindings::new()).ok())
        .collect();
    let lists = keyed(&ctx, canonical);
    let mut mapped = 0;
    for (list, key) in &lists {
        assert_one(
            &ctx,
            params.list_reverse(list),
            list::reverse(&ctx, *key),
            || format!("{list:?} reversed"),
        );
        let checked = params.list_pointer_map(list, AddressSpaceSlot::GENERIC);
        let space = PayloadAddressSpace::import(&ctx, &AddressSpaceSlot::GENERIC);
        let built = list::pointer_map(&ctx, *key, space.expect("imports"));
        let pointers = checked.clone().ok().zip(built.clone().ok());
        assert_one(&ctx, checked, built, || format!("pointers to {list:?}"));
        if let Some((checked, built)) = pointers {
            mapped += 1;
            assert_one(
                &ctx,
                params.list_pointer_remove(&checked),
                list::pointer_remove(&ctx, built),
                || format!("pointees of {checked:?}"),
            );
        }
        assert_one(
            &ctx,
            params.list_pointer_remove(list),
            list::pointer_remove(&ctx, *key),
            || format!("pointees of {list:?}"),
        );
    }
    assert!(mapped > 5, "{mapped} lists of types");

    // `tabulate(length(L), L[i])` is `L`, and so is no other element's.
    let mut elements = every_canonical(&params);
    let index = params.tabulate_index();
    elements.extend(
        lists
            .iter()
            .filter_map(|(list, _)| params.list_get(list, &index).ok()),
    );
    let mut counts = indices(&params);
    counts.extend(
        lists
            .iter()
            .filter_map(|(list, _)| params.list_length(list).ok()),
    );
    counts.retain(|count| count.as_i64().is_none_or(|count| count < 20));
    let counts = keyed(&ctx, counts);
    for (element, element_key) in keyed(&ctx, elements) {
        for (count, count_key) in &counts {
            assert_one(
                &ctx,
                params.list_tabulate(count, &element),
                list::tabulate(&ctx, *count_key, element_key, None),
                || format!("{count:?} of {element:?}"),
            );
        }
    }
}

#[test]
fn a_type_is_read_as_a_parameter_as_the_checks_are() {
    let params = ParamContext::shared();
    let ctx = context();
    for ty in every_type(&params) {
        let handle = import_type(&ctx, &ty).expect("imports");
        assert_one(
            &ctx,
            Ok(params.type_expr(&ty)),
            Ok(type_value::type_expr(&ctx, handle)),
            || format!("{ty:?}"),
        );
    }
}

/// The generators the tests bind: `Add[a, b] = a // b + 1`, one whose body is
/// a type naming a type and an origin parameter, a generic function's symbol,
/// a member read unapplied, and a parameter of each type.
fn generators(params: &ParamContext) -> Vec<ParamExpr> {
    let read = |slot, name| params.decl_ref(ParamId::new("Add", slot), name, MetaTy::int());
    let one = params.constant(CtValue::Int(1)).expect("constant");
    let quotient = params.infix(InfixOp::FloorDiv, &read(0, "a"), &read(1, "b"));
    let body = params.infix(InfixOp::Add, &quotient.expect("a quotient"), &one);
    let generic_value = |params: Vec<ParamDecl>, body: ParamExpr| {
        CtValue::Generator(Box::new(GeneratorValue { params, body }))
    };
    let add = generic_value(
        vec![int_decl("Add", 0, "a"), int_decl("Add", 1, "b")],
        body.expect("a sum"),
    );
    let t = ParamDecl::Type {
        id: ParamId::new("View", 0),
        name: "T".to_string(),
        bounds: vec!["Copyable".to_string()],
        trait_param: None,
        callable_bound: None,
        default: None,
        infer_only: false,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    };
    let o = ParamDecl::Origin {
        id: ParamId::new("View", 1),
        name: "o".to_string(),
        origin: OriginParamId(1),
        mutability: OriginMutability::Fixed(false),
        infer_only: false,
        keyword_only: false,
        lit: true,
        mlir_origin: None,
    };
    let view = TyKind::Struct(
        SymbolRef::new("View"),
        vec![
            t.own_argument(),
            TyArg::Origin(Origin::Param(OriginParamId(1)), OriginKind::Origin),
        ],
    );
    let view = generic_value(vec![t.clone(), o], params.type_shape(view.into()));
    let constants = [add, view].map(|value| params.constant(value).expect("constant"));
    let generic = Ty::func_generator(GenericFuncTy {
        decls: vec![t.clone()],
        func: function(
            match t.own_argument() {
                TyArg::Ty(ty) => ty,
                argument => panic!("{argument:?} is no type"),
            },
            Ty::int(),
        ),
    });
    let symbol = CtValue::FuncSymbol(FuncSymbolRef::bare("identity"));
    let mut generators = constants.to_vec();
    generators.push(
        params
            .constant_as(symbol, &generic.into())
            .expect("a symbol"),
    );
    let subject = params.type_shape(Ty::self_type());
    for (slot, constant) in constants.iter().enumerate() {
        generators.push(params.type_member(&subject, "member", &[], constant.meta().clone()));
        generators.push(params.decl_ref(ParamId::new("G", slot), "G", constant.meta().clone()));
    }
    let named = generators[2].meta().clone();
    generators.push(params.decl_ref(ParamId::new("G", 9), "f", named));
    generators
}

/// Every binding of each generator, whole and partial, and each binding of
/// what a partial one leaves open.
#[test]
fn generators_are_bound_as_the_checks_are() {
    let params = ParamContext::shared();
    let ctx = context();
    let slots = |expr: &ParamExpr| match expr.meta().as_value().map(Ty::kind) {
        Some(TyKind::Generator(own)) => own.params.clone(),
        _ => Vec::new(),
    };
    let arguments_of = |decl: &ParamDecl| match decl {
        ParamDecl::Type { .. } => arguments(&params, &MetaTy::Type),
        ParamDecl::Value { ty, .. } => arguments(&params, &MetaTy::value(ty.clone())),
        ParamDecl::Origin { .. } => vec![
            params.origin(
                Origin::Static,
                TyKind::LitOrigin(LitOriginMut::Known(false)).into(),
            ),
            params.origin(
                Origin::Param(OriginParamId(7)),
                TyKind::LitOrigin(LitOriginMut::Known(false)).into(),
            ),
        ],
    };
    let mut pending = generators(&params);
    let (mut constants, mut nodes) = (0, 0);
    while let Some(generator) = pending.pop() {
        let mut bindings: Vec<Vec<Option<ParamExpr>>> = vec![Vec::new()];
        for decl in slots(&generator) {
            let mut choices: Vec<_> = arguments_of(&decl).into_iter().map(Some).collect();
            choices.push(None);
            bindings = bindings
                .iter()
                .flat_map(|bound| {
                    choices
                        .iter()
                        .map(move |choice| bound.iter().chain([choice]).cloned().collect())
                })
                .collect();
        }
        bindings.push(vec![None; 5]);
        let key = import_key(&ctx, &generator).expect("imports");
        for args in bindings {
            let keys: Vec<_> = args
                .iter()
                .map(|arg| {
                    arg.as_ref().map_or(PayloadSlot::Unbound, |arg| {
                        PayloadSlot::Bound(import_key(&ctx, arg).expect("imports"))
                    })
                })
                .collect();
            let checked = params.bind_params(&generator, &args);
            if let Ok(bound) = &checked {
                match bound.kind() {
                    ParamKind::Constant(_) => constants += 1,
                    _ => nodes += 1,
                }
                if args.iter().any(Option::is_some) && args.contains(&None) {
                    pending.push(bound.clone());
                }
            }
            assert_one(
                &ctx,
                checked,
                generator::bind_params(&ctx, key, &keys, None),
                || format!("{generator} at {args:?}"),
            );
        }
    }
    assert!(constants > 10 && nodes > 40, "{constants} and {nodes}");
}

/// A generator's arguments are named outside it and its body inside it: a slot
/// of the signature around the generator is one nearer in the type of what
/// binding every parameter yields, and none is captured by a parameter a
/// partial binding leaves open.
#[test]
fn an_outer_signatures_slot_is_kept_through_a_binding() {
    let params = ParamContext::shared();
    let ctx = context();
    let slot =
        |depth, index| params.decl_ref(ParamId::signature_slot(depth, index), "k", MetaTy::int());
    let applied = |values: [ParamExpr; 3]| -> Ty {
        TyKind::Struct(SymbolRef::new("S"), values.map(TyArg::expr).to_vec()).into()
    };
    let declares = |count| -> Vec<ParamDecl> {
        (0..count)
            .map(|index| int_decl(CONTRACT_BINDER_OWNER, index, "k"))
            .collect()
    };
    let function =
        |values| -> Ty { TyKind::Func(Box::new(function(applied(values), Ty::int()))).into() };
    let three = params.constant(CtValue::Int(3)).expect("constant");
    let outer = slot(0, 0);
    // What the generator's body names: its two parameters, and slot 0 of the
    // signature around it.
    let body = [slot(0, 0), slot(0, 1), slot(1, 0)];
    let whole = [outer.clone(), three.clone(), outer.clone()];
    let rest = [slot(1, 0), slot(0, 0), slot(1, 0)];
    for (yielded, whole, rest) in [
        (
            applied(body.clone()),
            applied(whole.clone()),
            applied(rest.clone()),
        ),
        (function(body), function(whole), function(rest)),
    ] {
        let ty = Ty::generator(declares(2), yielded);
        let generator = params.decl_ref(ParamId::new("f", 0), "G", MetaTy::value(ty));
        let key = import_key(&ctx, &generator).expect("imports");
        for (last, expected) in [
            (Some(three.clone()), whole),
            (None, Ty::generator(declares(1), rest)),
        ] {
            let args = [Some(outer.clone()), last];
            let keys = args.clone().map(|arg| {
                arg.map_or(PayloadSlot::Unbound, |arg| {
                    PayloadSlot::Bound(import_key(&ctx, &arg).expect("imports"))
                })
            });
            let checked = params.bind_params(&generator, &args).expect("binds");
            assert_eq!(checked.meta().as_value(), Some(&expected));
            let built = generator::bind_params(&ctx, key, &keys, None);
            assert_one(&ctx, Ok(checked), built, || {
                format!("{generator} at {args:?}")
            });
        }
    }
}

/// A function type bound to the parameter a generator yields a value of is what
/// the generator yields, and leaves it no generic function.
#[test]
fn a_function_type_bound_in_a_generators_body_is_yielded() {
    let params = ParamContext::shared();
    let ctx = context();
    let declares = || vec![int_decl(CONTRACT_BINDER_OWNER, 0, "n")];
    let bound: Ty = TyKind::Func(Box::new(function(Ty::int(), Ty::int()))).into();
    let open = Ty::generator(declares(), type_binder("f", "T"));
    let expected = Ty::generator(declares(), bound.clone());
    assert_ne!(
        expected,
        Ty::func_generator(GenericFuncTy {
            decls: declares(),
            func: function(Ty::int(), Ty::int()),
        })
    );
    let id = ParamId::new("f", 0);
    let subst = [(id.clone(), bound.clone())].into_iter().collect();
    assert_eq!(substitute(&open, &subst), expected);
    let mut bindings = Bound::new();
    bindings.checked.bind_type(id.clone(), bound.clone());
    let key = import_key(&ctx, &params.type_shape(bound)).expect("imports");
    bindings.built.set_decl_binding(&id.owner, 0, key);
    assert_eq!(
        replace_parameters(&params, &open, &bindings.checked, 0),
        Ok(expected.clone())
    );
    let import = |ty: &Ty| import_type(&ctx, ty).expect("imports");
    assert_eq!(
        bindings.built.rebound_type(&ctx, import(&open)),
        Ok(import(&expected))
    );
}

/// Only the arm a conditional takes is replaced, and so of a chain of
/// propositions the operands up to the one that decides it: the other may read
/// past the end of its list.
#[test]
fn a_taken_arm_is_replaced_as_the_checks_is() {
    let params = ParamContext::shared();
    let ctx = context();
    let constant = |value| params.constant(value).expect("constant");
    let n = value_binder(&params, 66, "n", Ty::int());
    let ParamKind::DeclRef(binder) = n.kind() else {
        unreachable!("a parameter reference")
    };
    let b = value_binder(&params, 67, "b", Ty::bool());
    let flags = params.value_list(&[true, false].map(|flag| constant(CtValue::Bool(flag))));
    let element = params.list_get(&flags, &n).expect("an element");
    let two = constant(CtValue::Int(2));
    let within = params.infix(InfixOp::Lt, &n, &two).expect("a comparison");
    let past = params.infix(InfixOp::Ge, &n, &two).expect("a comparison");
    let cond = |operands: [&ParamExpr; 3]| {
        params
            .op(ParamOp::Cond, &operands.map(Clone::clone))
            .expect("a conditional")
    };
    let chain = |and, left| params.short_circuit(and, left, &element).expect("a chain");
    let lazy = [
        cond([&within, &element, &b]),
        cond([&past, &b, &element]),
        chain(true, &within),
        chain(false, &past),
    ];
    let open = cond([&b, &element, &within]);
    for value in [0, 1, 5] {
        let mut bound = Bound::new();
        bound.bind(&ctx, &binder.id, &constant(CtValue::Int(value)));
        for (expr, key) in keyed(&ctx, lazy.to_vec()) {
            assert!(bound.agrees(&params, &ctx, &expr, key), "{expr} at {value}");
        }
        let key = import_key(&ctx, &open).expect("imports");
        assert_eq!(
            bound.agrees(&params, &ctx, &open, key),
            value < 2,
            "{value}"
        );
    }
}

/// An origin's binder is bound in a type, in an origin attribute and its type,
/// and in a struct value's fields and spelling.
#[test]
fn bound_origins_are_replaced_as_the_checks_are() {
    let params = ParamContext::shared();
    let ctx = context();
    let id = OriginParamId(1);
    let binder = Origin::Param(id);
    let view: Ty = TyKind::Struct(
        SymbolRef::new("View"),
        vec![TyArg::Origin(binder.clone(), OriginKind::Origin)],
    )
    .into();
    let meta = MetaTy::value(view.clone());
    let origin = params.origin(binder, view.clone());
    let spelling = params.apply("View.__init__", &[], meta.clone());
    let field = |value| vec![("_mlir_origin".to_string(), value)];
    let exprs = vec![
        params.type_shape(view),
        origin.clone(),
        params.struct_value(&field(origin), &spelling),
        params.unsolved(meta),
    ];
    for bound in [
        Origin::Static,
        Origin::Param(OriginParamId(4)),
        Origin::Untracked { mutable: true },
        Origin::SelfParam,
    ] {
        let origins = HashMap::from([(id.0, bound.clone())]);
        let mut built = ParameterEvaluator::new();
        built.set_origin_binding(id.0, import_origin(&ctx, &bound).expect("imports"));
        for (expr, key) in keyed(&ctx, exprs.clone()) {
            assert_one(
                &ctx,
                Ok(params.bind_value_origins(expr.clone(), &origins)),
                built.rebound_param(&ctx, key),
                || format!("{expr} at {bound:?}"),
            );
        }
    }
}

/// A generator type inside another declares its parameters at the same slots,
/// and hides a binding of the outer one's.
#[test]
fn a_nested_generators_own_parameters_are_hidden() {
    let params = ParamContext::shared();
    let ctx = context();
    let id = ParamId::new(CONTRACT_BINDER_OWNER, 0);
    let own = params.decl_ref(id.clone(), "n", MetaTy::int());
    let applied =
        |argument: TyArg| -> Ty { TyKind::Struct(SymbolRef::new("S"), vec![argument]).into() };
    let inner = Ty::generator(
        vec![int_decl(CONTRACT_BINDER_OWNER, 0, "n")],
        applied(TyArg::Val(own.clone())),
    );
    let held = |argument| {
        let arguments = vec![argument, TyArg::Ty(inner.clone())];
        TyKind::Struct(SymbolRef::new("P"), arguments).into()
    };
    let expr = params.type_shape(held(TyArg::Val(own)));
    let key = import_key(&ctx, &expr).expect("imports");
    let three = params.constant(CtValue::Int(3)).expect("constant");
    let mut bound = Bound::new();
    bound.bind(&ctx, &id, &three);
    assert!(bound.agrees(&params, &ctx, &expr, key));
    assert_one(
        &ctx,
        Ok(params.type_shape(held(TyArg::Val(three)))),
        bound.built.rebound_param(&ctx, key),
        || format!("{expr}"),
    );
}

/// A constraint and a default inside a function type name a parameter of a
/// signature around it, and take what is bound to it.
#[test]
fn an_outer_parameter_a_declaration_names_is_replaced() {
    let params = ParamContext::shared();
    let ctx = context();
    let id = |slot| ParamId::new("f", slot);
    let n = params.decl_ref(id(1), "n", MetaTy::int());
    let three = params.constant(CtValue::Int(3)).expect("constant");
    let conforms = |operand| GenericConstraint::Conforms {
        operand,
        trait_name: "Copyable".to_string(),
    };
    let positive = |operand| {
        let zero = ConstraintOperand::Value(CtValue::Int(0));
        GenericConstraint::Gt(operand, zero)
    };
    let named = |name: &str, slot| {
        ConstraintOperand::Param(ParamRef {
            id: id(slot),
            name: name.into(),
        })
    };
    let mut bound = Bound::new();
    bound.bind(&ctx, &id(0), &params.type_shape(Ty::int()));
    bound.bind(&ctx, &id(1), &three);
    for (default, constraint, replaced) in [
        (
            None,
            conforms(named("T", 0)),
            conforms(ConstraintOperand::Type(Ty::int())),
        ),
        (
            Some(n),
            positive(named("n", 1)),
            positive(ConstraintOperand::Value(CtValue::Int(3))),
        ),
    ] {
        let ty = declaring(default.clone(), Some(constraint), Ty::int());
        let expected = declaring(default.map(|_| three.clone()), Some(replaced), Ty::int());
        let checked = replace_parameters(&params, &ty, &bound.checked, 0).expect("replaces");
        assert_eq!(checked, expected);
        let handle = import_type(&ctx, &ty).expect("imports");
        assert_eq!(
            bound.built.rebound_type(&ctx, handle),
            Ok(import_type(&ctx, &expected).expect("imports")),
            "{ty}"
        );
    }
    let read = |mutability| -> Ty {
        Ty::func_generator(GenericFuncTy {
            decls: vec![ParamDecl::Origin {
                id: ParamId::new("g", 0),
                name: "o".to_string(),
                origin: OriginParamId(1),
                mutability,
                infer_only: false,
                keyword_only: false,
                lit: false,
                mlir_origin: None,
            }],
            func: function(Ty::int(), Ty::int()),
        })
    };
    let m = ParamRef {
        id: id(2),
        name: "m".into(),
    };
    let mutable = params.constant(CtValue::Bool(true)).expect("constant");
    bound.bind(&ctx, &id(2), &mutable);
    let (open, closed) = (
        read(OriginMutability::Binder(m)),
        read(OriginMutability::Fixed(true)),
    );
    assert!(is_symbolic(&open) && !is_symbolic(&closed));
    assert_eq!(
        replace_parameters(&params, &open, &bound.checked, 0),
        Ok(closed.clone())
    );
    let handle = import_type(&ctx, &open).expect("imports");
    assert_eq!(
        bound.built.rebound_type(&ctx, handle),
        Ok(import_type(&ctx, &closed).expect("imports"))
    );
    let forwarding = |callable_default| -> Ty {
        let mut f = int_decl("g", 0, "f");
        if let ParamDecl::Value {
            ty,
            callable_default: slot,
            ..
        } = &mut f
        {
            *ty = TyKind::Func(Box::new(function(Ty::int(), Ty::int()))).into();
            *slot = Some(callable_default);
        }
        Ty::func_generator(GenericFuncTy {
            decls: vec![f],
            func: function(Ty::int(), Ty::int()),
        })
    };
    let h = ParamRef {
        id: id(3),
        name: "h".into(),
    };
    let twice = FuncSymbolRef::bare("twice");
    let symbol = params
        .constant_as(
            CtValue::FuncSymbol(twice.clone()),
            &TyKind::Func(Box::new(function(Ty::int(), Ty::int()))).into(),
        )
        .expect("a symbol");
    bound.bind(&ctx, &id(3), &symbol);
    let (open, closed) = (
        forwarding(CallableDefault::Parameter(h)),
        forwarding(CallableDefault::Symbol(twice)),
    );
    assert!(is_symbolic(&open) && !is_symbolic(&closed));
    assert_eq!(
        replace_parameters(&params, &open, &bound.checked, 0),
        Ok(closed.clone())
    );
    let handle = import_type(&ctx, &open).expect("imports");
    assert!(utils::is_parametric(&ctx, handle));
    assert_eq!(
        bound.built.rebound_type(&ctx, handle),
        Ok(import_type(&ctx, &closed).expect("imports"))
    );
    let subst = std::iter::once((id(0), Ty::int())).collect();
    let of = |operand| declaring(None, Some(conforms(operand)), Ty::int());
    assert_eq!(
        substitute(&of(named("T", 0)), &subst),
        of(ConstraintOperand::Type(Ty::int()))
    );
}

/// A pack bound to another pack, as `f[*Us]()` binds it, is that pack's
/// spread, bounded by traits or by a trait-valued parameter.
#[test]
fn a_forwarded_pack_is_the_spread_of_the_pack_it_is_bound_to() {
    let params = ParamContext::shared();
    let ctx = context();
    let bounds = vec!["Writable".to_string()];
    let id = |owner, slot| ParamId::new(owner, slot);
    let trait_param = ParamRef {
        id: id("g", 1),
        name: "Tr".into(),
    };
    for trait_param in [None, Some(trait_param)] {
        let spread = |owner, name: &str| -> Ty {
            TyKind::Param {
                binder: ParamRef {
                    id: id(owner, 0),
                    name: format!("*{name}").as_str().into(),
                },
                bounds: bounds.clone(),
                callable_bound: None,
                trait_param: trait_param.clone().map(Box::new),
            }
            .into()
        };
        let list = MetaTy::type_pack_of(&bounds, trait_param.as_ref());
        let list = params.decl_ref(id("g", 0), "Us", list);
        let mut bound = Bound::new();
        bound.bind(&ctx, &id("f", 0), &list);
        bound.checked.bind_type(id("f", 0), spread("g", "Us"));
        for ty in [
            spread("f", "Ts"),
            TyKind::VariadicPack(spread("f", "Ts")).into(),
        ] {
            let built = import_type(&ctx, &ty).expect("imports");
            let checked = replace_parameters(&params, &ty, &bound.checked, 0).expect("replaces");
            assert_eq!(
                bound.built.rebound_type(&ctx, built),
                Ok(import_type(&ctx, &checked).expect("imports")),
                "{ty}"
            );
        }
    }
}

/// A vector's width is known once its lane count is closed, a quotient the
/// operator keeps unfolded among them, and an expression within an origin is
/// replaced wherever a type holds the origin.
#[test]
fn a_types_slots_and_origins_are_replaced_as_the_checks_are() {
    let params = ParamContext::shared();
    let ctx = context();
    let n = value_binder(&params, 70, "n", Ty::int());
    let two = params.constant(CtValue::Int(2)).expect("constant");
    let half = params.op(ParamOp::FloorDiv, &[n.clone(), two]);
    let storage = MetaTy::value(storage_ty(&Ty::int()));
    let index = params
        .field(&half.expect("a quotient"), MLIR_VALUE_FIELD, storage)
        .and_then(|field| params.op(ParamOp::CastToBuiltin, &[field]))
        .expect("an index");
    let length = MetaTy::value(simd_length_ty());
    let spelling = params.apply("SIMDLength.__init__", std::slice::from_ref(&n), length);
    let length = params.struct_value(&[(MLIR_VALUE_FIELD.to_string(), index)], &spelling);
    let vector = TyKind::Struct(
        SymbolRef::from(LangItem::Simd),
        vec![TyArg::value(dtype_value(Dtype::Int32)), TyArg::expr(length)],
    );
    let origin = Origin::Projected(
        Box::new(Origin::Param(OriginParamId(3))),
        vec![OriginSeg::Element(ElementIndex::Expr(n.clone()))],
    );
    let reference = RefTy {
        referent: Ty::int(),
        origin: origin.clone(),
        mutability: Mutability::Mutable,
        address_space: AddressSpaceSlot::GENERIC,
    };
    let pack = TyKind::LitRefPack {
        elements: vec![Ty::int()],
        origin,
        mutability: Mutability::Mutable,
    };
    let mut bound = Bound::new();
    let ParamKind::DeclRef(binder) = n.kind() else {
        unreachable!("a parameter reference")
    };
    let four = params.constant(CtValue::Int(4)).expect("constant");
    bound.bind(&ctx, &binder.id, &four);
    for kind in [vector, TyKind::Ref(reference), pack] {
        let ty = Ty::from(kind);
        let built = import_type(&ctx, &ty).expect("imports");
        let checked = replace_parameters(&params, &ty, &bound.checked, 0).expect("replaces");
        assert!(!is_symbolic(&checked), "{checked:?}");
        assert_eq!(
            bound.built.rebound_type(&ctx, built),
            Ok(import_type(&ctx, &checked).expect("imports")),
            "{ty}"
        );
    }
}

/// The parameters a type names are its own, and not the ones a signature
/// within it declares.
#[test]
fn a_types_references_leave_out_a_nested_signatures() {
    let params = ParamContext::shared();
    let ctx = context();
    let own = params.decl_ref(ParamId::new("f", 0), "n", MetaTy::int());
    let hidden = params.decl_ref(ParamId::new(CONTRACT_BINDER_OWNER, 0), "n", MetaTy::int());
    let applied =
        |argument: ParamExpr| TyKind::Struct(SymbolRef::new("S"), vec![TyArg::expr(argument)]);
    let nested = Ty::generator(
        vec![int_decl(CONTRACT_BINDER_OWNER, 0, "n")],
        applied(hidden).into(),
    );
    let arguments = vec![TyArg::expr(own), TyArg::Ty(nested)];
    let ty = TyKind::Struct(SymbolRef::new("P"), arguments).into();
    let part = PayloadTyArg::Ty(import_type(&ctx, &ty).expect("imports"));
    let named: Vec<_> = parameter_references(&ctx, &part)
        .expect("walks")
        .into_iter()
        .map(|binder| (binder.owner, binder.slot))
        .collect();
    assert_eq!(named, [("f".to_string(), 0)]);
}

/// A reference at a known mutability casts the origin its binder is replaced
/// by, since the canonical spelling holds no cast of a binder.
#[test]
fn a_known_mutability_is_kept_over_a_replaced_origin() {
    let ctx = context();
    let reference = |origin| -> Ty {
        TyKind::Ref(RefTy {
            referent: Ty::int(),
            origin,
            mutability: Mutability::Mutable,
            address_space: AddressSpaceSlot::GENERIC,
        })
        .into()
    };
    let import = |origin: &Origin| import_origin(&ctx, origin).expect("imports");
    let mut bound = ParameterEvaluator::new();
    bound.set_origin_binding(3, import(&Origin::Static));
    let held = import_type(&ctx, &reference(Origin::Param(OriginParamId(3)))).expect("imports");
    let cast = Origin::MutCast(Box::new(Origin::Static), LitOriginMut::Known(true));
    assert_eq!(
        recast(&ctx, import(&Origin::Static), &OriginMutSlot::Known(true)),
        import(&cast)
    );
    assert_eq!(
        bound.rebound_type(&ctx, held),
        Ok(import_type(&ctx, &reference(cast)).expect("imports"))
    );
}

/// A reference's mutability is a binder's read in one form, whatever form the
/// value bound to its parameter has.
#[test]
fn a_references_mutability_is_a_binders_one_read() {
    let params = ParamContext::shared();
    let ctx = context();
    let binder = |owner, slot, name: &str| ParamRef {
        id: ParamId::new(owner, slot),
        name: name.into(),
    };
    let reference = |mutability| -> Ty {
        TyKind::Ref(RefTy {
            referent: Ty::int(),
            origin: Origin::Param(OriginParamId(1)),
            mutability: Mutability::param(mutability),
            address_space: AddressSpaceSlot::GENERIC,
        })
        .into()
    };
    let receiver = binder("Box.get", 0, "$self_is_mut");
    let held = import_type(&ctx, &reference(receiver.clone())).expect("imports");
    for (slot, name) in ["$b_is_mut", "m"].into_iter().enumerate() {
        let caller = binder("total", slot, name);
        let read = params.decl_ref(caller.id.clone(), name, MetaTy::bool());
        let mut bound = ParameterEvaluator::new();
        let read = import_key(&ctx, &read).expect("imports");
        bound.set_decl_binding(&receiver.id.owner, 0, read);
        assert_eq!(
            bound.rebound_type(&ctx, held),
            Ok(import_type(&ctx, &reference(caller)).expect("imports")),
            "{name}"
        );
    }
}

/// A reference to a union is as mutable as both its members, and a member's
/// binder replaced leaves the other's.
#[test]
fn a_union_references_mutability_is_replaced_by_member() {
    let ctx = context();
    let binder = |slot| ParamRef {
        id: ParamId::new("either", slot),
        name: format!("m{slot}").into(),
    };
    let reference = |mutability| -> TypeHandle {
        let ty = TyKind::Ref(RefTy {
            referent: Ty::int(),
            origin: Origin::union([1, 3].map(|id| Origin::Param(OriginParamId(id)))),
            mutability,
            address_space: AddressSpaceSlot::GENERIC,
        });
        import_type(&ctx, &ty.into()).expect("imports")
    };
    let [first, second] = [0, 2].map(|slot| Mutability::param(binder(slot)));
    let both = first.and(&second).expect("two `Bool`s");
    assert!(matches!(both, Mutability::Expr(_)));
    let held = reference(both);
    let bound = |values: &[(usize, bool)]| {
        let mut bound = ParameterEvaluator::new();
        for (slot, value) in values {
            let id = binder(*slot).id;
            let value = import_key(&ctx, &Mutability::of(*value).mut_argument()).expect("imports");
            bound.set_decl_binding(&id.owner, id.slot as u64, value);
        }
        bound.rebound_type(&ctx, held)
    };
    assert_eq!(bound(&[(0, true)]), Ok(reference(second)));
    assert_eq!(bound(&[(2, false)]), Ok(reference(Mutability::Immutable)));
    assert_eq!(
        bound(&[(0, true), (2, true)]),
        Ok(reference(Mutability::Mutable))
    );
}

/// A reference to a field of an argument, or to a union of arguments, is over
/// the origins the arguments' binders are replaced by.
#[test]
fn a_references_projected_origin_is_replaced() {
    let ctx = context();
    let binder = |id| Origin::Param(OriginParamId(id));
    let field = |id| binder(id).reprojected(&[OriginSeg::Field("x".into())]);
    let reference = |origin| -> TypeHandle {
        let ty = TyKind::Ref(RefTy {
            referent: Ty::int(),
            origin,
            mutability: Mutability::Mutable,
            address_space: AddressSpaceSlot::GENERIC,
        });
        import_type(&ctx, &ty.into()).expect("imports")
    };
    let mut bound = ParameterEvaluator::new();
    for (slot, by) in [(1, 7), (3, 8)] {
        let by = import_origin(&ctx, &binder(by)).expect("imports");
        bound.set_origin_binding(slot, by);
    }
    assert_eq!(
        bound.rebound_type(&ctx, reference(field(1))),
        Ok(reference(field(7)))
    );
    assert_eq!(
        bound.rebound_type(&ctx, reference(Origin::union([binder(1), binder(3)]))),
        Ok(reference(Origin::union([binder(7), binder(8)])))
    );
}

/// An origin's step reads the value a parameter is bound to
/// (`o._get_element[index]`), beside the origin its own binder is.
#[test]
fn an_origins_step_is_rebound() {
    let params = ParamContext::shared();
    let ctx = context();
    let id = ParamId::new("S", 0);
    let element = |root: Origin, index: ElementIndex| {
        let step = root.project_path(&[OriginSeg::Element(index)]);
        import_origin(&ctx, &step.expect("projects")).expect("imports")
    };
    let index = params.decl_ref(id.clone(), "index", MetaTy::int());
    let read = element(Origin::Param(OriginParamId(1)), ElementIndex::Expr(index));

    let mut built = ParameterEvaluator::new();
    let two = import_key(&ctx, &params.constant(CtValue::Int(2)).expect("a constant"));
    built.set_decl_binding(&id.owner, id.slot as u64, two.expect("imports"));
    assert_eq!(
        built.rebound_origin(&ctx, read).expect("rebinds"),
        element(Origin::Param(OriginParamId(1)), ElementIndex::Known(2)),
    );
    built.set_origin_binding(
        1,
        import_origin(&ctx, &Origin::Param(OriginParamId(7))).expect("imports"),
    );
    assert_eq!(
        built.rebound_origin(&ctx, read).expect("rebinds"),
        element(Origin::Param(OriginParamId(7)), ElementIndex::Known(2)),
    );
}
