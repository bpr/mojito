//! Which expressions are one parameter, however each is built. What one
//! constructor gives alone is recorded in [`folds`](super::folds).

use super::super::value::{PayloadLane, Wide, typed_constant};
use super::super::{boolean, comparison, list, memory, operator, struct_value};
use super::*;
use crate::interp::StoreToMemAttr;
use crate::kgen::param::attrs::{CastFromBuiltinAttr, CastToBuiltinAttr, SIMDSplatAttr};
use crate::kgen::param::domain::BoolDomain;
use crate::kgen::param::param_op::ParamOp;
use crate::kgen::param::polynomial::MAX_MONOMIALS;
use crate::kgen::param::value::PayloadValue;
use crate::kgen::parameter_evaluator::ParameterEvaluator;
use crate::kgen::types::DTypeType;
use crate::library_names::MLIR_VALUE_FIELD;
use crate::lit::application::simd;
use crate::lit::origin::static_at;
use crate::lit::types::OriginMutSlot;
use crate::mlir::{CmpPredicate, SimdReduction};
use crate::mojito::IndexType;
use crate::pop::attrs::{CastAttr, DTypeFromUI8Attr, DTypeToUI8Attr, SIMDNegAttr, SIMDSubAttr};
use crate::samples::{list_type, storage, traits};
use crate::types::{PayloadAddressSpace, PayloadDtype};

fn param(ctx: &Context, slot: usize, name: &str, ty: TypeHandle) -> ParamKey {
    read(ctx, &binder("f", slot, name), ty)
}

fn negated_by(ctx: &Context, operand: ParamKey) -> ParamKey {
    SIMDNegAttr::get(ctx, operand).expect("a negation")
}

fn int_param(ctx: &Context, slot: usize, name: &str) -> ParamKey {
    param(ctx, slot, name, named_types::int(ctx))
}

fn get(ctx: &Context, op: ParamOp, operands: &[ParamKey]) -> ParamKey {
    operator::get(ctx, op, operands).expect("the operator folds")
}

/// The storage of the scalar or the vector `value`.
fn extract(ctx: &Context, value: ParamKey, ty: TypeHandle) -> ParamKey {
    struct_value::field(ctx, value, MLIR_VALUE_FIELD, ty).expect("a storage read")
}

/// The value of the type `ty` whose `_mlir_value` is `storage`.
fn create(ctx: &Context, storage: ParamKey, ty: TypeHandle) -> ParamKey {
    let spelling = struct_value::apply(ctx, "S.__init__", vec![storage], ty);
    struct_value::struct_value(ctx, &[held_at(MLIR_VALUE_FIELD, storage)], spelling)
}

fn held_at(name: &str, value: ParamKey) -> PayloadField {
    let name = name.to_string();
    PayloadField { name, value }
}

fn lanes(ctx: &Context, dtype: Dtype, lanes: Vec<PayloadLane>) -> ParamKey {
    let ty = storage(
        ctx,
        dtype,
        i64::try_from(lanes.len()).expect("a lane count"),
    );
    let dtype = PayloadDtype(dtype);
    typed_constant(ctx, PayloadValue::Simd { dtype, lanes }, ty).expect("a storage constant")
}

/// Two `SIMD[DType.int32, width]` parameters, each beside its storage.
fn vectors(ctx: &Context, width: i64) -> [(ParamKey, ParamKey); 2] {
    [(0, "v"), (1, "w")].map(|(slot, name)| {
        let value = param(ctx, slot, name, simd(ctx, Dtype::Int32, width));
        (
            value,
            extract(ctx, value, storage(ctx, Dtype::Int32, width)),
        )
    })
}

