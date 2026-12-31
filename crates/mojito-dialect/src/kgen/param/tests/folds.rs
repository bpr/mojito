//! What each constructor gives over operands of every type it takes, recorded
//! in `folds/*.txt`: one fold a line, with its result's type or its refusal.
//!
//! `UPDATE_EXPECT=1` records what the constructors now give.

use std::fmt::Write as _;

use expect_test::{ExpectFile, expect_file};
use mojito_ast::ast::{Dtype, InfixOp};
use mojito_ast::lang_items::LangItem;
use pliron::context::Context;
use pliron::r#type::TypeHandle;

use super::super::value::{PayloadCell, PayloadLane, PayloadMemory, PayloadValueField, Wide};
use super::super::{
    ParamKey, PayloadPackPredicate, TrivialLifecycle, boolean, comparison, domain, generator, list,
    memory, operator, proposition, scalar, struct_value, target, type_value, value,
};
use super::{
    ParamListConcatAttr, ParamListContainsAttr, ParamListGetAttr, ParamListIndexOfAttr,
    ParamListSatisfiesAttr, ParamListSizeAttr, ParamListTabulateAttr, nested,
};
use crate::display::source;
use crate::interp::StoreToMemAttr;
use crate::kgen::param::attrs::{
    CastFromBuiltinAttr, CastToBuiltinAttr, ParamIndexRefAttr, SIMDSplatAttr,
};
use crate::kgen::param::error::ParamError;
use crate::kgen::param::lane::CtLane;
use crate::kgen::param::param_op::ParamOp;
use crate::kgen::param::target::{CompileTimeDefines, LayoutQuery, with_compile_time_defines};
use crate::kgen::param::type_value::{ReflectionQuery, TypeNameForm};
use crate::kgen::param::value::PayloadValue;
use crate::kgen::param_list::Parameter;
use crate::kgen::types::{
    DTypeType, SimdDtypeSlot, SimdType, SimdWidthSlot, StringType, TargetType, TypeType,
};
use crate::lit::application::{simd, vector};
use crate::lit::attrs::PayloadField;
use crate::mlir::{CmpPredicate, SimdReduction};
use crate::mojito::IndexType;
use crate::named_types;
use crate::pop::attrs::{
    CastAttr, DTypeFromUI8Attr, DTypeToUI8Attr, FloatLiteralBinAttr, FloatLiteralCmpAttr,
    FloatLiteralConvertAttr, FloatLiteralIsaAttr, FloatToIntLiteralAttr, IntLiteralBinAttr,
    IntLiteralCmpAttr, IntLiteralConvertAttr, IntToFloatLiteralAttr, SIMDNegAttr,
    SIMDReduceAndAttr, SIMDReduceOrAttr, SIMDSubAttr, StringConcatAttr, StringSizeAttr,
    VariadicToArrayAttr,
};
use crate::pop::enums::{
    FloatLiteralBinKind, FloatLiteralCmpPred, FloatLiteralSpecialValues, IntLiteralBinKind,
    IntLiteralCmpPred,
};
use crate::pop::types::{FloatLiteralType, IntLiteralType};
use crate::registered_context;
use crate::samples::{
    applied, binder, function, held, infix, int, list as declared, list_type, plain, read, shown,
    traits,
};
use crate::types::{PayloadDtype, PayloadTyArg};

type Fold = Result<ParamKey, ParamError>;

