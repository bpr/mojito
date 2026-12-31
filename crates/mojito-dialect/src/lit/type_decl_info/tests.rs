//! What the declarations of a module say of a type.

use std::collections::HashMap;

use mojito_ast::ast::{Dtype, InfixOp};

use super::*;
use crate::conformance::TrivialLifecycle;
use crate::declaration::{
    DeclaredStruct, DeclaredTrait, ExplicitDestroyObligation, StructConformance, StructMember,
    TraitDeclaration,
};
use crate::declarations::Declarations;
use crate::display::source;
use crate::import::GeneratorModule;
use crate::kgen::param::binder::ParamRef;
use crate::kgen::param::value::PayloadValue;
use crate::kgen::param::{ParamKey, PayloadBinder, list as lists, type_value::resolve};
use crate::kgen::param_list::Parameter;
use crate::kgen::parameter_evaluator::type_pack_type;
use crate::kgen::pog::{ConstraintKey, ConstraintPayload, PassingKind, PayloadOperand};
use crate::kgen::types::{
    DTypeType, DeferredType, NeverType, NoneType, PointerType, SimdDtypeSlot, SimdWidthSlot,
    StringType, TargetType,
};
use crate::library_names::MLIR_VALUE_FIELD;
use crate::lit::application::{pointer_over, static_pointer, vector};
use crate::lit::origin::{mut_cast, static_at};
use crate::lit::types::{MetaType, OriginMutSlot};
use crate::mojito::IndexType;
use crate::named_types;
use crate::pop;
use crate::registered_context;
use crate::samples::{
    applied, binder, held, infix, int, origin, origin_argument, origin_param, own_origin, pack,
    plain, read, structure, traits, type_param, type_read, visible_pack,
};
use crate::types::{PayloadAddressSpace, PayloadDtype, PayloadTyArg};

fn over(ctx: &Context, name: &str, types: &[TypeHandle]) -> TypeHandle {
    applied(
        ctx,
        name,
        types.iter().copied().map(PayloadTyArg::Ty).collect(),
    )
}

fn tuple_of(ctx: &Context, elements: Vec<TypeHandle>) -> TypeHandle {
    kgen::StructType::get(ctx, elements).into()
}

/// The unbounded type parameter `T` of `owner`, its first.
fn own_type(ctx: &Context, owner: &str) -> TypeHandle {
    type_read(ctx, &binder(owner, 0, "T"), &[])
}

fn own_param(ctx: &Context, owner: &str) -> Parameter {
    type_param(ctx, &binder(owner, 0, "T"), &[])
}

fn row(trait_name: &str, conditions: Vec<ConstraintKey>) -> StructConformance {
    StructConformance {
        trait_name: trait_name.to_string(),
        conditions,
    }
}

fn holds(ctx: &Context) -> Vec<ConstraintKey> {
    vec![ConstraintKey::new(ctx, ConstraintPayload::Bool(true))]
}

fn member(name: &str) -> StructMember {
    StructMember {
        member: name.to_string(),
        symbol: format!("Owner.{name}"),
    }
}

fn message() -> ExplicitDestroyObligation {
    ExplicitDestroyObligation {
        message: "destroy it".to_string(),
        declared: true,
        fields: HashMap::new(),
    }
}

fn refining(name: &str, parents: &[&str]) -> TraitDeclaration {
    TraitDeclaration {
        name: name.to_string(),
        module: "main".to_string(),
        linear_type_error_msg: (name != "Deinitable" && !parents.contains(&"Deinitable"))
            .then(|| TraitDeclaration::linear_message(name)),
        refines: parents.iter().map(ToString::to_string).collect(),
        requirements: Vec::new(),
    }
}

/// The declarations of a module, asked of a type.
struct Asked {
    ctx: Context,
    info: TypeDeclInfo,
}