/// The identities the pinned Mojo accepts (`assets/ok/
/// param_expr_normal_form.mojo` and the battery recorded in
/// `docs/notes/param-expr-attributes.md`) are node identity, and the ones it
/// rejects stay distinct.
#[test]
fn a_sum_has_one_form() {
    use InfixOp::{Add, FloorDiv, Mul, Shl, Sub};

    let ctx = &registered_context();
    let [n, m] = [(0, "n"), (1, "m")].map(|(slot, name)| int_param(ctx, slot, name));
    let lit = |value| int(ctx, value);
    let op = |op, left, right| infix(ctx, op, left, right);

    assert_eq!(op(Add, n, lit(1)), op(Add, lit(1), n));
    assert_eq!(
        op(Mul, op(Add, n, lit(1)), lit(4)),
        op(Add, op(Mul, n, lit(4)), lit(4))
    );
    assert_eq!(op(Add, n, n), op(Mul, lit(2), n));
    assert_eq!(op(Add, op(Sub, n, lit(1)), lit(1)), n);
    assert_eq!(op(Sub, n, n), lit(0));
    assert_eq!(op(Sub, op(Mul, lit(2), n), n), n);
    assert_eq!(op(Mul, n, m), op(Mul, m, n));
    assert_eq!(op(Sub, op(Add, n, m), m), n);
    assert_eq!(op(Mul, op(Mul, n, n), m), op(Mul, n, op(Mul, m, n)));
    assert_eq!(
        op(Mul, op(Add, n, lit(1)), op(Sub, n, lit(1))),
        op(Sub, op(Mul, n, n), lit(1))
    );
    assert_eq!(op(Shl, n, lit(1)), op(Mul, lit(2), n));

    // Negation and `//` are atoms of the sum, and a quotient by one is its
    // dividend.
    let negated = negated_by(ctx, n);
    assert_ne!(op(Add, negated, n), lit(0));
    assert_ne!(op(Sub, lit(0), n), negated);
    assert_ne!(negated, op(Mul, lit(-1), n));
    assert_ne!(negated_by(ctx, negated), n);
    assert_eq!(op(FloorDiv, n, lit(1)), n);
    assert_ne!(op(Mul, op(FloorDiv, n, lit(2)), lit(2)), n);

    let other = read(ctx, &binder("g", 0, "n"), named_types::int(ctx));
    assert_ne!(op(Add, n, lit(1)), op(Add, other, lit(1)));
}

/// A `//`, `%`, or `**` of a `SIMD` value is the application of its dunder, which
/// a caller that knows the dunder's symbol builds. Over an `index`, `//` is an
/// operator, and over two literals each folds.
#[test]
fn a_dunder_that_is_no_builtin_is_no_operator() {
    let ctx = &registered_context();
    let n = int_param(ctx, 0, "n");
    let index = read(ctx, &binder("f", 1, "i"), IndexType::get(ctx).into());
    let literal = |value: i64| held(ctx, PayloadValue::IntLiteral(value.to_string()));
    for (op, folded) in [
        (InfixOp::FloorDiv, 3),
        (InfixOp::Mod, 1),
        (InfixOp::Pow, 49),
    ] {
        for left in [n, int(ctx, 7), literal(7)] {
            let refused = operator::infix(ctx, op, left, int(ctx, 2));
            assert!(matches!(refused, Err(ParamError::Unsupported(_))));
        }
        let value = operator::infix(ctx, op, literal(7), literal(2));
        assert_eq!(value, Ok(literal(folded)));
    }
    let two = held(ctx, PayloadValue::Index(2));
    let halved = operator::infix(ctx, InfixOp::FloorDiv, index, two).expect("an operator");
    assert_eq!(
        halved.operator(ctx),
        Some((ParamOp::FloorDiv, &[index, two][..]))
    );
    assert!(operator::infix(ctx, InfixOp::Pow, index, two).is_err());
}

/// A cast or a splat to its operand's own type is that operand, as upstream's
/// `foldCast` and `foldSIMDSplat` have it, so the `Int` that
/// `SIMD.__init__(SIMDLength)`'s body creates is the lane count's.
#[test]
fn a_conversion_to_its_operands_type_is_the_operand() {
    let ctx = &registered_context();
    let int_storage = storage(ctx, Dtype::Int, 1);
    let raw = param(ctx, 0, "raw", int_storage);
    assert_eq!(CastAttr::get(ctx, raw, int_storage), Ok(raw));
    assert_eq!(SIMDSplatAttr::get(ctx, raw, int_storage), Ok(raw));
    for ty in [storage(ctx, Dtype::Int, 4), storage(ctx, Dtype::Int32, 1)] {
        assert_ne!(CastAttr::get(ctx, raw, ty), Ok(raw));
    }
    let four = storage(ctx, Dtype::Int, 4);
    assert_ne!(SIMDSplatAttr::get(ctx, raw, four), Ok(raw));
}