/// An operation over one operand with an attribute class of its own: its name
/// and the class's `get`.
type Operation = (&'static str, fn(&Context, ParamKey) -> Fold);

/// An operation over two operands, as [`Operation`] is over one.
type BinaryOperation = (&'static str, fn(&Context, ParamKey, ParamKey) -> Fold);

/// An operation over a type and a value, in either order.
type LiteralConvert = fn(&Context, TypeHandle, ParamKey) -> Fold;
type ValueConvert = fn(&Context, ParamKey, TypeHandle) -> Fold;

const TO_BUILTIN: Operation = ("cast_to_builtin", CastToBuiltinAttr::get);
const FROM_BUILTIN: Operation = ("cast_from_builtin", CastFromBuiltinAttr::get);
const NEGATION: Operation = ("simd_neg", SIMDNegAttr::get);
const DIFFERENCE: BinaryOperation = ("simd_sub", SIMDSubAttr::get);
const REDUCTIONS: [Operation; 2] = [
    ("simd_reduce_and", SIMDReduceAndAttr::get),
    ("simd_reduce_or", SIMDReduceOrAttr::get),
];

/// The folds of one test, one a line.
struct Table<'c> {
    ctx: &'c Context,
    text: String,
}

impl<'c> Table<'c> {
    const fn new(ctx: &'c Context) -> Self {
        Self {
            ctx,
            text: String::new(),
        }
    }

    fn section(&mut self, title: &str) {
        let line = if self.text.is_empty() { "" } else { "\n" };
        writeln!(self.text, "{line}# {title}").expect("writes");
    }

    fn line(&mut self, what: &str, result: &Fold) {
        writeln!(self.text, "{what} = {}", shown(self.ctx, result)).expect("writes");
    }

    /// `op` over `operands`, built and, where that differs, rebuilt.
    fn operator(&mut self, op: ParamOp, operands: &[ParamKey]) {
        let ctx = self.ctx;
        let spelled: Vec<_> = (operands.iter())
            .map(|operand| source(ctx, *operand).to_string())
            .collect();
        let what = format!("{}({})", op.name(), spelled.join(", "));
        let built = operator::get(ctx, op, operands);
        self.line(&what, &built);
        let rebuilt = operator::rebuild(ctx, op, operands, operands[0].ty(ctx));
        if rebuilt != built {
            self.line(&format!("  rebuilt {what}"), &rebuilt);
        }
    }

    /// `operation` over `operand`.
    fn class(&mut self, (name, get): Operation, operand: ParamKey) {
        let what = format!("{name}({})", source(self.ctx, operand));
        self.line(&what, &get(self.ctx, operand));
    }

    /// Each of `operations` over each of `operands`.
    fn classes(&mut self, operations: &[Operation], operands: &[ParamKey]) {
        for operation in operations {
            for operand in operands {
                self.class(*operation, *operand);
            }
        }
    }

    /// The operation `name`, which `get` builds, over every pair of `operands`.
    fn pairs(
        &mut self,
        (name, get): (&str, impl Fn(&Context, ParamKey, ParamKey) -> Fold),
        operands: &[ParamKey],
    ) {
        let ctx = self.ctx;
        for left in operands {
            for right in operands {
                let what = format!("{name}({}, {})", source(ctx, *left), source(ctx, *right));
                self.line(&what, &get(ctx, *left, *right));
            }
        }
    }

    /// The operation `name` that gives `operand` the type `ty`, which `get`
    /// builds.
    fn conversion(
        &mut self,
        (name, get): (&str, impl Fn(TypeHandle, ParamKey) -> Fold),
        ty: TypeHandle,
        operand: ParamKey,
    ) {
        let ctx = self.ctx;
        let what = format!("{name}({}, {})", source(ctx, ty), source(ctx, operand));
        self.line(&what, &get(ty, operand));
    }

    /// `op` over `operand` at the type `ty`.
    fn typed_operator(&mut self, op: ParamOp, operand: ParamKey, ty: TypeHandle) {
        let ctx = self.ctx;
        let (name, spelled) = (op.name(), source(ctx, operand));
        let what = format!("{name}[{}]({spelled})", source(ctx, ty));
        self.line(&what, &operator::get_typed(ctx, op, &[operand], ty));
    }

    /// Each of `ops` over every pair of `operands`, or over each of them.
    fn operators(&mut self, title: &str, ops: &[ParamOp], operands: &[ParamKey]) {
        self.section(title);
        for op in ops {
            for left in operands {
                if op.accepts_arity(1) {
                    self.operator(*op, &[*left]);
                    continue;
                }
                for right in operands {
                    self.operator(*op, &[*left, *right]);
                }
            }
        }
    }

    /// Every operator of a ring over every pair of `operands`, and the cast of
    /// each of them to a builtin value.
    fn ring(&mut self, title: &str, operands: &[ParamKey]) {
        self.operators(title, &RING, operands);
        self.pairs(DIFFERENCE, operands);
        self.classes(&[NEGATION, TO_BUILTIN], operands);
    }

    fn assert(&self, expected: &ExpectFile) {
        expected.assert_eq(&self.text);
    }
}

fn param(ctx: &Context, slot: usize, name: &str, ty: TypeHandle) -> ParamKey {
    read(ctx, &binder("f", slot, name), ty)
}

fn storage(ctx: &Context, dtype: Dtype, lanes: i64) -> TypeHandle {
    let dtype = SimdDtypeSlot::Known(PayloadDtype(dtype));
    SimdType::get(ctx, SimdWidthSlot::Known(lanes), dtype).into()
}

/// The storage of the vector type `ty`.
fn stored(ctx: &Context, ty: TypeHandle) -> TypeHandle {
    let held = domain::vector(ctx, ty).expect("a vector");
    SimdType::get(ctx, held.width, held.dtype).into()
}

/// The index a tabulation's element reads.
fn tabulate_index(ctx: &Context) -> ParamKey {
    ParamIndexRefAttr::get(ctx, 0, 0, named_types::int(ctx))
}

fn op(ctx: &Context, op: ParamOp, operands: &[ParamKey]) -> ParamKey {
    operator::get(ctx, op, operands).expect("the operator folds")
}

fn field(ctx: &Context, base: ParamKey, ty: TypeHandle) -> ParamKey {
    struct_value::field(ctx, base, "_mlir_value", ty).expect("a storage read")
}

fn literal(value: i64) -> PayloadValue {
    PayloadValue::IntLiteral(value.to_string())
}

fn float_literal(text: &str) -> PayloadValue {
    PayloadValue::FloatLiteral(text.to_string())
}

fn float(value: f64) -> PayloadValue {
    PayloadValue::Float(value.to_bits())
}

fn lanes(dtype: Dtype, lanes: Vec<PayloadLane>) -> PayloadValue {
    PayloadValue::Simd {
        dtype: PayloadDtype(dtype),
        lanes,
    }
}

fn shape(ctx: &Context, ty: TypeHandle) -> ParamKey {
    type_value::type_shape(ctx, ty, TypeType::get(ctx).into())
}

fn text(text: &str) -> PayloadValue {
    PayloadValue::KgenString(text.to_string())
}

/// A binder, a sum, a quotient with no value, and constants, of `Int`.
fn ints(ctx: &Context) -> Vec<ParamKey> {
    let n = param(ctx, 0, "n", named_types::int(ctx));
    vec![
        n,
        infix(ctx, InfixOp::Add, n, int(ctx, 1)),
        infix(ctx, InfixOp::FloorDiv, n, int(ctx, 0)),
        int(ctx, 0),
        int(ctx, 2),
        int(ctx, -7),
    ]
}

/// One operand of each type an operator takes or refuses.
fn mixed(ctx: &Context) -> Vec<ParamKey> {
    vec![
        param(ctx, 0, "n", named_types::int(ctx)),
        param(ctx, 1, "u", named_types::uint(ctx)),
        param(ctx, 2, "i", IndexType::get(ctx).into()),
        param(ctx, 3, "b", named_types::bool(ctx)),
        param(ctx, 4, "v", simd(ctx, Dtype::Float32, 4)),
        param(ctx, 5, "raw", storage(ctx, Dtype::Int, 1)),
        param(ctx, 6, "s", StringType::get(ctx).into()),
        param(ctx, 7, "T", TypeType::get(ctx).into()),
        param(ctx, 8, "p", plain(ctx, "L")),
        held(ctx, literal(2)),
        held(ctx, float_literal("5/2")),
        held(ctx, PayloadValue::Str("a".to_string())),
    ]
}

/// One value of each type a list, a proposition, or a query is asked of.
fn values(ctx: &Context) -> Vec<ParamKey> {
    let mut values = mixed(ctx);
    values.extend([
        param(ctx, 9, "Ts", list_type(ctx, TypeType::get(ctx).into())),
        param(ctx, 10, "vs", list_type(ctx, named_types::int(ctx))),
        shape(ctx, named_types::int(ctx)),
        held(ctx, PayloadValue::Type(named_types::bool(ctx))),
        held(
            ctx,
            PayloadValue::Tuple(nested(ctx, [1, 2].map(PayloadValue::Int))),
        ),
        held(ctx, types_value(ctx)),
    ]);
    values
}

fn types_value(ctx: &Context) -> PayloadValue {
    let types = [named_types::int(ctx), named_types::bool(ctx)];
    PayloadValue::Tuple(nested(ctx, types.map(PayloadValue::Type)))
}

const RING: [ParamOp; 10] = [
    ParamOp::Add,
    ParamOp::Mul,
    ParamOp::Div,
    ParamOp::FloorDiv,
    ParamOp::Mod,
    ParamOp::Shl,
    ParamOp::Shr,
    ParamOp::BitAnd,
    ParamOp::BitOr,
    ParamOp::BitXor,
];

const COMPARISONS: [ParamOp; 3] = [ParamOp::Eq, ParamOp::Lt, ParamOp::Le];

const LANE_COMPARES: [CmpPredicate; 4] = [
    CmpPredicate::Eq,
    CmpPredicate::Ne,
    CmpPredicate::Lt,
    CmpPredicate::Le,
];

#[test]
fn integer_operators() {
    let ctx = &registered_context();
    let mut table = Table::new(ctx);
    table.ring("Int", &ints(ctx));
    let u = param(ctx, 1, "u", named_types::uint(ctx));
    table.ring("UInt", &[u, held(ctx, PayloadValue::UInt(3))]);
    let i = param(ctx, 2, "i", IndexType::get(ctx).into());
    let sum = CastToBuiltinAttr::get(ctx, ints(ctx)[1]).expect("an index");
    let one = held(ctx, PayloadValue::Index(1));
    let indexes = [i, sum, one];
    table.operators("index", &[ParamOp::Add, ParamOp::Mul], &indexes);
    table.classes(&[FROM_BUILTIN], &indexes);
    let slot = param(ctx, 3, "v", IntLiteralType::get(ctx).into());
    let open = applied(
        ctx,
        LangItem::IntLiteral.linked(),
        vec![PayloadTyArg::Val(slot)],
    );
    let open = param(ctx, 4, "x", open);
    let big = PayloadValue::IntLiteral("-123456789012345678901234567890".to_string());
    table.ring("IntLiteral", &[open, held(ctx, literal(2)), held(ctx, big)]);
    let half = held(ctx, float_literal("5/2"));
    let zero = held(ctx, float_literal("0.0"));
    table.ring("FloatLiteral", &[half, zero]);
    let raw = param(ctx, 5, "raw", storage(ctx, Dtype::Int, 1));
    let n = field(ctx, ints(ctx)[0], storage(ctx, Dtype::Int, 1));
    table.ring("!kgen.scalar<index>", &[raw, n]);
    let byte = param(ctx, 6, "byte", named_types::ui8(ctx));
    table.section("ui8");
    table.class(FROM_BUILTIN, byte);
    let wide = [
        int(ctx, i64::MAX),
        int(ctx, i64::MIN),
        int(ctx, 1),
        int(ctx, 63),
    ];
    let ends = [ParamOp::Add, ParamOp::Mul, ParamOp::Shl];
    table.operators("at the ends of an Int", &ends, &wide);
    table.pairs(DIFFERENCE, &wide);
    table.assert(&expect_file!["folds/integer_operators.txt"]);
}

#[test]
fn operands_of_two_types() {
    let ctx = &registered_context();
    let mut table = Table::new(ctx);
    let ops = [ParamOp::Add, ParamOp::Eq];
    table.operators("every pair of types", &ops, &mixed(ctx));
    table.assert(&expect_file!["folds/operands_of_two_types.txt"]);
}

#[test]
fn boolean_operators() {
    let ctx = &registered_context();
    let mut table = Table::new(ctx);
    let ops = [
        ParamOp::BitAnd,
        ParamOp::BitOr,
        ParamOp::BitXor,
        ParamOp::BoolAnd,
        ParamOp::BoolOr,
        ParamOp::Eq,
        ParamOp::Lt,
    ];
    let b = param(ctx, 0, "b", named_types::bool(ctx));
    let c = param(ctx, 1, "c", named_types::bool(ctx));
    let not = boolean::not(ctx, b).expect("negates");
    let both = op(ctx, ParamOp::BoolAnd, &[b, c]);
    let [yes, no] = [true, false].map(|value| held(ctx, PayloadValue::Bool(value)));
    let bools = [b, not, both, yes, no];
    table.operators("Bool", &ops, &bools);
    table.classes(&[TO_BUILTIN], &bools);
    let scalar = storage(ctx, Dtype::Bool, 1);
    let raw = param(ctx, 2, "raw", scalar);
    let bit = param(ctx, 3, "bit", named_types::i1(ctx));
    let storages = [raw, field(ctx, b, scalar)];
    table.operators("!kgen.scalar<bool>", &ops, &storages);
    table.classes(&[TO_BUILTIN], &storages);
    table.section("i1");
    table.class(FROM_BUILTIN, bit);
    table.section("cond");
    let n = param(ctx, 4, "n", named_types::int(ctx));
    let ty = param(ctx, 5, "T", TypeType::get(ctx).into());
    let copyable = param(ctx, 6, "C", traits(ctx, &["Copyable"]));
    for condition in [b, yes, no, n] {
        for (left, right) in [
            (b, c),
            (c, c),
            (yes, no),
            (n, int(ctx, 3)),
            (n, b),
            (ty, copyable),
            (ty, shape(ctx, named_types::int(ctx))),
        ] {
            table.operator(ParamOp::Cond, &[condition, left, right]);
        }
    }
    table.section("short-circuit");
    let below = infix(ctx, InfixOp::Lt, n, int(ctx, 2));
    for (left, right) in [(b, c), (below, b), (yes, c), (no, c), (n, b)] {
        for (and, word) in [(true, "and"), (false, "or")] {
            let what = format!("{} {word} {}", source(ctx, left), source(ctx, right));
            table.line(&what, &boolean::short_circuit(ctx, and, left, right));
        }
    }
    table.assert(&expect_file!["folds/boolean_operators.txt"]);
}

/// The vectors a rule tells apart: a scalar, a vector, one of an open dtype,
/// and one of an open width.
fn vectors(ctx: &Context) -> Vec<TypeHandle> {
    let dtype = SimdDtypeSlot::Expr(param(ctx, 40, "dt", named_types::dtype(ctx)));
    let width = SimdWidthSlot::Expr(param(ctx, 41, "w", named_types::simd_length(ctx)));
    let int32 = SimdDtypeSlot::Known(PayloadDtype(Dtype::Int32));
    vec![
        named_types::uint(ctx),
        simd(ctx, Dtype::Float32, 4),
        vector(ctx, &dtype, &SimdWidthSlot::Known(1)).expect("a vector"),
        vector(ctx, &int32, &width).expect("a vector"),
    ]
}

#[test]
fn comparisons_and_reductions() {
    let ctx = &registered_context();
    let mut table = Table::new(ctx);
    table.operators("Int", &COMPARISONS, &ints(ctx));
    let texts = ["a", "b"].map(|text| held(ctx, PayloadValue::Str(text.to_string())));
    table.operators("StringLiteral", &COMPARISONS, &texts);
    let types = [named_types::int(ctx), plain(ctx, "Box")];
    let types = types.map(|ty| held(ctx, PayloadValue::Type(ty)));
    table.operators("a type", &COMPARISONS, &types);
    let dtypes = [Dtype::Int, Dtype::Float32].map(|it| domain::dtype_constant(ctx, it));
    table.operators("DType", &COMPARISONS, &dtypes);
    for (at, ty) in vectors(ctx).into_iter().enumerate() {
        let title = format!("{} and its storage", source(ctx, ty));
        let v = param(ctx, 10 + at, "v", ty);
        table.operators(&title, &COMPARISONS, &[v]);
        let stored = stored(ctx, ty);
        let raw = param(ctx, 20 + at, "raw", stored);
        let own = field(ctx, v, stored);
        for predicate in LANE_COMPARES {
            for (left, right) in [(own, raw), (raw, own), (own, own)] {
                let compared = comparison::simd_cmp(ctx, predicate, left, right);
                let [l, r] = [left, right].map(|side| source(ctx, side));
                table.line(&format!("lanes {}({l}, {r})", predicate.name()), &compared);
                let Ok(mask) = compared else {
                    continue;
                };
                table.classes(&REDUCTIONS, &[mask]);
            }
        }
    }
    let mask = |value: &[bool]| {
        let lanes = value.iter().map(|lane| PayloadLane::Bool(*lane)).collect();
        let ty = storage(ctx, Dtype::Bool, value.len() as i64);
        value::typed_constant(ctx, held(ctx, self::lanes(Dtype::Bool, lanes)), ty).expect("a mask")
    };
    let masks = [
        mask(&[true]),
        mask(&[true; 4]),
        mask(&[false; 4]),
        mask(&[true, false]),
    ];
    table.section("masks");
    table.classes(&REDUCTIONS, &masks);
    table.section("by a predicate");
    let n = param(ctx, 0, "n", storage(ctx, Dtype::Int, 1));
    let m = param(ctx, 1, "m", storage(ctx, Dtype::Int, 1));
    for predicate in [
        CmpPredicate::Eq,
        CmpPredicate::Ne,
        CmpPredicate::Lt,
        CmpPredicate::Le,
        CmpPredicate::Gt,
        CmpPredicate::Ge,
        CmpPredicate::Ult,
        CmpPredicate::Ule,
        CmpPredicate::Ugt,
        CmpPredicate::Uge,
    ] {
        let what = format!("{predicate:?}(n, m)");
        table.line(&what, &comparison::simd_cmp(ctx, predicate, n, m));
    }
    for reduction in [SimdReduction::And, SimdReduction::Or] {
        for mask in masks {
            let what = format!("{reduction:?}({})", source(ctx, mask));
            table.line(&what, &comparison::simd_reduce(ctx, reduction, mask));
        }
    }
    table.assert(&expect_file!["folds/comparisons_and_reductions.txt"]);
}

/// Constants folded without a parameter around them, each form a scalar rule
/// tells apart.
#[test]
fn constant_folds() {
    let ctx = &registered_context();
    let int32 = |lanes: &[i64]| {
        let lanes = lanes
            .iter()
            .map(|lane| PayloadLane::Int(Wide((*lane).into())));
        self::lanes(Dtype::Int32, lanes.collect())
    };
    let float32 = |held: &[f64]| {
        let lanes = held.iter().map(|lane| PayloadLane::Float(lane.to_bits()));
        self::lanes(Dtype::Float32, lanes.collect())
    };
    let uint8 = lanes(
        Dtype::UInt8,
        [255, 1].map(|lane| PayloadLane::Int(Wide(lane))).to_vec(),
    );
    let mask = lanes(
        Dtype::Bool,
        vec![PayloadLane::Bool(true), PayloadLane::Bool(false)],
    );
    let pairs = [
        [PayloadValue::Int(-7), PayloadValue::Int(2)],
        [PayloadValue::Int(i64::MIN), PayloadValue::Int(-1)],
        [PayloadValue::Int(1), PayloadValue::Int(0)],
        [PayloadValue::UInt(3), PayloadValue::UInt(5)],
        [literal(-7), literal(2)],
        [literal(1), float_literal("5/2")],
        [float_literal("1/3"), float_literal("0.0")],
        [float(2.5), float(-0.0)],
        [float(f64::NAN), float(1.0)],
        [PayloadValue::Bool(true), PayloadValue::Bool(false)],
        [PayloadValue::Str("a".into()), PayloadValue::Str("b".into())],
        [int32(&[-7, 2]), int32(&[2, 2])],
        [int32(&[3]), int32(&[7])],
        [uint8.clone(), uint8],
        [float32(&[2.5, 1.0]), float32(&[2.5, f64::NAN])],
        [mask.clone(), mask],
        [Dtype::Int, Dtype::Float32].map(|dtype| {
            let dtype = domain::dtype_constant(ctx, dtype);
            dtype.value(ctx).expect("a constant").clone()
        }),
        [PayloadValue::Int(1), PayloadValue::Str("a".into())],
        [PayloadValue::None, PayloadValue::None],
    ];
    let shown = |fold: Result<ParamKey, ParamError>| match fold {
        Ok(value) => value::spelled_constant(ctx, value),
        Err(error) => format!("error: {error}"),
    };
    let mut text = String::new();
    for pair in pairs {
        let [left, right] = pair.map(|value| held(ctx, value));
        let [l, r] = [left, right].map(|value| value::spelled_constant(ctx, value));
        writeln!(text, "# {l} and {r}").expect("writes");
        for infix in [
            InfixOp::Add,
            InfixOp::Sub,
            InfixOp::Mul,
            InfixOp::Div,
            InfixOp::FloorDiv,
            InfixOp::Mod,
            InfixOp::Pow,
            InfixOp::Shl,
            InfixOp::Shr,
            InfixOp::BitAnd,
            InfixOp::BitOr,
            InfixOp::BitXor,
            InfixOp::Eq,
            InfixOp::Lt,
            InfixOp::Ge,
            InfixOp::And,
        ] {
            let folded = shown(scalar::fold_infix(ctx, infix, left, right));
            let holds = scalar::comparison_holds(ctx, infix, left, right);
            let holds = holds.map_or(String::new(), |holds| format!(" ({holds})"));
            writeln!(text, "{infix:?} = {folded}{holds}").expect("writes");
        }
        for compare in COMPARISONS {
            let folded = shown(scalar::fold_lane_compare(ctx, compare, left, right));
            writeln!(text, "lanes {} = {folded}", compare.name()).expect("writes");
        }
        writeln!(text, "neg = {}", shown(scalar::fold_neg(ctx, left))).expect("writes");
        writeln!(text, "invert = {}", shown(scalar::fold_invert(ctx, left))).expect("writes");
        for (name, reduction) in [
            ("simd_reduce_and", SimdReduction::And),
            ("simd_reduce_or", SimdReduction::Or),
        ] {
            let folded = scalar::fold_mask_reduction(ctx, reduction, left)
                .map(|holds| ParamKey::boolean(ctx, holds));
            writeln!(text, "{name} = {}", shown(folded)).expect("writes");
        }
        text.push('\n');
    }
    expect_file!["folds/constant_folds.txt"].assert_eq(&text);
}

#[test]
fn literal_conversions() {
    let ctx = &registered_context();
    let mut table = Table::new(ctx);
    let mut types = vec![
        named_types::int(ctx),
        named_types::bool(ctx),
        plain(ctx, "L"),
        storage(ctx, Dtype::Int, 1),
        storage(ctx, Dtype::UInt8, 4),
        storage(ctx, Dtype::Bool, 4),
    ];
    types.extend(vectors(ctx));
    let ints = [
        param(ctx, 0, "i", IntLiteralType::get(ctx).into()),
        held(ctx, PayloadValue::PopIntLiteral("300".to_string())),
        held(ctx, PayloadValue::PopIntLiteral("0".to_string())),
    ];
    let floats = [
        param(ctx, 1, "f", FloatLiteralType::get(ctx).into()),
        held(ctx, PayloadValue::PopFloatLiteral("5/2".to_string())),
    ];
    for (name, get, literals) in [
        (
            "int_literal_convert",
            IntLiteralConvertAttr::get as LiteralConvert,
            &ints[..],
        ),
        (
            "float_literal_convert",
            FloatLiteralConvertAttr::get,
            &floats[..],
        ),
    ] {
        table.section(name);
        let convert = |ty, literal| get(ctx, ty, literal);
        for ty in &types {
            for literal in literals {
                table.conversion((name, convert), *ty, *literal);
            }
        }
        let n = param(ctx, 2, "n", named_types::int(ctx));
        table.conversion((name, convert), types[0], n);
    }
    let predicates: [Operation; 5] = [
        ("int_to_float_literal", IntToFloatLiteralAttr::get),
        ("float_to_int_literal", FloatToIntLiteralAttr::get),
        ("float_literal_isa_nan", |ctx, input| {
            FloatLiteralIsaAttr::get(ctx, FloatLiteralSpecialValues::Nan, input)
        }),
        ("float_literal_isa_neg_zero", |ctx, input| {
            FloatLiteralIsaAttr::get(ctx, FloatLiteralSpecialValues::NegZero, input)
        }),
        ("float_literal_isa_normal", |ctx, input| {
            FloatLiteralIsaAttr::get(ctx, FloatLiteralSpecialValues::Normal, input)
        }),
    ];
    let zero = held(ctx, PayloadValue::PopFloatLiteral("-0.0".to_string()));
    let operands = [ints[0], ints[1], floats[0], floats[1], zero];
    table.section("literal attributes");
    table.classes(&predicates, &operands);
    table.assert(&expect_file!["folds/literal_conversions.txt"]);
}

/// Every kind of the arithmetic and the comparisons of `!pop` literals.
#[test]
fn literal_operators() {
    let ctx = &registered_context();
    let mut table = Table::new(ctx);
    let constant = |digits: &str| held(ctx, PayloadValue::PopIntLiteral(digits.to_string()));
    let ints = [
        param(ctx, 0, "i", IntLiteralType::get(ctx).into()),
        constant("-7"),
        constant("0"),
        constant("123456789012345678901234567890"),
    ];
    let constant = |text: &str| held(ctx, PayloadValue::PopFloatLiteral(text.to_string()));
    let floats = [
        param(ctx, 1, "f", FloatLiteralType::get(ctx).into()),
        constant("5/2"),
        constant("0.0"),
    ];
    table.section("int_literal_bin");
    for kind in IntLiteralBinKind::ALL {
        let get = |ctx: &Context, lhs, rhs| IntLiteralBinAttr::get(ctx, lhs, rhs, *kind);
        table.pairs((kind.mnemonic(), get), &ints);
    }
    table.section("int_literal_cmp");
    for pred in IntLiteralCmpPred::ALL {
        let get = |ctx: &Context, lhs, rhs| IntLiteralCmpAttr::get(ctx, *pred, lhs, rhs);
        table.pairs((pred.mnemonic(), get), &ints);
    }
    table.section("float_literal_bin");
    for kind in FloatLiteralBinKind::ALL {
        let get = |ctx: &Context, lhs, rhs| FloatLiteralBinAttr::get(ctx, lhs, rhs, *kind);
        table.pairs((kind.mnemonic(), get), &floats);
    }
    table.section("float_literal_cmp");
    for pred in FloatLiteralCmpPred::ALL {
        let get = |ctx: &Context, lhs, rhs| FloatLiteralCmpAttr::get(ctx, *pred, lhs, rhs);
        table.pairs((pred.mnemonic(), get), &floats);
    }
    table.section("two kinds");
    let of_ints =
        |ctx: &Context, lhs, rhs| IntLiteralBinAttr::get(ctx, lhs, rhs, IntLiteralBinKind::Add);
    table.pairs(("add", of_ints), &[ints[1], floats[1]]);
    table.assert(&expect_file!["folds/literal_operators.txt"]);
}

/// A frozen `UInt8` vector of one lane.
fn byte(value: u8) -> PayloadValue {
    lanes(Dtype::UInt8, vec![PayloadLane::Int(Wide(value.into()))])
}

fn frozen(ctx: &Context, name: &str, fields: Vec<(&str, PayloadValue)>) -> PayloadValue {
    let fields = fields.into_iter().map(|(name, value)| PayloadValueField {
        name: name.to_string(),
        value: held(ctx, value),
    });
    PayloadValue::Struct {
        name: name.to_string(),
        fields: fields.collect(),
    }
}

fn pointer(cells: Vec<PayloadCell>, offset: i64) -> PayloadValue {
    PayloadValue::Pointer {
        memory: PayloadMemory::Slots(cells),
        offset,
    }
}

/// A view of `length` of the `bytes`, from `offset`.
fn view(ctx: &Context, bytes: &[u8], offset: i64, length: i64) -> PayloadValue {
    let cells = (bytes.iter()).map(|it| PayloadCell::Written(held(ctx, byte(*it))));
    let fields = vec![
        ("_data", pointer(cells.collect(), offset)),
        ("_len", PayloadValue::Int(length)),
    ];
    frozen(ctx, "View", fields)
}

/// A frozen `List` whose storage is `cells`, `length` of them initialized.
fn frozen_list(ctx: &Context, cells: Vec<PayloadCell>, length: i64) -> PayloadValue {
    let thin = frozen(ctx, "ThinAllocation", vec![("_ptr", pointer(cells, 0))]);
    let storage = frozen(ctx, "Allocation", vec![("_alloc", thin)]);
    let fields = vec![("_storage", storage), ("_len", PayloadValue::Int(length))];
    frozen(ctx, LangItem::List.linked(), fields)
}

#[test]
fn strings_dtypes_targets_and_memory() {
    let ctx = &registered_context();
    let mut table = Table::new(ctx);
    let string = param(ctx, 0, "text", StringType::get(ctx).into());
    let texts = ["", "é"].map(|it| held(ctx, text(it)));
    let strings = [string, texts[0], texts[1]];
    table.section("a string");
    table.classes(&[("string_size", StringSizeAttr::get)], &strings);
    for string in strings {
        table.operator(ParamOp::StringAddress, &[string]);
    }
    table.section("strings");
    for lhs in strings {
        for rhs in strings {
            let what = format!("string_concat({}, {})", source(ctx, lhs), source(ctx, rhs));
            table.line(&what, &StringConcatAttr::get(ctx, lhs, rhs));
        }
    }
    table.section("data_to_str");
    let views = [
        view(ctx, b"abc", 1, 2),
        view(ctx, b"abc", 2, 2),
        view(ctx, b"abc", -1, 1),
        view(ctx, &[0xff], 0, 1),
        PayloadValue::Tuple(nested(
            ctx,
            [view(ctx, b"abc", 0, 1), view(ctx, "é".as_bytes(), 0, 2)],
        )),
        PayloadValue::List(Vec::new()),
    ];
    for data in views {
        table.operator(ParamOp::DataToStr, &[texts[0], held(ctx, data)]);
    }
    let prefix = held(ctx, view(ctx, b"llvm.", 0, 5));
    let views = [view(ctx, b"xctpop", 1, 5), view(ctx, b".i8", 0, 3)];
    let views = PayloadValue::Tuple(nested(ctx, views));
    table.operator(ParamOp::DataToStr, &[prefix, held(ctx, views)]);
    table.section("dtypes");
    let dtype = param(ctx, 1, "dt", DTypeType::get(ctx).into());
    let code = param(ctx, 2, "code", named_types::ui8(ctx));
    let float32 = held(ctx, PayloadValue::Dtype(PayloadDtype(Dtype::Float32)));
    let from_code: Operation = ("dtype_from_ui8", DTypeFromUI8Attr::get);
    for operand in [dtype, float32, code] {
        table.class(("dtype_to_ui8", DTypeToUI8Attr::get), operand);
        if let Ok(code) = DTypeToUI8Attr::get(ctx, operand) {
            table.class(from_code, code);
        }
    }
    table.class(from_code, code);
    table.section("targets");
    let target = param(ctx, 3, "target", TargetType::get(ctx).into());
    let known = PayloadValue::KgenTarget(value::PayloadTarget {
        triple: "x86_64-unknown-linux-gnu".to_string(),
        stdlib_plugin: "default".to_string(),
        arch: "x86-64".to_string(),
        features: "+avx,-sse4a".to_string(),
        data_layout: "e-m:e-i64:64".to_string(),
        index_bit_width: 64,
        simd_bit_width: 256,
    });
    for target in [target, held(ctx, known)] {
        for name in ["triple", "os", "simd_bit_width", "arch"] {
            table.operator(ParamOp::TargetGetField, &[target, held(ctx, text(name))]);
        }
        for name in ["avx", "sse4a", "neon"] {
            table.operator(ParamOp::TargetHasFeature, &[target, held(ctx, text(name))]);
        }
        table.operator(ParamOp::TargetHasFeature, &[target, string]);
    }
    table.section("get_env");
    let defines = [("DEFINED", "yes"), ("COUNT", "12")]
        .map(|(name, value)| (name.to_string(), value.to_string()));
    with_compile_time_defines(&CompileTimeDefines::new(defines.into()), || {
        for ty in [
            StringType::get(ctx).into(),
            IndexType::get(ctx).into(),
            named_types::i1(ctx),
        ] {
            for name in ["DEFINED", "COUNT", "MISSING"] {
                table.typed_operator(ParamOp::GetEnv, held(ctx, text(name)), ty);
            }
            table.typed_operator(ParamOp::GetEnv, string, ty);
        }
    });
    table.section("memory");
    let n = param(ctx, 4, "n", named_types::int(ctx));
    let stored = StoreToMemAttr::get(ctx, n).expect("a reference");
    let reference = param(ctx, 5, "r", stored.ty(ctx));
    for operand in [n, int(ctx, 5), dtype] {
        table.class(("store_to_mem", StoreToMemAttr::get), operand);
    }
    let kept = held(ctx, PayloadValue::StoreToMem(int(ctx, 5)));
    for operand in [reference, stored, kept, n] {
        table.operator(ParamOp::LoadFromMem, &[operand]);
        let what = format!("referent({})", source(ctx, operand));
        table.line(&what, &Ok(memory::referent(ctx, operand)));
    }
    table.assert(&expect_file!["folds/strings_dtypes_targets_and_memory.txt"]);
}

#[test]
fn casts_and_rebinds() {
    let ctx = &registered_context();
    let mut table = Table::new(ctx);
    let mut types: Vec<_> = (vectors(ctx).iter()).map(|ty| stored(ctx, *ty)).collect();
    types.extend([storage(ctx, Dtype::Int, 1), storage(ctx, Dtype::UInt8, 1)]);
    let raw = param(ctx, 0, "raw", storage(ctx, Dtype::Float32, 1));
    let half = value::typed_constant(
        ctx,
        held(
            ctx,
            lanes(Dtype::Float32, vec![PayloadLane::Float(2.5f64.to_bits())]),
        ),
        storage(ctx, Dtype::Float32, 1),
    );
    let n = param(ctx, 1, "n", named_types::int(ctx));
    for (name, get) in [
        ("simd_splat", SIMDSplatAttr::get as ValueConvert),
        ("cast", CastAttr::get),
    ] {
        table.section(name);
        for ty in &types {
            for value in [raw, half.clone().expect("a scalar"), n] {
                table.conversion((name, |ty, value| get(ctx, value, ty)), *ty, value);
            }
        }
    }
    table.section("rebind");
    let copyable = list_type(ctx, traits(ctx, &["Copyable"]));
    let types = list_type(ctx, TypeType::get(ctx).into());
    let copied = param(ctx, 2, "Cs", copyable);
    let any = param(ctx, 3, "Ts", types);
    for (ty, value) in [
        (named_types::bool(ctx), n),
        (named_types::int(ctx), n),
        (named_types::uint(ctx), int(ctx, 3)),
        (types, copied),
        (copyable, any),
        (types, held(ctx, types_value(ctx))),
    ] {
        table.typed_operator(ParamOp::Rebind, value, ty);
    }
    table.section("variadic_to_array");
    let ints = param(ctx, 4, "vs", list_type(ctx, named_types::int(ctx)));
    let known = PayloadValue::Tuple(vec![int(ctx, 4), int(ctx, 5)]);
    for list in [ints, held(ctx, known), any, n] {
        let to_array = |element, list| VariadicToArrayAttr::get(ctx, list, element);
        table.conversion(("variadic_to_array", to_array), named_types::int(ctx), list);
    }
    table.section("storages");
    let bit = param(ctx, 5, "bit", named_types::i1(ctx));
    let b = param(ctx, 6, "b", named_types::bool(ctx));
    let width = param(ctx, 7, "w", named_types::simd_length(ctx));
    for operand in [
        bit,
        b,
        n,
        width,
        param(ctx, 8, "i", storage(ctx, Dtype::Int, 1)),
    ] {
        let what = source(ctx, operand).to_string();
        let folds = [
            ("bool_of_i1", struct_value::bool_of_i1(ctx, operand)),
            ("i1_of_bool", struct_value::i1_of_bool(ctx, operand)),
            (
                "scalar_from_storage",
                struct_value::scalar_from_storage(ctx, operand),
            ),
            ("lane_count", list::lane_count(ctx, operand)),
        ];
        for (name, fold) in folds {
            table.line(&format!("{name}({what})"), &fold);
        }
    }
    table.assert(&expect_file!["folds/casts_and_rebinds.txt"]);
}

/// A type as a parameter, what is asked of one, and a member of one.
#[test]
fn propositions_and_queries() {
    let ctx = &registered_context();
    let mut table = Table::new(ctx);
    table.section("identity");
    let values = values(ctx);
    let named = domain::dtype_constant(ctx, Dtype::Int);
    let typed = named.retyped(ctx, DTypeType::get(ctx).into());
    let renamed = param(ctx, 0, "m", named_types::int(ctx));
    for (left, right) in [
        (values[0], values[0]),
        (values[0], renamed),
        (values[0], values[1]),
        (int(ctx, 1), int(ctx, 1)),
        (int(ctx, 1), int(ctx, 2)),
        (int(ctx, 2), values[9]),
        (named, typed),
        (values[14], values[15]),
        (values[7], values[15]),
    ] {
        let what = format!("{} is {}", source(ctx, left), source(ctx, right));
        table.line(&what, &Ok(proposition::identical(ctx, left, right)));
    }
    let int_type = named_types::int(ctx);
    for subject in &values {
        table.section(&source(ctx, *subject).to_string());
        table.line(
            "conforms",
            &proposition::conforms(ctx, *subject, "Copyable", None),
        );
        for lifecycle in [
            TrivialLifecycle::Movable,
            TrivialLifecycle::Copyable,
            TrivialLifecycle::Deinitable,
        ] {
            let fold = proposition::trivial(ctx, lifecycle, *subject);
            table.line(&format!("{lifecycle:?}"), &fold);
        }
        for query in [
            ReflectionQuery::IsStruct,
            ReflectionQuery::FieldCount,
            ReflectionQuery::FieldNames,
            ReflectionQuery::FieldTypes,
            ReflectionQuery::FieldIndex("x".to_string()),
            ReflectionQuery::FieldNamed("x".to_string()),
            ReflectionQuery::TypeName(TypeNameForm::Name {
                qualified_builtins: true,
            }),
            ReflectionQuery::TypeName(TypeNameForm::Base),
            ReflectionQuery::TypeName(TypeNameForm::Unqualified),
        ] {
            let what = format!("{query:?}");
            table.line(&what, &Ok(type_value::reflect(ctx, *subject, &query)));
        }
        let member = type_value::type_member(ctx, *subject, ("Tr", "K"), int_type);
        table.line("member", &Ok(member));
        let denoted = type_value::resolve(ctx, *subject);
        writeln!(table.text, "denotes {}", source(ctx, denoted)).expect("writes");
    }
    table.section("the target");
    table.line("target", &Ok(target::current_target(ctx)));
    for query in [LayoutQuery::Size, LayoutQuery::Align] {
        let fold = target::layout_query(ctx, query, values[7], target::current_target(ctx));
        table.line(&format!("{query:?}"), &Ok(fold));
    }
    table.assert(&expect_file!["folds/propositions_and_queries.txt"]);
}

#[test]
fn types_at_a_kind() {
    let ctx = &registered_context();
    let mut table = Table::new(ctx);
    for ty in shapes(ctx) {
        for kind in kinds(ctx) {
            let what = format!("{} at {}", source(ctx, ty), source(ctx, kind));
            table.line(&what, &Ok(type_value::type_shape(ctx, ty, kind)));
        }
    }
    table.assert(&expect_file!["folds/types_at_a_kind.txt"]);
}

/// The types a list or a selection is over: closed, open, and a function.
fn shapes(ctx: &Context) -> Vec<TypeHandle> {
    let int = named_types::int(ctx);
    let t = param(ctx, 7, "T", TypeType::get(ctx).into());
    vec![
        int,
        named_types::bool(ctx),
        function(ctx, &[int], int),
        traits(ctx, &["Copyable"]),
        type_value::resolve(ctx, t),
        applied(ctx, "Buf", vec![PayloadTyArg::Val(t)]),
    ]
}

/// The kinds a type is read at: `!kgen.type`, two traits, and one no type has.
fn kinds(ctx: &Context) -> [TypeHandle; 4] {
    [
        TypeType::get(ctx).into(),
        traits(ctx, &["Copyable"]),
        traits(ctx, &["Movable"]),
        named_types::int(ctx),
    ]
}

/// Lists of every form.
fn lists(ctx: &Context) -> Vec<ParamKey> {
    let int_type = named_types::int(ctx);
    let any = TypeType::get(ctx).into();
    let tuple = |values: Vec<PayloadValue>| held(ctx, PayloadValue::Tuple(nested(ctx, values)));
    let types = param(ctx, 9, "Ts", list_type(ctx, any));
    let copied = param(ctx, 10, "Cs", list_type(ctx, traits(ctx, &["Copyable"])));
    let ints = param(ctx, 11, "vs", list_type(ctx, int_type));
    let n = param(ctx, 0, "n", int_type);
    let index = tabulate_index(ctx);
    let twice = infix(ctx, InfixOp::Mul, index, int(ctx, 2));
    let element = ParamListGetAttr::get(ctx, types, index, None, None).expect("an element");
    let boxed = vec![PayloadTyArg::Ty(type_value::resolve(ctx, element))];
    let boxes = shape(ctx, applied(ctx, "Box", boxed));
    let tabulate =
        |count, element| ParamListTabulateAttr::get(ctx, count, element, None).expect("a list");
    let known = tuple([10, 20, 30].map(PayloadValue::Int).to_vec());
    vec![
        types,
        copied,
        ints,
        tuple(Vec::new()),
        known,
        held(ctx, types_value(ctx)),
        tuple(vec![literal(1), literal(2)]),
        tuple(vec![literal(1), float_literal("5/2")]),
        held(ctx, PayloadValue::List(vec![int(ctx, 1), int(ctx, 2)])),
        tabulate(n, twice),
        tabulate(int(ctx, 3), twice),
        tabulate(n, boxes),
        ParamListConcatAttr::get(ctx, &[known, ints]).expect("joins"),
        list::type_list(ctx, &shapes(ctx)),
        list::value_list(ctx, vec![n, int(ctx, 1)]).expect("a list"),
    ]
}

#[test]
fn elements_and_selections() {
    let ctx = &registered_context();
    let mut table = Table::new(ctx);
    let n = param(ctx, 0, "n", named_types::int(ctx));
    let width = param(ctx, 41, "w", named_types::simd_length(ctx));
    let indices = [
        int(ctx, -1),
        int(ctx, 0),
        int(ctx, 1),
        int(ctx, 13),
        held(ctx, PayloadValue::UInt(1)),
        held(ctx, PayloadValue::Index(1)),
        held(ctx, literal(1)),
        held(ctx, PayloadValue::Bool(true)),
        domain::length_constant(ctx, 1),
        n,
        tabulate_index(ctx),
        width,
    ];
    let int_type = named_types::int(ctx);
    for (title, types) in [
        ("types that differ", shapes(ctx)),
        ("one type twice", vec![int_type; 2]),
        ("no type", Vec::new()),
    ] {
        table.section(title);
        for index in indices {
            for kind in &kinds(ctx)[..2] {
                let what = format!("[{}] at {}", source(ctx, index), source(ctx, *kind));
                table.line(&what, &list::select(ctx, &types, index, *kind));
            }
        }
    }
    for list in lists(ctx) {
        table.section(&shown(ctx, &Ok(list)));
        for index in indices {
            let what = format!("[{}]", source(ctx, index));
            table.line(&what, &ParamListGetAttr::get(ctx, list, index, None, None));
        }
        for kind in kinds(ctx) {
            let what = format!("[0] at {}", source(ctx, kind));
            let element = ParamListGetAttr::get(ctx, list, int(ctx, 0), Some(kind), None);
            table.line(&what, &element);
        }
    }
    table.assert(&expect_file!["folds/elements_and_selections.txt"]);
}

#[test]
fn list_operations() {
    let ctx = &registered_context();
    let mut table = Table::new(ctx);
    let element = shape(ctx, named_types::int(ctx));
    let lists = lists(ctx);
    for held in &lists {
        table.section(&shown(ctx, &Ok(*held)));
        table.line("reversed", &list::reverse(ctx, *held));
        let space = crate::types::PayloadAddressSpace::GENERIC;
        let pointers = list::pointer_map(ctx, *held, space);
        table.line("pointers", &pointers);
        if let Ok(pointers) = pointers {
            table.line("pointees", &list::pointer_remove(ctx, pointers));
        }
        table.line("pointees of itself", &list::pointer_remove(ctx, *held));
        match list::elements(ctx, *held, None) {
            Ok(Some(elements)) => {
                for element in elements {
                    table.line("element", &Ok(element));
                }
            }
            Ok(None) => table.text.push_str("elements unknown\n"),
            Err(error) => writeln!(table.text, "elements: {error}").expect("writes"),
        }
        for kind in kinds(ctx) {
            let ty = list_type(ctx, kind);
            let what = format!("at {}", source(ctx, ty));
            table.line(&what, &Ok(list::list_at(ctx, *held, ty)));
        }
        table.line("Length", &ParamListSizeAttr::get(ctx, *held));
        let conforms = proposition::conforms(ctx, *held, "Copyable", None);
        table.line("Conforms(\"Copyable\")", &conforms);
        let movable = PayloadPackPredicate::Trivial(TrivialLifecycle::Movable);
        table.line(
            "Predicate { predicate: Trivial(Movable), all: true }",
            &Ok(ParamListSatisfiesAttr::get(ctx, *held, movable, true)),
        );
        let contains = ParamListContainsAttr::get(ctx, *held, element);
        table.line("contains Int", &Ok(contains));
        let index = ParamListIndexOfAttr::get(ctx, *held, element);
        table.line("index of Int", &Ok(index));
    }
    table.section("tabulated");
    let index = tabulate_index(ctx);
    for list in &lists {
        let Ok(element) = ParamListGetAttr::get(ctx, *list, index, None, None) else {
            continue;
        };
        let what = format!("each element of {}", source(ctx, *list));
        let count = ParamListSizeAttr::get(ctx, *list).expect("a list has a length");
        table.line(
            &what,
            &ParamListTabulateAttr::get(ctx, count, element, None),
        );
    }
    for count in [int(ctx, -1), held(ctx, PayloadValue::Bool(true))] {
        let what = format!("{} times", source(ctx, count));
        table.line(&what, &ParamListTabulateAttr::get(ctx, count, index, None));
    }
    table.section("joined");
    for left in &lists {
        for right in &lists {
            let what = format!("{} + {}", source(ctx, *left), source(ctx, *right));
            table.line(&what, &ParamListConcatAttr::get(ctx, &[*left, *right]));
        }
    }
    table.section("of values");
    for left in &values(ctx) {
        for right in [int(ctx, 1), element] {
            let what = format!("{}, {}", source(ctx, *left), source(ctx, right));
            table.line(&what, &list::value_list(ctx, vec![*left, right]));
        }
    }
    table.assert(&expect_file!["folds/list_operations.txt"]);
}

/// A field of each value, a struct value of each, and a constant generator
/// over each.
#[test]
fn struct_values_and_generators() {
    let ctx = &registered_context();
    let mut table = Table::new(ctx);
    let pair = held(ctx, frozen(ctx, "P", vec![("v", PayloadValue::Int(1))]));
    let mut bases = values(ctx);
    bases.extend([int(ctx, 3), held(ctx, PayloadValue::Bool(true)), pair]);
    let of_int = storage(ctx, Dtype::Int, 1);
    let list = declared(
        ctx,
        [Parameter::of_value(
            &binder("Twice", 0, "y"),
            named_types::int(ctx),
        )],
    );
    for base in bases {
        table.section(&shown(ctx, &Ok(base)));
        for name in ["_mlir_value", "v"] {
            table.line(name, &struct_value::field(ctx, base, name, of_int));
        }
        for owner in [
            named_types::int(ctx),
            named_types::bool(ctx),
            plain(ctx, "L"),
        ] {
            let spelling = struct_value::apply(ctx, "init", vec![base], owner);
            for name in ["_mlir_value", "v"] {
                let fields = [PayloadField {
                    name: name.to_string(),
                    value: base,
                }];
                let what = format!("{}({name})", source(ctx, owner));
                table.line(
                    &what,
                    &Ok(struct_value::struct_value(ctx, &fields, spelling)),
                );
            }
        }
        let made = generator::generator_constant(ctx, list.generator(), base);
        table.line("generator", &made);
    }
    table.section("collections");
    let written = |value| PayloadCell::Written(int(ctx, value));
    let array = PayloadValue::PopArray {
        element: named_types::int(ctx),
        elements: vec![int(ctx, 4), int(ctx, 5)],
    };
    for value in [
        frozen_list(ctx, vec![written(1), PayloadCell::Empty], 1),
        frozen_list(ctx, vec![written(1), PayloadCell::Empty], 2),
        frozen_list(ctx, Vec::new(), 0),
        frozen(ctx, LangItem::Array.linked(), vec![("_array", array)]),
    ] {
        let value = held(ctx, value);
        let what = format!("length of {}", source(ctx, value));
        table.line(&what, &ParamListSizeAttr::get(ctx, value));
    }
    table.assert(&expect_file!["folds/struct_values_and_generators.txt"]);
}

/// What a fold asks of a type.
#[test]
fn domains() {
    let ctx = &registered_context();
    let mut text = String::new();
    let mut types: Vec<_> = values(ctx).iter().map(|value| value.ty(ctx)).collect();
    types.extend(vectors(ctx));
    types.extend([
        storage(ctx, Dtype::Bool, 1),
        storage(ctx, Dtype::Bool, 4),
        storage(ctx, Dtype::Int, 1),
        named_types::i1(ctx),
        named_types::ui8(ctx),
        IntLiteralType::get(ctx).into(),
        traits(ctx, &["Copyable"]),
    ]);
    for ty in &types {
        let int = domain::int_domain(ctx, *ty);
        let bool = domain::bool_domain(ctx, *ty);
        let vector = domain::vector(ctx, *ty).is_some();
        let literal = domain::is_numeric_literal(ctx, *ty);
        writeln!(
            text,
            "{}: int {int:?}, bool {bool:?}, type {}, vector {vector}, literal {literal}",
            source(ctx, crate::display::ParameterType(*ty)),
            domain::is_type(ctx, *ty),
        )
        .expect("writes");
    }
    let kinds = |left: TypeHandle| {
        types
            .iter()
            .filter(move |it| domain::same_kind(ctx, left, **it))
    };
    for ty in &types {
        let shared: Vec<_> = kinds(*ty).map(|it| source(ctx, *it).to_string()).collect();
        writeln!(
            text,
            "{} shares a kind with {}",
            source(ctx, *ty),
            shared.join("; ")
        )
        .expect("writes");
    }
    expect_file!["folds/domains.txt"].assert_eq(&text);
}

/// A constant answers that it is one, whatever types it, and an expression
/// that it is none.
#[test]
fn a_constant_says_it_is_one() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let n = param(ctx, 0, "n", int_type);
    let one = int(ctx, 1);
    let stored = one.retyped(ctx, storage(ctx, Dtype::Int, 1));
    let mask = ParamKey::vector(ctx, Dtype::Bool, &vec![CtLane::Bool(true); 4]);
    let sum = infix(ctx, InfixOp::Add, n, one);
    for (key, constant) in [
        (one, true),
        (stored, true),
        (mask, true),
        (n, false),
        (sum, false),
    ] {
        assert_eq!(key.is_constant(ctx), constant, "{}", source(ctx, key));
    }
}

/// A fold reads its operands' values whatever types them, and its result has
/// the type its value has alone.
#[test]
fn a_fold_types_its_result_by_the_value() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let raw = |value| int(ctx, value).retyped(ctx, storage(ctx, Dtype::Int, 1));
    for operands in [[int(ctx, 2), int(ctx, 3)], [raw(2), raw(3)]] {
        let [left, right] = operands;
        let sum = scalar::fold_infix(ctx, InfixOp::Add, left, right);
        assert_eq!(sum, Ok(ParamKey::int(ctx, 5)));
        assert_eq!(scalar::fold_neg(ctx, left), Ok(ParamKey::int(ctx, -2)));
        let below = scalar::fold_infix(ctx, InfixOp::Lt, left, right);
        assert_eq!(below, Ok(ParamKey::boolean(ctx, true)));
    }
    let lanes = |value| ParamKey::vector(ctx, Dtype::Int32, &vec![CtLane::Int(value); 2]);
    let product = scalar::fold_infix(ctx, InfixOp::Mul, lanes(2), lanes(3));
    assert_eq!(product, Ok(lanes(6)));
    assert_eq!(ParamKey::int(ctx, 5).ty(ctx), int_type);
}