impl Asked {
    /// The module of the structs and traits `declare` gives.
    fn of(declare: impl FnOnce(&Context) -> (Vec<DeclaredStruct>, Vec<TraitDeclaration>)) -> Self {
        let mut ctx = registered_context();
        let (structs, mut traits) = declare(&ctx);
        traits.sort_by(|left, right| left.name.cmp(&right.name));
        let declarations = Declarations {
            structs,
            traits: (traits.into_iter())
                .map(|declaration| DeclaredTrait {
                    param_list: TraitDeclaration::self_list(&ctx, &declaration.name).finish(&ctx),
                    declaration,
                    requirements: Vec::new(),
                })
                .collect(),
            ..Declarations::default()
        };
        let module = GeneratorModule::declaring(&mut ctx, &declarations)
            .expect("declares")
            .module();
        let info = TypeDeclInfo::of(&ctx, module).expect("reads");
        Self { ctx, info }
    }

    /// The field types of `ty`.
    fn fields(&self, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
        let fields = self.info.field_types(&self.ctx, ty)?;
        Some(fields.into_iter().map(|(_, field)| field).collect())
    }

    /// Each rule's answer for `ty`: copied by identity, register-passable,
    /// dropped by no code, copied by no code, and its field alone.
    fn answers(&self, ty: TypeHandle) -> [bool; 5] {
        let (ctx, info) = (&self.ctx, &self.info);
        [
            info.copy_is_identity(ctx, ty),
            info.register_passable(ctx, ty),
            info.drop_runs_no_code(ctx, ty),
            info.copy_runs_no_code(ctx, ty),
            info.flattened_singleton(ctx, ty),
        ]
        .map(|answer| answer.expect("answers"))
    }

    /// The type LLVM translation sees for `ty`.
    fn translated(&self, ty: TypeHandle) -> TypeHandle {
        self.info.translated_type(&self.ctx, ty)
    }

    fn drops_by_no_code(&self, ty: TypeHandle) -> bool {
        self.answers(ty)[2]
    }
}

/// `Tuple[*Ts]`, whose one field stores the elements, its pack the list and the
/// visible `TypeList`.
fn tuple(ctx: &Context) -> DeclaredStruct {
    let name = LangItem::Tuple.linked();
    let elements = tuple_of(ctx, vec![type_read(ctx, &binder(name, 0, "*Ts"), &[])]);
    let types = pack(type_param(ctx, &binder(name, 0, "Ts.values"), &[]));
    let types = types.passed(PassingKind::Inferred);
    let any = PayloadTyArg::Ty(MetaType::get(ctx, traits(ctx, &["AnyType"])).into());
    let visible = visible_pack(ctx, &binder(name, 1, "*Ts"), any, &types);
    structure(ctx, name, [types, visible], &[("storage", elements)])
}

/// A pack binds to the types an application spells one by one, and to the pack
/// it spreads. A list computed from the struct's own pack leaves the fields
/// open, and is not that pack.
#[test]
fn a_pack_s_field_holds_the_application_s_types() {
    let asked = Asked::of(|ctx| (vec![tuple(ctx)], Vec::new()));
    let ctx = &asked.ctx;
    let name = LangItem::Tuple.linked();
    let (int, bool) = (named_types::int(ctx), named_types::bool(ctx));
    let stored = |elements| Some(vec![tuple_of(ctx, elements)]);
    let pair = over(ctx, name, &[int, bool]);
    assert_eq!(asked.fields(pair), stored(vec![int, bool]));
    assert_eq!(asked.fields(over(ctx, name, &[pair])), stored(vec![pair]));
    assert_eq!(asked.fields(plain(ctx, name)), stored(Vec::new()));
    for spread in [
        type_read(ctx, &binder("f", 0, "*Us"), &["Copyable"]),
        type_read(ctx, &binder(name, 0, "*Ts"), &[]),
    ] {
        assert_eq!(
            asked.fields(over(ctx, name, &[spread])),
            stored(vec![spread])
        );
    }
    let types = type_pack_type(ctx, &[], None);
    let own = read(ctx, &binder(name, 0, "Ts"), types);
    let reversed = lists::reverse(ctx, own).expect("a list");
    let reversed = resolve(ctx, reversed);
    assert_eq!(asked.fields(over(ctx, name, &[reversed])), None);
}