/// The difference of two `UInt`s is no sum, as upstream keeps `pop.simd_sub`
/// for a dtype that is not signed, and a scalar and its storage agree on it.
#[test]
fn an_unsigned_difference_is_an_atom() {
    let ctx = &registered_context();
    let ty = named_types::uint(ctx);
    let [n, m] = [(0, "n"), (1, "m")].map(|(slot, name)| param(ctx, slot, name, ty));
    let difference = infix(ctx, InfixOp::Sub, n, m);
    assert!(difference.isa::<SIMDSubAttr>(ctx));
    assert_ne!(infix(ctx, InfixOp::Add, difference, m), n);
    let stored = |value| extract(ctx, value, storage(ctx, Dtype::UInt, 1));
    let storages = SIMDSubAttr::get(ctx, stored(n), stored(m)).expect("a difference");
    assert_eq!(create(ctx, storages, ty), difference);
    assert_eq!(stored(difference), storages);
}

/// A product that would expand past the budget is refused: the square of a
/// sum of 70 terms has 2,485 monomials, and its cube more than the limit.
#[test]
fn an_expansion_has_a_budget() {
    let ctx = &registered_context();
    let sum = (1..70).fold(int_param(ctx, 0, "a0"), |sum, slot| {
        let next = int_param(ctx, slot, &format!("a{slot}"));
        infix(ctx, InfixOp::Add, sum, next)
    });
    let squared = infix(ctx, InfixOp::Mul, sum, sum);
    let limit = MAX_MONOMIALS;
    assert_eq!(
        operator::infix(ctx, InfixOp::Mul, squared, sum),
        Err(ParamError::Budget { limit })
    );
}

/// A term that cancels against itself keeps the error its evaluation is, and a
/// rebuild keeps the canceled term where an operator would drop it.
#[test]
fn a_canceled_partial_term_is_kept() {
    let ctx = &registered_context();
    let [n, m] = [(0, "n"), (1, "m")].map(|(slot, name)| int_param(ctx, slot, name));
    let refused = infix(ctx, InfixOp::Shl, int(ctx, 1), int(ctx, -1));
    let product = infix(ctx, InfixOp::Mul, m, refused);
    let canceled = infix(ctx, InfixOp::Sub, product, product);
    assert_ne!(canceled, int(ctx, 0));
    let rebuild = |op, operands: &[_]| operator::rebuild(ctx, op, operands, n.ty(ctx));
    let shifted = rebuild(ParamOp::Add, &[canceled, n]).expect("rebuilds");
    assert_ne!(shifted, n);
    for kept in [canceled, shifted, product, infix(ctx, InfixOp::Mul, n, m)] {
        let Some((op, operands)) = kept.operator(ctx) else {
            panic!("an operator is kept");
        };
        assert_eq!(rebuild(op, operands), Ok(kept));
    }
    assert_eq!(rebuild(ParamOp::Mul, &[int(ctx, 0), n]), Ok(int(ctx, 0)));
}

/// The casts between an `Int`'s storage and `index` distribute over a sum and
/// cancel, as the pin identifies them (`assets/ok/mlir_index_parameter.mojo`).
#[test]
fn builtin_casts_distribute_and_cancel() {
    let ctx = &registered_context();
    let [k, j] = [(0, "k"), (1, "j")].map(|(slot, name)| int_param(ctx, slot, name));
    let i = param(ctx, 2, "i", IndexType::get(ctx).into());
    let to = |value| CastToBuiltinAttr::get(ctx, value).expect("a builtin value");
    let from = |value| CastFromBuiltinAttr::get(ctx, value).expect("a storage");
    let created = |index| struct_value::int_of_index(ctx, index).expect("an index is an Int");
    let sum = infix(ctx, InfixOp::Add, k, j);
    assert_eq!(to(sum), infix(ctx, InfixOp::Add, to(j), to(k)));
    assert_eq!(created(to(k)), k);
    assert_eq!(to(from(i)), i);
    assert_eq!(to(created(i)), i);

    let dtype = param(ctx, 3, "d", DTypeType::get(ctx).into());
    let code = DTypeToUI8Attr::get(ctx, dtype).expect("a code");
    assert_eq!(DTypeFromUI8Attr::get(ctx, code), Ok(dtype));
    assert_eq!(to(from(code)), code);
}

/// Reading an `Int`'s storage and creating one from it are inverse over every
/// sum, so a builtin body's storage arithmetic is the arithmetic it implements.
#[test]
fn an_ints_storage_is_inverse_to_its_creation() {
    let ctx = &registered_context();
    let ty = storage(ctx, Dtype::Int, 1);
    let [n, m] = [(0, "n"), (1, "m")].map(|(slot, name)| int_param(ctx, slot, name));
    let read = |value| extract(ctx, value, ty);
    let created = |storage| struct_value::scalar_from_storage(ctx, storage).expect("an Int");
    let sum = infix(ctx, InfixOp::Add, n, m);
    let stored = infix(ctx, InfixOp::Add, read(n), read(m));
    assert_eq!(stored.ty(ctx), ty);
    assert_eq!(read(sum), stored);
    for value in [n, sum, int(ctx, 3)] {
        assert_eq!(created(read(value)), value);
    }
    let i = param(ctx, 2, "i", IndexType::get(ctx).into());
    let index = struct_value::int_of_index(ctx, i).expect("an index is an Int");
    let two = held(ctx, PayloadValue::IntLiteral("2".to_string()));
    let cast = CastFromBuiltinAttr::get(ctx, i).expect("a storage");
    assert_eq!(
        read(infix(ctx, InfixOp::Mul, two, index)),
        infix(ctx, InfixOp::Mul, two, cast)
    );
}

/// `&`, `|`, and `^` have one form over a `Bool` and over its storage, with the
/// identities the pin folds and none it keeps: `b ^ b`, `b | ~b`, and `b & c`
/// against `b and c` stay apart.
#[test]
fn a_bool_operator_has_one_form_in_both_domains() {
    let ctx = &registered_context();
    let bools = [(0, "b"), (1, "c"), (2, "d")]
        .map(|(slot, name)| param(ctx, slot, name, named_types::bool(ctx)));
    let ty = storage(ctx, Dtype::Bool, 1);
    let storages = bools.map(|value| extract(ctx, value, ty));
    let domains = [(bools, BoolDomain::Bool), (storages, BoolDomain::Storage)];
    for ([b, c, d], domain) in domains {
        let truth = |value| boolean::bool_constant(ctx, domain, value);
        let and = |x, y| get(ctx, ParamOp::BitAnd, &[x, y]);
        let or = |x, y| get(ctx, ParamOp::BitOr, &[x, y]);
        let xor = |x, y| get(ctx, ParamOp::BitXor, &[x, y]);
        let not = |x| xor(x, truth(true));
        assert_eq!(and(b, c), and(c, b));
        assert_eq!(or(b, c), or(c, b));
        assert_eq!(xor(b, c), xor(c, b));
        assert_eq!(and(b, and(c, d)), and(and(b, c), d));
        assert_eq!(xor(xor(b, c), d), xor(d, xor(c, b)));
        assert_eq!([and(b, b), or(b, b), not(not(b))], [b; 3]);
        assert_eq!([and(b, truth(true)), or(b, truth(false))], [b; 2]);
        assert_eq!(and(b, truth(false)), truth(false));
        assert_eq!(or(b, truth(true)), truth(true));
        assert_eq!(and(and(b, c), not(b)), truth(false));
        assert_ne!(or(b, not(b)), truth(true));
        assert_ne!(xor(b, b), truth(false));
        assert_eq!(and(b, c).ty(ctx), boolean::domain_type(ctx, domain));
    }
    let [b, c, d] = bools;
    let both = get(ctx, ParamOp::BitAnd, &[b, c]);
    let chained = infix(ctx, InfixOp::And, b, c);
    assert_ne!(both, chained);
    let inverted = boolean::not(ctx, b).expect("negates");
    let selected = get(ctx, ParamOp::Cond, &[c, b, d]);
    let known = held(ctx, PayloadValue::Bool(true));
    for value in [b, both, inverted, selected, chained, known] {
        let stored = extract(ctx, value, ty);
        assert_eq!(stored.ty(ctx), ty);
        assert_eq!(create(ctx, stored, named_types::bool(ctx)), value);
    }
}