/// LLVM translation sees a register-passable struct of one field as that field,
/// unwrapped again, and no `mut=` value in what it sees.
#[test]
fn a_type_is_translated_as_its_one_register_field() {
    let register_passable = |mut declared: DeclaredStruct| {
        declared.declaration.register_passable = true;
        declared
    };
    let asked = Asked::of(|ctx| {
        let int = named_types::int(ctx);
        let mutability = binder("View", 0, "mut");
        let slot = OriginMutSlot::of_binder(ctx, &PayloadBinder::from_ref(&mutability));
        let parameters = [
            Parameter::of_value(&mutability, named_types::bool(ctx)),
            origin_param(ctx, &binder("View", 1, "o"), slot),
        ];
        let view = structure(ctx, "View", parameters, &[("length", int), ("start", int)]);
        let one = |name| {
            let field = ("v", own_type(ctx, name));
            structure(ctx, name, [own_param(ctx, name)], &[field])
        };
        let pair = structure(ctx, "Pair", [], &[("a", int), ("b", int)]);
        let structs = vec![
            register_passable(one("Reg")),
            one("Mem"),
            register_passable(pair),
            view,
        ];
        (structs, Vec::new())
    });
    let ctx = &asked.ctx;
    let pair = plain(ctx, "Pair");
    let nested = over(ctx, "Reg", &[over(ctx, "Reg", &[pair])]);
    assert_eq!(asked.translated(nested), pair);
    for kept in [
        over(ctx, "Mem", &[pair]),
        tuple_of(ctx, vec![pair]),
        named_types::int(ctx),
        named_types::bool(ctx),
        NoneType::get(ctx).into(),
        IndexType::get(ctx).into(),
        named_types::i1(ctx),
    ] {
        assert_eq!(asked.translated(kept), kept);
    }
    let [mutable, immutable] = [true, false].map(|mutable| {
        let mutable = PayloadTyArg::Val(held(ctx, PayloadValue::Bool(mutable)));
        applied(
            ctx,
            "View",
            vec![mutable, origin_argument(ctx, static_storage(ctx))],
        )
    });
    assert_ne!(mutable, immutable);
    assert_eq!(asked.translated(mutable), asked.translated(immutable));
}

fn static_storage(ctx: &Context) -> ParamKey {
    static_at(ctx, false)
}

/// A field is read at the arguments, one naming the struct's own parameter
/// included, and a removed argument a field reads leaves the fields open.
#[test]
fn a_field_is_read_at_the_struct_s_arguments() {
    let own_length = binder("Counter", 1, "length");
    let counted = |ctx: &Context, length| applied(ctx, "Held", vec![PayloadTyArg::Val(length)]);
    let asked = Asked::of(|ctx| {
        let int = named_types::int(ctx);
        let length = read(ctx, &own_length, int);
        let parameters = [
            own_param(ctx, "Counter"),
            Parameter::of_value(&own_length, int),
        ];
        let fields = [
            ("value", own_type(ctx, "Counter")),
            ("held", counted(ctx, length)),
        ];
        let counter = structure(ctx, "Counter", parameters, &fields);
        (vec![counter], Vec::new())
    });
    let ctx = &asked.ctx;
    let int_type = named_types::int(ctx);
    let counter = |of, length| {
        let arguments = vec![PayloadTyArg::Ty(of), PayloadTyArg::Val(length)];
        applied(ctx, "Counter", arguments)
    };
    let length: ParamKey = read(ctx, &own_length, int_type);
    let next = infix(ctx, InfixOp::Add, length, int(ctx, 1));
    let own = own_type(ctx, "Counter");
    for (of, length) in [(int_type, int(ctx, 3)), (int_type, next), (own, length)] {
        let fields = asked.fields(counter(of, length));
        assert_eq!(fields, Some(vec![of, counted(ctx, length)]));
    }
    let PayloadTyArg::Val(removed) = PayloadTyArg::constant(ctx, PayloadValue::RemovedArg)
        .expect("a removed argument is a placeholder")
    else {
        panic!("a removed argument is a value");
    };
    assert_eq!(asked.fields(counter(int_type, removed)), None);
    assert_eq!(asked.fields(plain(ctx, "Undeclared")), None);
}