/// The reductions a `SIMD` comparison's body makes of a lane compare are the
/// source comparisons, as the pin folds them: `__eq__`'s
/// `reduce_and(x.eq(y))` is `v == w`, and `__lt__`'s
/// `reduce_or(x.lt(y).ne(0))` is `v < w`. A shape no body makes is kept.
#[test]
fn a_reduced_lane_compare_is_the_source_comparison() {
    let ctx = &registered_context();
    let compare = |predicate, left, right| {
        comparison::simd_cmp(ctx, predicate, left, right).expect("two storages compare")
    };
    let reduce = |reduction, mask| {
        let reduced = comparison::simd_reduce(ctx, reduction, mask).expect("a mask reduces");
        create(ctx, reduced, named_types::bool(ctx))
    };
    let [(v, x), (w, y)] = vectors(ctx, 1);
    assert_eq!(
        compare(CmpPredicate::Gt, x, y),
        compare(CmpPredicate::Lt, y, x)
    );
    assert_eq!(
        compare(CmpPredicate::Ge, x, y),
        compare(CmpPredicate::Le, y, x)
    );
    let equal = compare(CmpPredicate::Eq, x, y);
    assert_eq!(equal, compare(CmpPredicate::Eq, y, x));
    for reduction in [SimdReduction::And, SimdReduction::Or] {
        assert_eq!(reduce(reduction, equal), infix(ctx, InfixOp::Eq, v, w));
    }
    let less = compare(CmpPredicate::Lt, x, y);
    let falses = lanes(ctx, Dtype::Bool, vec![PayloadLane::Bool(false)]);
    let truth = compare(CmpPredicate::Ne, less, falses);
    let source = infix(ctx, InfixOp::Lt, v, w);
    assert_eq!(reduce(SimdReduction::Or, truth), source);
    let unequal = compare(CmpPredicate::Ne, x, y);
    assert_eq!(
        reduce(SimdReduction::Or, unequal),
        infix(ctx, InfixOp::Ne, v, w)
    );
    let any = reduce(SimdReduction::Or, less);
    assert_ne!(any, source);
    assert_eq!(any, reduce(SimdReduction::And, less));

    let [(v, x), (w, y)] = vectors(ctx, 4);
    let equal = compare(CmpPredicate::Eq, x, y);
    let source = infix(ctx, InfixOp::Eq, v, w);
    assert_eq!(reduce(SimdReduction::And, equal), source);
    assert_ne!(reduce(SimdReduction::Or, equal), source);
    let unequal = compare(CmpPredicate::Ne, x, y);
    assert_ne!(
        reduce(SimdReduction::Or, unequal),
        infix(ctx, InfixOp::Ne, v, w)
    );
}

/// A lane-wise operator over two vectors' storages, created as the vector, is
/// the operator over the vectors, as the pin folds `SIMD.__add__`'s body.
#[test]
fn lane_arithmetic_over_storages_is_the_vectors_operator() {
    let ctx = &registered_context();
    for width in [1, 4] {
        let [(v, x), (w, y)] = vectors(ctx, width);
        let ty = simd(ctx, Dtype::Int32, width);
        for op in [ParamOp::Add, ParamOp::Mul, ParamOp::BitAnd] {
            let stored = get(ctx, op, &[x, y]);
            assert_eq!(create(ctx, stored, ty), get(ctx, op, &[v, w]));
        }
        let difference = SIMDSubAttr::get(ctx, x, y).expect("a difference");
        assert_eq!(create(ctx, difference, ty), infix(ctx, InfixOp::Sub, v, w));
        let negated = negated_by(ctx, x);
        assert_eq!(create(ctx, negated, ty), negated_by(ctx, v));
        let sum = create(ctx, get(ctx, ParamOp::Add, &[x, y]), ty);
        let stored = extract(ctx, sum, storage(ctx, Dtype::Int32, width));
        assert_eq!(
            create(ctx, get(ctx, ParamOp::Mul, &[stored, x]), ty),
            infix(ctx, InfixOp::Mul, infix(ctx, InfixOp::Add, v, w), v)
        );
        let one = held(ctx, PayloadValue::IntLiteral("1".to_string()));
        let ones = vec![PayloadLane::Int(Wide(1)); usize::try_from(width).expect("a width")];
        let ones = create(ctx, lanes(ctx, Dtype::Int32, ones), ty);
        assert_eq!(
            infix(ctx, InfixOp::Add, v, one),
            infix(ctx, InfixOp::Add, v, ones)
        );
    }
}

/// An operator over a parameter takes its value once the parameter is bound,
/// the opcode of `//` over constants among them.
#[test]
fn an_operator_folds_when_its_parameter_is_bound() {
    let ctx = &registered_context();
    let n = int_param(ctx, 0, "n");
    let mut bound = ParameterEvaluator::new();
    bound.set_decl_binding("f", 0, int(ctx, 8));
    let halved = infix(ctx, InfixOp::FloorDiv, n, int(ctx, 2));
    let shifted = infix(ctx, InfixOp::Add, halved, int(ctx, 1));
    assert_eq!(bound.evaluated_param(ctx, shifted), Ok(int(ctx, 5)));
    for (expr, value) in [
        (shifted, 5),
        (infix(ctx, InfixOp::Add, n, int(ctx, 1)), 9),
        (infix(ctx, InfixOp::Div, n, int(ctx, 3)), 2),
        (negated_by(ctx, n), -8),
    ] {
        assert_eq!(bound.rebound_param(ctx, expr), Ok(int(ctx, value)));
    }
}

/// A literal beside a scalar of an open dtype converts once the dtype closes.
#[test]
fn a_literal_beside_an_open_dtype_converts_when_it_closes() {
    let ctx = &registered_context();
    let dtype = param(ctx, 0, "dt", named_types::dtype(ctx));
    let one = held(ctx, domain::length_constant(1));
    let args = [dtype, one].map(PayloadTyArg::Val).to_vec();
    let x = param(ctx, 1, "x", applied(ctx, LangItem::Simd.linked(), args));
    let three = held(ctx, PayloadValue::IntLiteral("3".to_string()));
    let equal = infix(ctx, InfixOp::Eq, x, three);
    let closed = held(ctx, domain::dtype_constant(Dtype::Int32));
    for (value, answer) in [(3, true), (4, false)] {
        let lane = lanes(ctx, Dtype::Int32, vec![PayloadLane::Int(Wide(value))]);
        let mut bound = ParameterEvaluator::new();
        bound.set_decl_binding("f", 0, closed);
        bound.set_decl_binding("f", 1, create(ctx, lane, simd(ctx, Dtype::Int32, 1)));
        let answer = held(ctx, PayloadValue::Bool(answer));
        assert_eq!(bound.rebound_param(ctx, equal), Ok(answer));
    }
}

/// `variadic_ptrremove_map` undoes `variadic_ptr_map` over a pack still open
/// and over a known one, and an element of a rebound list is the operand
/// list's at the trait it is rebound to.
#[test]
fn a_list_operation_is_undone() {
    let ctx = &registered_context();
    let pack = param(ctx, 0, "Ts", list_type(ctx, TypeType::get(ctx).into()));
    let known = list::type_list(ctx, &[named_types::int(ctx), named_types::bool(ctx)]);
    for types in [pack, known] {
        let pointers = list::pointer_map(ctx, types, PayloadAddressSpace::GENERIC).expect("maps");
        assert_ne!(pointers, types);
        assert_eq!(list::pointer_remove(ctx, pointers), Ok(types));
    }
    assert!(list::pointer_remove(ctx, known).is_err());

    let pointers = list::pointer_map(ctx, pack, PayloadAddressSpace::GENERIC).expect("maps");
    let any = traits(ctx, &["AnyType"]);
    let target = list_type(ctx, any);
    let rebound = operator::get_typed(ctx, ParamOp::Rebind, &[pointers], target).expect("rebinds");
    let i = int_param(ctx, 1, "i");
    let element = ParamListGetAttr::get(ctx, rebound, i, None, None).expect("an element");
    assert!(!element.isa::<ParamListGetAttr>(ctx));
    assert_eq!(
        ParamListGetAttr::get(ctx, pointers, i, Some(any), None),
        Ok(element)
    );
}