/// `Span[mut, T, origin]`, whose field is a pointer of its origin, at the
/// mutability the application gives.
#[test]
fn an_origin_and_its_mutability_are_the_application_s() {
    let data = |ctx: &Context, element, origin, slot| {
        let origin = mut_cast(ctx, origin, slot);
        let held = RefType::get(ctx, element, origin, PayloadAddressSpace::GENERIC);
        pointer_over(ctx, &held.deref(ctx)).expect("a pointer")
    };
    let asked = Asked::of(|ctx| {
        let mutability = binder("Span", 0, "mut");
        let slot = || OriginMutSlot::of_binder(ctx, &PayloadBinder::from_ref(&mutability));
        let t = binder("Span", 1, "T");
        let parameters = [
            Parameter::of_value(&mutability, named_types::bool(ctx)),
            type_param(ctx, &t, &[]),
            origin_param(ctx, &binder("Span", 2, "origin"), slot()),
        ];
        let field = data(
            ctx,
            type_read(ctx, &t, &[]),
            origin(ctx, &binder("Span", 2, "origin")),
            slot(),
        );
        let span = structure(ctx, "Span", parameters, &[("data", field)]);
        (vec![span], Vec::new())
    });
    let ctx = &asked.ctx;
    let int = named_types::int(ctx);
    let arguments = vec![
        PayloadTyArg::Val(held(ctx, PayloadValue::Bool(true))),
        PayloadTyArg::Ty(int),
        origin_argument(ctx, own_origin(ctx, 9)),
    ];
    let expected = data(ctx, int, own_origin(ctx, 9), OriginMutSlot::Known(true));
    assert_eq!(
        asked.fields(applied(ctx, "Span", arguments)),
        Some(vec![expected])
    );
}

/// A closed `SIMD` is its declared instance, and an open one its template.
#[test]
fn a_vector_is_its_instance_or_its_template() {
    let asked = Asked::of(|ctx| {
        let name = LangItem::Simd.linked();
        let instance = member_table_name(ctx, named_types::int(ctx)).expect("an instance");
        let field = IndexType::get(ctx).into();
        let dtype = Parameter::of_value(&binder(name, 0, "dtype"), named_types::dtype(ctx));
        let length = binder(name, 1, "length");
        let length = Parameter::of_value(&length, named_types::simd_length(ctx));
        let fields = [(MLIR_VALUE_FIELD, field), ("rest", field)];
        let template = structure(ctx, name, [dtype, length], &fields);
        let mut declared = structure(ctx, &instance, [], &fields[..1]);
        declared.declaration.transparent_wrapper = true;
        (vec![template, declared], Vec::new())
    });
    let ctx = &asked.ctx;
    let int = named_types::int(ctx);
    let width = read(ctx, &binder("f", 0, "n"), named_types::simd_length(ctx));
    let dtype = SimdDtypeSlot::Known(PayloadDtype(Dtype::Int));
    let open = vector(ctx, &dtype, &SimdWidthSlot::Expr(width)).expect("a vector");
    assert!(asked.answers(int)[4]);
    assert!(!asked.answers(open)[4]);
    assert_eq!(asked.fields(int).map(|fields| fields.len()), Some(1));
    assert_eq!(asked.fields(open).map(|fields| fields.len()), Some(2));
    let position = |field| asked.info.field_position(ctx, int, field);
    assert_eq!(position(MLIR_VALUE_FIELD), Some(0));
    assert_eq!(position("rest"), None);
}