/// A construction from a value's own fields is that value, as the pin shows
/// `SIMDLength(mlir_value=m._mlir_value)` as `m`. One from two values' fields,
/// under another name, or of another type is not.
#[test]
fn a_construction_of_a_values_own_fields_is_the_value() {
    let ctx = &registered_context();
    let [length, other] = ["L", "K"].map(|name| plain(ctx, name));
    let [m, k] = [(0, "m"), (1, "k")].map(|(slot, name)| param(ctx, slot, name, length));
    let field = |base, name| {
        struct_value::field(ctx, base, name, named_types::int(ctx)).expect("a field read")
    };
    let built = |ty, fields: &[PayloadField]| {
        let args = fields.iter().map(|field| field.value).collect();
        let spelling = struct_value::apply(ctx, "L.__init__", args, ty);
        struct_value::struct_value(ctx, fields, spelling)
    };
    let own = [held_at("v", field(m, "v")), held_at("w", field(m, "w"))];
    assert_eq!(built(length, &own), m);
    let mixed = [held_at("v", field(m, "v")), held_at("w", field(k, "w"))];
    let misnamed = [held_at("w", field(m, "v"))];
    for kept in [
        built(other, &own),
        built(length, &mixed),
        built(length, &misnamed),
    ] {
        assert!(matches!(
            kept.node(ctx),
            Some(PayloadNode::StructValue { .. })
        ));
    }
}

/// A construction holding a closed construction is the nested constant
/// (`AddressSpace(SIMDLength(3))`), and one that reads a parameter is none.
#[test]
fn a_nested_closed_construction_is_a_constant() {
    let ctx = &registered_context();
    let nested = |value| {
        ["L", "K"].iter().fold(value, |value, name| {
            let spelling = struct_value::apply(ctx, "init", vec![value], plain(ctx, name));
            struct_value::struct_value(ctx, &[held_at("v", value)], spelling)
        })
    };
    let frozen = struct_value::frozen(ctx, nested(int(ctx, 3))).expect("a constant");
    assert_eq!(value::spelled_value(ctx, &frozen), "K(L(3))");
    assert_eq!(
        struct_value::frozen(ctx, nested(int_param(ctx, 0, "n"))),
        None
    );
}

/// A read of a stored value is the value, stored before or after its parameter
/// is bound, and a read of an application's reference waits for its answer.
#[test]
fn a_loaded_store_is_the_stored_value() {
    let ctx = &registered_context();
    let n = int_param(ctx, 0, "n");
    let stored = StoreToMemAttr::get(ctx, n).expect("a reference builds");
    let closed = StoreToMemAttr::get(ctx, int(ctx, 2)).expect("a reference builds");
    assert_eq!(memory::load_from_mem(ctx, stored), Ok(n));
    assert_eq!(memory::load_from_mem(ctx, closed), Ok(int(ctx, 2)));
    let mut bound = ParameterEvaluator::new();
    bound.set_decl_binding("f", 0, int(ctx, 2));
    assert_eq!(bound.rebound_param(ctx, stored), Ok(closed));
    let ty = samples::reference(
        ctx,
        named_types::int(ctx),
        static_at(ctx, false).origin,
        OriginMutSlot::Known(false),
        PayloadAddressSpace::GENERIC,
    );
    let application = struct_value::apply(ctx, "get", vec![n], ty);
    let read = memory::load_from_mem(ctx, application).expect("a read builds");
    assert_eq!(read.ty(ctx), named_types::int(ctx));
    assert!(memory::load_from_mem(ctx, int(ctx, 2)).is_err());
}