/// Each type the compiler knows is judged by its shape, and so is a tuple, a
/// pack, and a variant holding one beside an `Int`.
#[test]
fn a_type_that_names_no_struct_is_judged_by_its_shape() {
    let asked = Asked::of(|ctx| {
        let traits = vec![
            refining("Near", &[LangItem::TrivialRegisterPassable.linked()]),
            refining("Far", &["Near"]),
            refining("Passed", &[LangItem::RegisterPassable.linked()]),
            refining("Other", &["AnyType"]),
            refining("Looped", &["Looped"]),
        ];
        (vec![structure(ctx, "Owned", [], &[])], traits)
    });
    let ctx = &asked.ctx;
    let owned = plain(ctx, "Owned");
    let int = named_types::int(ctx);
    let array = |element| -> TypeHandle {
        pop::types::ArrayType::get(ctx, pop::types::ArraySizeSlot::Known(2), element).into()
    };
    let associated = ParamTypeBody::Assoc {
        base: type_read(ctx, &binder("f", 0, "T"), &[]),
        name: "Element".to_string(),
        args: Vec::new(),
    };
    let trivial = ["11110", "01110", "01110", "00110"];
    let borrowed = ["01110", "01110", "01110", "00110"];
    let memory = ["00110"; 4];
    let raw = ["01000", "01100", "01000", "00000"];
    let unknown = ["00000", "00100", "00000", "00000"];
    // Whether its `copy()` is a read of it, and the four's answers.
    let known: [(TypeHandle, bool, [&str; 4]); 19] = [
        (IndexType::get(ctx).into(), true, trivial),
        (NoneType::get(ctx).into(), true, trivial),
        (int, false, trivial),
        (named_types::bool(ctx), false, memory),
        (
            named_types::string_literal_of(ctx, "text".to_string()),
            false,
            borrowed,
        ),
        (NeverType::get(ctx).into(), true, memory),
        (StringType::get(ctx).into(), true, borrowed),
        (DTypeType::get(ctx).into(), true, trivial),
        (DeferredType::get(ctx).into(), true, raw),
        (TargetType::get(ctx).into(), true, raw),
        (pop::types::IntLiteralType::get(ctx).into(), true, raw),
        (named_types::i1(ctx), true, trivial),
        (named_types::ui8(ctx), true, trivial),
        (
            ParamType::get(ctx, ParamTypeBody::SelfType).into(),
            false,
            unknown,
        ),
        (ParamType::get(ctx, associated).into(), false, unknown),
        (array(int), true, borrowed),
        (array(owned), true, memory),
        (
            PointerType::get(ctx, owned, PayloadAddressSpace::GENERIC).into(),
            true,
            trivial,
        ),
        (static_pointer(ctx, owned), true, trivial),
    ];
    for (ty, copied_by_read, expected) in known {
        assert_eq!(builtin_copy_is_value_read(ctx, ty), copied_by_read);
        let held: [TypeHandle; 4] = [
            ty,
            tuple_of(ctx, vec![ty, int]),
            RuntimePackType::get(ctx, vec![ty, int]).into(),
            kgen::VariantType::get(ctx, vec![int, ty]).into(),
        ];
        for (held, expected) in held.into_iter().zip(expected) {
            let answers = asked
                .answers(held)
                .map(|answer| if answer { '1' } else { '0' });
            let answers = answers.iter().collect::<String>();
            assert_eq!(answers, expected, "`{}`", source(ctx, held));
        }
        for held in held.into_iter().skip(1) {
            assert!(builtin_copy_is_value_read(ctx, held));
        }
    }
    let bound = |bounds: &[&str]| asked.answers(type_read(ctx, &binder("f", 0, "T"), bounds));
    assert_eq!(bound(&["Far"]), [true, true, true, true, false]);
    assert_eq!(
        bound(&["Other", "Passed"]),
        [false, true, false, false, false]
    );
    assert_eq!(bound(&["Looped"]), [false; 5]);
    assert_eq!(bound(&[]), [false; 5]);
}

/// A row is judged at the arguments: a condition on a parameter's type, on each
/// type of a pack, and on a value, and what decides neither way leaves it open.
#[test]
fn a_row_is_judged_at_the_struct_s_arguments() {
    type Condition<'a> = Box<dyn Fn(&Context) -> Clause + 'a>;
    use ConstraintPayload as Clause;
    let passed = LangItem::RegisterPassable.linked();
    let t = || binder("Box", 0, "T");
    let owned_flag = || binder("Box", 1, "owned");
    let pack_types = || binder("Box", 2, "*Ts");
    let of = |binder: ParamRef| PayloadOperand::Param(PayloadBinder::from_ref(&binder));
    let conforms = |operand| Clause::Conforms {
        operand,
        trait_name: passed.to_string(),
    };
    let flag = |value| PayloadOperand::Value(PayloadValue::Bool(value));
    let count = |value| PayloadOperand::Value(PayloadValue::Int(value));
    let open = || Clause::Lt(of(owned_flag()), flag(true));
    let key = |ctx: &Context, clause| ConstraintKey::new(ctx, clause);
    let cases: Vec<(Condition<'_>, [bool; 3])> = vec![
        (Box::new(|_| conforms(of(t()))), [true, false, true]),
        (
            Box::new(|ctx| Clause::Not(key(ctx, conforms(of(t()))))),
            [false, true, false],
        ),
        (
            Box::new(|_| Clause::Eq(of(owned_flag()), flag(true))),
            [false, true, true],
        ),
        (
            Box::new(|_| Clause::Ne(of(owned_flag()), flag(true))),
            [true, false, false],
        ),
        (Box::new(|_| Clause::Eq(count(2), count(2))), [true; 3]),
        (
            Box::new(|_| conforms(PayloadOperand::Values(vec![of(pack_types())]))),
            [true, true, false],
        ),
        (
            Box::new(|ctx| conforms(PayloadOperand::Type(plain(ctx, "Owned")))),
            [false; 3],
        ),
        (Box::new(|_| open()), [false; 3]),
        (Box::new(|ctx| Clause::Not(key(ctx, open()))), [false; 3]),
        (
            Box::new(|ctx| Clause::Or(key(ctx, open()), key(ctx, conforms(of(t()))))),
            [true, false, true],
        ),
        (
            Box::new(|ctx| {
                let both = Clause::And(key(ctx, open()), key(ctx, conforms(of(t()))));
                Clause::Not(key(ctx, both))
            }),
            [false, true, false],
        ),
        (
            Box::new(|ctx| Clause::WithMessage {
                condition: key(ctx, conforms(of(t()))),
                message: "no".to_string(),
            }),
            [true, false, true],
        ),
        (Box::new(|_| Clause::Bool(false)), [false; 3]),
    ];
    for (condition, expected) in cases {
        let asked = Asked::of(|ctx| {
            let parameters = [
                type_param(ctx, &t(), &[]),
                Parameter::of_value(&owned_flag(), named_types::bool(ctx)),
                pack(type_param(ctx, &pack_types(), &[])),
            ];
            let mut declared = structure(ctx, "Box", parameters, &[]);
            declared.types.declared = vec![row(passed, vec![key(ctx, condition(ctx))])];
            let owned = structure(ctx, "Owned", [], &[]);
            (vec![declared, owned], vec![refining(passed, &[])])
        });
        let ctx = &asked.ctx;
        let (int, owned) = (named_types::int(ctx), plain(ctx, "Owned"));
        let at = |ty, is_owned, pack: &[TypeHandle]| {
            let is_owned = PayloadTyArg::Val(held(ctx, PayloadValue::Bool(is_owned)));
            let mut arguments = vec![PayloadTyArg::Ty(ty), is_owned];
            arguments.extend(pack.iter().copied().map(PayloadTyArg::Ty));
            applied(ctx, "Box", arguments)
        };
        let types = [
            at(int, false, &[int]),
            at(owned, true, &[int, int]),
            at(int, true, &[int, owned]),
        ];
        let answers = types.map(|ty| asked.answers(ty)[1]);
        assert_eq!(answers, expected, "{:?}", condition(ctx));
    }
}

/// A struct declaring `TrivialRegisterPassable` is copied by identity unless it
/// owns a lifecycle member, a field is not, or the declaration has a condition.
#[test]
fn a_trivial_struct_is_copied_by_identity() {
    let trivial = LangItem::TrivialRegisterPassable.linked();
    let asked = Asked::of(|ctx| {
        let declaring = |name, fields: &[(&str, TypeHandle)]| {
            let mut declared = structure(ctx, name, [own_param(ctx, name)], fields);
            declared.types.declared = vec![row("Near", holds(ctx))];
            declared
        };
        let mut transparent = declaring("Plain", &[("held", own_type(ctx, "Plain"))]);
        transparent.declaration.transparent_wrapper = true;
        let mut dropped = declaring("Dropped", &[]);
        dropped.declaration.members = vec![member("__deinit__")];
        let mut conditional = declaring("Conditional", &[]);
        let twice = [holds(ctx), holds(ctx)].concat();
        conditional.types.declared = vec![row(trivial, twice)];
        let owned = structure(ctx, "Owned", [], &[]);
        (
            vec![transparent, dropped, conditional, owned],
            vec![refining("Near", &[trivial]), refining(trivial, &[])],
        )
    });
    let ctx = &asked.ctx;
    let int = named_types::int(ctx);
    let answers = |name, types: &[TypeHandle]| asked.answers(over(ctx, name, types));
    assert!(answers("Plain", &[int])[0]);
    assert!(answers("Plain", &[int])[4]);
    assert!(!answers("Plain", &[plain(ctx, "Owned")])[0]);
    assert!(!answers("Plain", &[])[0]);
    assert!(!answers("Dropped", &[int])[0]);
    assert!(!answers("Conditional", &[int])[0]);
}

/// A copy or a drop runs no code where the struct's row says so at the
/// arguments. A drop whose row is open is judged by the fields, unless the
/// struct must be destroyed explicitly or has a destructor of its own.
#[test]
fn a_struct_s_drop_is_its_row_s_or_its_fields() {
    /// What the row `IsTriviallyDeinitable` holds.
    #[derive(Clone, Copy)]
    enum Row {
        Holds,
        Empty,
        Fieldwise,
        None,
    }
    let conditions = |ctx: &Context, row| {
        let t = PayloadBinder::from_ref(&binder("S", 0, "T"));
        let fieldwise = ConstraintPayload::Trivial {
            lifecycle: TrivialLifecycle::Deinitable,
            operand: PayloadOperand::Param(t),
        };
        match row {
            Row::Holds => Some(holds(ctx)),
            Row::Empty => Some(Vec::new()),
            Row::Fieldwise => Some(vec![ConstraintKey::new(ctx, fieldwise)]),
            Row::None => None,
        }
    };
    for (drop_row, linear, destroyed, expected) in [
        (Row::Holds, false, true, [true, true]),
        (Row::Holds, true, true, [true, true]),
        (Row::Empty, false, false, [false, false]),
        (Row::Fieldwise, false, true, [true, false]),
        (Row::Fieldwise, true, true, [false, false]),
        (Row::None, false, true, [false, false]),
        (Row::None, false, false, [true, false]),
        (Row::None, true, false, [false, false]),
    ] {
        let destructor = || vec![member("__deinit__")];
        let asked = Asked::of(|ctx| {
            let fields = [("held", own_type(ctx, "S"))];
            let mut declared = structure(ctx, "S", [own_param(ctx, "S")], &fields);
            declared.types.conformances = (conditions(ctx, drop_row).into_iter())
                .map(|conditions| row("IsTriviallyDeinitable", conditions))
                .collect();
            declared.declaration.explicit_destroy = linear.then(message);
            declared.declaration.members = destroyed.then(destructor).unwrap_or_default();
            let mut owned = structure(ctx, "Owned", [], &[]);
            owned.declaration.members = destructor();
            let looped = structure(ctx, "Looped", [], &[("next", plain(ctx, "Looped"))]);
            (vec![declared, owned, looped], Vec::new())
        });
        let ctx = &asked.ctx;
        let answers = [named_types::int(ctx), plain(ctx, "Owned")]
            .map(|ty| asked.drops_by_no_code(over(ctx, "S", &[ty])));
        assert_eq!(answers, expected);
        assert!(!asked.drops_by_no_code(plain(ctx, "Looped")));
    }
}

/// A `read` argument is borrowed in a register where its type is
/// register-passable and its row says dropping it runs no code.
#[test]
fn an_argument_is_borrowed_in_a_register_when_dropping_it_runs_no_code() {
    let passable = LangItem::RegisterPassable.linked();
    let asked = Asked::of(|ctx| {
        let declared = |name, declared: Vec<StructConformance>, trivial| {
            let mut made = structure(ctx, name, [], &[("v", named_types::int(ctx))]);
            made.types.declared = declared;
            made.types.conformances = vec![row("IsTriviallyDeinitable", trivial)];
            made
        };
        let passed = || vec![row(passable, holds(ctx))];
        let structs = vec![
            declared("Trivial", passed(), holds(ctx)),
            declared("Dropped", passed(), Vec::new()),
            declared("InMemory", Vec::new(), holds(ctx)),
        ];
        (structs, vec![refining(passable, &[])])
    });
    let ctx = &asked.ctx;
    let borrowed = |ty| asked.info.borrowed_in_register(ctx, ty).expect("answers");
    assert!(borrowed(named_types::int(ctx)));
    let answers = ["Trivial", "Dropped", "InMemory"].map(|name| borrowed(plain(ctx, name)));
    assert_eq!(answers, [true, false, false]);
}

/// A type parameter's destructor is its composition's: a trait that refines
/// `Deinitable` gives it one, and else the composition's first trait, by its
/// module and its name, says why it has none.
#[test]
fn a_parameter_s_destructor_is_its_composition_s() {
    let asked = Asked::of(|_| {
        let first = TraitDeclaration {
            module: "app".to_string(),
            ..refining("Zeta", &["Movable"])
        };
        let last = TraitDeclaration {
            module: "zoo".to_string(),
            ..refining("Alpha", &[])
        };
        (
            Vec::new(),
            vec![first, last, refining("Closed", &["Deinitable"])],
        )
    });
    let ctx = &asked.ctx;
    for (bounds, linear) in [
        (&[][..], Some("AnyType")),
        (&["Movable"], Some("AnyType")),
        (&["Alpha"], Some("AnyType")),
        (&["Alpha", "Zeta"], Some("Zeta")),
        (&["Deinitable"], None),
        (&["Alpha", "Closed"], None),
    ] {
        let ty = type_read(ctx, &binder("f", 0, "T"), bounds);
        let expected = linear.map_or(SpecialMemberInfo::Available, |name| {
            SpecialMemberInfo::Unavailable {
                message: TraitDeclaration::linear_message(name),
                archetype: true,
            }
        });
        let answered = (asked.info).destructor_for_type(ctx, ty, &Assumptions::default());
        assert_eq!(answered.expect("answers"), expected, "{bounds:?}");
    }
}

/// A struct's destructor is its `Deinitable` row's: its condition must be
/// proven at the arguments, and a struct that spells no row has one.
#[test]
fn a_struct_s_destructor_is_its_declared_conformance_s() {
    let asked = Asked::of(|ctx| {
        let t = PayloadOperand::Param(PayloadBinder::from_ref(&binder("Box", 0, "T")));
        let conforms = ConstraintPayload::Conforms {
            operand: t,
            trait_name: DEINITABLE.to_string(),
        };
        let mut boxed = structure(ctx, "Box", [own_param(ctx, "Box")], &[]);
        boxed.types.declared = vec![row(DEINITABLE, vec![ConstraintKey::new(ctx, conforms)])];
        let mut linear = structure(ctx, "Linear", [], &[]);
        linear.types.declared = vec![row(DEINITABLE, Vec::new())];
        linear.declaration.explicit_destroy = Some(message());
        (
            vec![boxed, linear, structure(ctx, "Plain", [], &[])],
            Vec::new(),
        )
    });
    let ctx = &asked.ctx;
    let [plain, linear] = ["Plain", "Linear"].map(|name| plain(ctx, name));
    let unavailable = |message: String| SpecialMemberInfo::Unavailable {
        message,
        archetype: false,
    };
    let open = || unavailable(ExplicitDestroyInfo::default_message("Box", true));
    for (ty, expected) in [
        (plain, SpecialMemberInfo::Available),
        (linear, unavailable("destroy it".to_string())),
        (over(ctx, "Box", &[plain]), SpecialMemberInfo::Available),
        (over(ctx, "Box", &[linear]), open()),
        (over(ctx, "Box", &[own_type(ctx, "f")]), open()),
    ] {
        let answered = (asked.info).destructor_for_type(ctx, ty, &Assumptions::default());
        assert_eq!(answered.expect("answers"), expected);
    }
}
