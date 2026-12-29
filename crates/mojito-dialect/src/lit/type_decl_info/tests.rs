//! What the declarations of a module say of a type.

use std::collections::HashMap;

use crate::declaration::tests::WrittenStruct;
use crate::declaration::{
    DeclaredTrait, ExplicitDestroyObligation, StructConformance, StructMember, TraitDeclaration,
};
use crate::declarations::Declarations;
use mojito_ast::ast::{Dtype, InfixOp};
use mojito_types::ct::{CtValue, MLIR_VALUE_FIELD};
use mojito_types::origin::{Mutability, Origin, OriginParamId};
use mojito_types::param_expr::{MetaTy, ParamContext, ParamId, ParamRef};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    AddressSpaceSlot, ArraySize, ConstraintOperand, DependentType, GenericConstraint,
    OriginMutability, ParamDecl, SimdDtype, SimdWidth, Ty, TyArg, TyKind,
};

use super::*;
use crate::import::GeneratorModule;
use crate::types::import_type;

fn id(owner: &str, slot: usize) -> ParamId {
    ParamId::new(owner, slot)
}

fn type_param(owner: &str, slot: usize, name: &str, variadic: bool) -> ParamDecl {
    ParamDecl::Type {
        id: id(owner, slot),
        name: name.to_string(),
        bounds: Vec::new(),
        trait_param: None,
        callable_bound: None,
        default: None,
        infer_only: false,
        keyword_only: false,
        variadic,
        constraints: Vec::new(),
    }
}

fn value_param(owner: &str, slot: usize, name: &str, ty: Ty) -> ParamDecl {
    ParamDecl::Value {
        id: id(owner, slot),
        name: name.to_string(),
        ty,
        default: None,
        callable_default: None,
        infer_only: false,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    }
}

/// The type parameter `name` of `owner` under `bounds`.
fn bounded(owner: &str, slot: usize, name: &str, bounds: &[&str]) -> Ty {
    TyKind::Param {
        binder: ParamRef {
            id: id(owner, slot),
            name: name.into(),
        },
        bounds: bounds.iter().map(ToString::to_string).collect(),
        callable_bound: None,
        trait_param: None,
    }
    .into()
}

fn applied(name: &str, arguments: Vec<TyArg>) -> Ty {
    TyKind::Struct(SymbolRef::new(name), arguments).into()
}

fn over(name: &str, types: &[&Ty]) -> Ty {
    applied(
        name,
        types.iter().map(|ty| TyArg::Ty((*ty).clone())).collect(),
    )
}

fn row(trait_name: &str, conditions: Vec<GenericConstraint>) -> StructConformance {
    StructConformance {
        trait_name: trait_name.to_string(),
        conditions,
    }
}

fn holds() -> Vec<GenericConstraint> {
    vec![GenericConstraint::Bool(true)]
}

fn structure(name: &str, param_decls: Vec<ParamDecl>, fields: &[(&str, Ty)]) -> WrittenStruct {
    let fields = (fields.iter())
        .map(|(name, ty)| (name.to_string(), ty.clone()))
        .collect();
    WrittenStruct::new(name, param_decls, fields)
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

fn refining(name: &str, parents: &[&str]) -> DeclaredTrait {
    let declaration = TraitDeclaration {
        name: name.to_string(),
        param_decls: vec![TraitDeclaration::self_binder(name)],
        refines: parents.iter().map(ToString::to_string).collect(),
        requirements: Vec::new(),
    };
    DeclaredTrait {
        declaration,
        requirements: Vec::new(),
    }
}

/// The declarations of a module, asked of a type.
struct Asked {
    ctx: Context,
    info: TypeDeclInfo,
}

impl Asked {
    fn of(structs: Vec<WrittenStruct>, mut traits: Vec<DeclaredTrait>) -> Self {
        traits.sort_by(|left, right| left.declaration.name.cmp(&right.declaration.name));
        let mut ctx = Context::new();
        crate::register(&mut ctx).expect("registers");
        let declarations = Declarations {
            structs: structs.iter().map(|own| own.declared(&ctx)).collect(),
            traits,
            ..Declarations::default()
        };
        let module = GeneratorModule::declaring(&mut ctx, &declarations)
            .expect("declares")
            .module();
        let info = TypeDeclInfo::of(&ctx, module).expect("reads");
        Self { ctx, info }
    }

    /// `ty` as the dialects hold it.
    fn import(&self, ty: &Ty) -> TypeHandle {
        import_type(&self.ctx, ty).expect("imports")
    }

    /// The field types of `ty`.
    fn fields(&self, ty: &Ty) -> Option<Vec<TypeHandle>> {
        let fields = self.info.field_types(&self.ctx, self.import(ty))?;
        Some(fields.into_iter().map(|(_, field)| field).collect())
    }

    /// `types` as [`Self::fields`] gives them.
    fn held(&self, types: &[Ty]) -> Option<Vec<TypeHandle>> {
        Some(types.iter().map(|ty| self.import(ty)).collect())
    }

    /// Each rule's answer for `ty`: copied by identity, register-passable,
    /// dropped by no code, copied by no code, and its field alone.
    fn answers(&self, ty: &Ty) -> [bool; 5] {
        let (ctx, info) = (&self.ctx, &self.info);
        let handle = self.import(ty);
        assert_eq!(
            builtin_copy_is_value_read(ctx, handle),
            mojito_types::types::builtin_copy_is_value_read(ty.kind()),
            "a `copy()` of `{ty}`"
        );
        [
            info.copy_is_identity(ctx, handle),
            info.register_passable(ctx, handle),
            info.drop_runs_no_code(ctx, handle),
            info.copy_runs_no_code(ctx, handle),
            info.flattened_singleton(ctx, handle),
        ]
        .map(|answer| answer.expect("answers"))
    }

    /// The type LLVM translation sees for `ty`.
    fn translated(&self, ty: &Ty) -> TypeHandle {
        self.info.translated_type(&self.ctx, self.import(ty))
    }

    fn drops_by_no_code(&self, ty: &Ty) -> bool {
        self.answers(ty)[2]
    }
}

/// `Tuple[*Ts]`, whose one field stores the elements, its pack the list and the
/// visible `TypeList` the check declares.
fn tuple() -> WrittenStruct {
    let name = LangItem::Tuple.linked();
    let elements = TyKind::Tuple(vec![bounded(name, 0, "*Ts", &[])]).into();
    let mut list = type_param(name, 0, "Ts.values", true);
    if let ParamDecl::Type { infer_only, .. } = &mut list {
        *infer_only = true;
    }
    let any = TyArg::Ty(TyKind::AnyTrait(vec!["AnyType".to_string()]).into());
    let types = vec![any, TyArg::expr(list.list_reference(list.id()))];
    let mut visible = value_param(name, 1, "*Ts", applied(LangItem::TypeList.linked(), types));
    if let ParamDecl::Value { variadic, .. } = &mut visible {
        *variadic = true;
    }
    structure(name, vec![list, visible], &[("storage", elements)])
}

/// A pack binds to the types an application spells one by one, and to the pack
/// it spreads. A list computed from the struct's own pack leaves the fields
/// open, and is not that pack.
#[test]
fn a_pack_s_field_holds_the_application_s_types() {
    let asked = Asked::of(vec![tuple()], Vec::new());
    let name = LangItem::Tuple.linked();
    let stored = |elements: Vec<Ty>| asked.held(&[TyKind::Tuple(elements).into()]);
    let pair = over(name, &[&Ty::int(), &Ty::bool()]);
    assert_eq!(asked.fields(&pair), stored(vec![Ty::int(), Ty::bool()]));
    let nested = over(name, &[&pair]);
    assert_eq!(asked.fields(&nested), stored(vec![pair]));
    assert_eq!(asked.fields(&over(name, &[])), stored(Vec::new()));
    let forwarded = bounded("f", 0, "*Us", &["Copyable"]);
    let forwarding = over(name, &[&forwarded]);
    assert_eq!(asked.fields(&forwarding), stored(vec![forwarded]));
    let own = bounded(name, 0, "*Ts", &[]);
    assert_eq!(asked.fields(&over(name, &[&own])), stored(vec![own]));
    let context = ParamContext::shared();
    let own = context.decl_ref(id(name, 0), "Ts", MetaTy::type_pack_of(&[], None));
    let reversed = context.list_reverse(&own).expect("a list");
    assert_eq!(
        asked.fields(&applied(
            name,
            vec![TyArg::Ty(DependentType::resolve(reversed))]
        )),
        None
    );
}

/// LLVM translation sees a register-passable struct of one field as that field,
/// unwrapped again, and no `mut=` value in what it sees.
#[test]
fn a_type_is_translated_as_its_one_register_field() {
    let register_passable = |mut written: WrittenStruct| {
        written.declaration.register_passable = true;
        written
    };
    let held = |owner: &str| bounded(owner, 0, "T", &[]);
    let mutability = ParamRef {
        id: id("View", 0),
        name: "mut".into(),
    };
    let view = structure(
        "View",
        vec![
            value_param("View", 0, "mut", Ty::bool()),
            ParamDecl::Origin {
                id: id("View", 1),
                name: "o".to_string(),
                origin: OriginParamId(0),
                mutability: OriginMutability::Binder(mutability),
                infer_only: false,
                keyword_only: false,
                lit: false,
                mlir_origin: None,
            },
        ],
        &[("length", Ty::int()), ("start", Ty::int())],
    );
    let one = |name: &str| {
        structure(
            name,
            vec![type_param(name, 0, "T", false)],
            &[("v", held(name))],
        )
    };
    let pair = structure("Pair", Vec::new(), &[("a", Ty::int()), ("b", Ty::int())]);
    let asked = Asked::of(
        vec![
            register_passable(one("Reg")),
            one("Mem"),
            register_passable(pair),
            view,
        ],
        Vec::new(),
    );
    let import = |ty: &Ty| asked.import(ty);
    let pair = over("Pair", &[]);
    let nested = over("Reg", &[&over("Reg", &[&pair])]);
    assert_eq!(asked.translated(&nested), import(&pair));
    let kept = over("Mem", &[&pair]);
    assert_eq!(asked.translated(&kept), import(&kept));
    let literal: Ty = TyKind::Tuple(vec![pair]).into();
    assert_eq!(asked.translated(&literal), import(&literal));
    let viewed = |mutable| {
        let mutable = TyArg::value(CtValue::Bool(mutable));
        applied("View", vec![mutable, TyArg::origin(Origin::Static)])
    };
    assert_ne!(import(&viewed(true)), import(&viewed(false)));
    assert_eq!(
        asked.translated(&viewed(true)),
        asked.translated(&viewed(false))
    );
    for ty in [
        Ty::int(),
        Ty::bool(),
        Ty::none(),
        TyKind::Index.into(),
        TyKind::I1.into(),
    ] {
        assert_eq!(asked.translated(&ty), import(&ty));
    }
}

/// A field is read at the arguments, one naming the struct's own parameter
/// included, and a removed argument a field reads leaves the fields open.
#[test]
fn a_field_is_read_at_the_struct_s_arguments() {
    let context = ParamContext::shared();
    let length = context.decl_ref(id("Counter", 1), "length", MetaTy::Value(Ty::int()));
    let counted = |length: TyArg| applied("Held", vec![length]);
    let counter = structure(
        "Counter",
        vec![
            type_param("Counter", 0, "T", false),
            value_param("Counter", 1, "length", Ty::int()),
        ],
        &[
            ("value", bounded("Counter", 0, "T", &[])),
            ("held", counted(TyArg::expr(length.clone()))),
        ],
    );
    let asked = Asked::of(vec![counter], Vec::new());
    let counter = |length: TyArg| applied("Counter", vec![TyArg::Ty(Ty::int()), length]);
    let three = TyArg::value(CtValue::Int(3));
    assert_eq!(
        asked.fields(&counter(three.clone())),
        asked.held(&[Ty::int(), counted(three)])
    );
    let one = context.constant(CtValue::Int(1)).expect("a constant");
    let next = context
        .infix(InfixOp::Add, &length, &one)
        .expect("an expression");
    let next = TyArg::expr(next);
    assert_eq!(
        asked.fields(&counter(next.clone())),
        asked.held(&[Ty::int(), counted(next)])
    );
    let own = bounded("Counter", 0, "T", &[]);
    let itself = applied(
        "Counter",
        vec![TyArg::Ty(own.clone()), TyArg::expr(length.clone())],
    );
    assert_eq!(
        asked.fields(&itself),
        asked.held(&[own, counted(TyArg::expr(length))])
    );
    assert_eq!(
        asked.fields(&counter(TyArg::value(CtValue::RemovedArg))),
        None
    );
    assert_eq!(asked.fields(&over("Undeclared", &[])), None);
}

/// `Span[mut, T, origin]`, whose field is a pointer of its origin, at the
/// mutability the application gives.
#[test]
fn an_origin_and_its_mutability_are_the_application_s() {
    let mutability = ParamRef {
        id: id("Span", 0),
        name: "mut".into(),
    };
    let read = Mutability::param(mutability.clone());
    let data = |element: Ty, origin: Origin, mutability: &Mutability| {
        Ty::pointer(element, origin, mutability, AddressSpaceSlot::Known(0))
    };
    let own = Origin::Param(OriginParamId(4));
    let span = structure(
        "Span",
        vec![
            value_param("Span", 0, "mut", Ty::bool()),
            type_param("Span", 1, "T", false),
            ParamDecl::Origin {
                id: id("Span", 2),
                name: "origin".to_string(),
                origin: OriginParamId(4),
                mutability: OriginMutability::Binder(mutability),
                infer_only: false,
                keyword_only: false,
                lit: false,
                mlir_origin: None,
            },
        ],
        &[("data", data(bounded("Span", 1, "T", &[]), own, &read))],
    );
    let asked = Asked::of(vec![span], Vec::new());
    let caller = Origin::Param(OriginParamId(9));
    let ty = applied(
        "Span",
        vec![
            TyArg::value(CtValue::Bool(true)),
            TyArg::Ty(Ty::int()),
            TyArg::origin(caller.clone()),
        ],
    );
    let handle = import_type(&asked.ctx, &ty).expect("imports");
    let fields = asked.info.field_types(&asked.ctx, handle).expect("closed");
    let expected = data(Ty::int(), caller, &Mutability::Mutable);
    let expected = import_type(&asked.ctx, &expected).expect("imports");
    assert_eq!(fields[0].1, expected);
}

/// A closed `SIMD` is its declared instance, and an open one its template.
#[test]
fn a_vector_is_its_instance_or_its_template() {
    let name = LangItem::Simd.linked();
    let ctx = Context::new();
    let int = import_type(&ctx, &Ty::int()).expect("imports");
    let instance = member_table_name(&ctx, int).expect("an instance");
    let field = Ty::index();
    let mut template = structure(
        name,
        vec![
            value_param(name, 0, "dtype", over(LangItem::DType.linked(), &[])),
            value_param(name, 1, "length", mojito_types::types::simd_length_ty()),
        ],
        &[(MLIR_VALUE_FIELD, field.clone()), ("rest", field.clone())],
    );
    template.declaration.transparent_wrapper = false;
    let mut declared = structure(&instance, Vec::new(), &[(MLIR_VALUE_FIELD, field)]);
    declared.declaration.transparent_wrapper = true;
    let asked = Asked::of(vec![template, declared], Vec::new());
    let open = mojito_types::types::simd_ty_from_slots(
        SimdDtype::Known(Dtype::Int),
        SimdWidth::Expr(ParamContext::shared().decl_ref(
            id("f", 0),
            "n",
            MetaTy::Value(mojito_types::types::simd_length_ty()),
        )),
    )
    .expect("a vector");
    assert!(asked.answers(&Ty::int())[4]);
    assert!(!asked.answers(&open)[4]);
    assert_eq!(asked.fields(&Ty::int()).map(|fields| fields.len()), Some(1));
    assert_eq!(asked.fields(&open).map(|fields| fields.len()), Some(2));
    let handle = import_type(&asked.ctx, &Ty::int()).expect("imports");
    assert_eq!(
        asked
            .info
            .field_position(&asked.ctx, handle, MLIR_VALUE_FIELD),
        Some(0)
    );
    assert_eq!(asked.info.field_position(&asked.ctx, handle, "rest"), None);
}

/// Each type the compiler knows is judged by its shape, and so is a tuple, a
/// pack, and a variant holding one beside an `Int`.
#[test]
fn a_type_that_names_no_struct_is_judged_by_its_shape() {
    let traits = vec![
        refining("Near", &[LangItem::TrivialRegisterPassable.linked()]),
        refining("Far", &["Near"]),
        refining("Passed", &[LangItem::RegisterPassable.linked()]),
        refining("Other", &["AnyType"]),
        refining("Looped", &["Looped"]),
    ];
    let asked = Asked::of(vec![structure("Owned", Vec::new(), &[])], traits);
    let owned = over("Owned", &[]);
    let pointer = || Ty::kgen_pointer(owned.clone(), AddressSpaceSlot::Known(0));
    let array = |element: &Ty| -> Ty {
        TyKind::PopArray {
            size: ArraySize::Known(2),
            element: element.clone(),
        }
        .into()
    };
    let associated = TyKind::Assoc {
        base: bounded("f", 0, "T", &[]),
        name: "Element".to_string(),
        args: Vec::new(),
    };
    let trivial = ["11110", "01110", "01110", "00110"];
    let borrowed = ["01110", "01110", "01110", "00110"];
    let memory = ["00110"; 4];
    let raw = ["01000", "01100", "01000", "00000"];
    let unknown = ["00000", "00100", "00000", "00000"];
    let known: [(Ty, [&str; 4]); 19] = [
        (Ty::index(), trivial),
        (Ty::none(), trivial),
        (Ty::int(), trivial),
        (Ty::bool(), memory),
        (Ty::string_literal_of("text"), borrowed),
        (TyKind::Never.into(), memory),
        (TyKind::KgenString.into(), borrowed),
        (TyKind::KgenDtype.into(), trivial),
        (TyKind::KgenDeferred.into(), raw),
        (TyKind::KgenTarget.into(), raw),
        (TyKind::PopIntLiteral.into(), raw),
        (TyKind::I1.into(), trivial),
        (TyKind::Ui8.into(), trivial),
        (TyKind::SelfType.into(), unknown),
        (associated.into(), unknown),
        (array(&Ty::int()), borrowed),
        (array(&owned), memory),
        (pointer(), trivial),
        (
            Ty::pointer(
                owned.clone(),
                Origin::Static,
                &Mutability::Immutable,
                AddressSpaceSlot::Known(0),
            ),
            trivial,
        ),
    ];
    for (ty, expected) in &known {
        let held = [
            ty.clone(),
            TyKind::Tuple(vec![ty.clone(), Ty::int()]).into(),
            TyKind::RuntimePack(vec![ty.clone(), Ty::int()]).into(),
            TyKind::Variant(vec![Ty::int(), ty.clone()]).into(),
        ];
        for (held, expected) in held.iter().zip(expected) {
            let answers = asked
                .answers(held)
                .map(|answer| if answer { '1' } else { '0' });
            assert_eq!(answers.iter().collect::<String>(), *expected, "`{held}`");
        }
    }
    let bound = |bounds: &[&str]| asked.answers(&bounded("f", 0, "T", bounds));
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
    let passed = LangItem::RegisterPassable.linked();
    let of = |slot: usize, name: &str| {
        ConstraintOperand::Param(ParamRef {
            id: id("Box", slot),
            name: name.into(),
        })
    };
    let conforms = |operand: ConstraintOperand| GenericConstraint::Conforms {
        operand,
        trait_name: passed.to_string(),
    };
    let flag = |value: bool| ConstraintOperand::Value(CtValue::Bool(value));
    let count = |value: i64| ConstraintOperand::Value(CtValue::Int(value));
    let boxed = |condition: GenericConstraint| {
        let mut declared = structure(
            "Box",
            vec![
                type_param("Box", 0, "T", false),
                value_param("Box", 1, "owned", Ty::bool()),
                type_param("Box", 2, "*Ts", true),
            ],
            &[],
        );
        declared.declaration.declared = vec![row(passed, vec![condition])];
        Asked::of(
            vec![declared, structure("Owned", Vec::new(), &[])],
            vec![refining(passed, &[])],
        )
    };
    let owned = over("Owned", &[]);
    let at = |ty: &Ty, is_owned: bool, pack: &[&Ty]| {
        let mut arguments = vec![TyArg::Ty(ty.clone()), TyArg::value(CtValue::Bool(is_owned))];
        arguments.extend(pack.iter().map(|ty| TyArg::Ty((*ty).clone())));
        applied("Box", arguments)
    };
    let and = |left, right| GenericConstraint::And(Box::new(left), Box::new(right));
    let or = |left, right| GenericConstraint::Or(Box::new(left), Box::new(right));
    let not = |inner| GenericConstraint::Not(Box::new(inner));
    let elements = || ConstraintOperand::Values(Box::new(of(2, "*Ts")));
    let open = || GenericConstraint::Lt(of(1, "owned"), flag(true));
    let int = Ty::int();
    let cases = [
        (conforms(of(0, "T")), [true, false, true]),
        (not(conforms(of(0, "T"))), [false, true, false]),
        (
            GenericConstraint::Eq(of(1, "owned"), flag(true)),
            [false, true, true],
        ),
        (
            GenericConstraint::Ne(of(1, "owned"), flag(true)),
            [true, false, false],
        ),
        (GenericConstraint::Eq(count(2), count(2)), [true; 3]),
        (conforms(elements()), [true, true, false]),
        (conforms(ConstraintOperand::Type(owned.clone())), [false; 3]),
        (open(), [false; 3]),
        (not(open()), [false; 3]),
        (or(open(), conforms(of(0, "T"))), [true, false, true]),
        (not(and(open(), conforms(of(0, "T")))), [false, true, false]),
        (
            GenericConstraint::WithMessage(Box::new(conforms(of(0, "T"))), "no".to_string()),
            [true, false, true],
        ),
        (GenericConstraint::Bool(false), [false; 3]),
    ];
    for (condition, expected) in cases {
        let asked = boxed(condition.clone());
        let types = [
            at(&int, false, &[&int]),
            at(&owned, true, &[&int, &int]),
            at(&int, true, &[&int, &owned]),
        ];
        let answers = types.map(|ty| asked.answers(&ty)[1]);
        assert_eq!(answers, expected, "{condition:?}");
    }
}

/// A struct declaring `TrivialRegisterPassable` is copied by identity unless it
/// owns a lifecycle member, a field is not, or the declaration has a condition.
#[test]
fn a_trivial_struct_is_copied_by_identity() {
    let trivial = LangItem::TrivialRegisterPassable.linked();
    let declaring = |name: &str, fields: &[(&str, Ty)]| {
        let mut declared = structure(name, vec![type_param(name, 0, "T", false)], fields);
        declared.declaration.declared = vec![row("Near", holds())];
        declared
    };
    let mut plain = declaring("Plain", &[("held", bounded("Plain", 0, "T", &[]))]);
    plain.declaration.transparent_wrapper = true;
    let mut dropped = declaring("Dropped", &[]);
    dropped.declaration.members = vec![member("__deinit__")];
    let mut conditional = declaring("Conditional", &[]);
    conditional.declaration.declared = vec![row(
        trivial,
        vec![GenericConstraint::Bool(true), GenericConstraint::Bool(true)],
    )];
    let asked = Asked::of(
        vec![
            plain,
            dropped,
            conditional,
            structure("Owned", Vec::new(), &[]),
        ],
        vec![refining("Near", &[trivial]), refining(trivial, &[])],
    );
    let int = Ty::int();
    assert!(asked.answers(&over("Plain", &[&int]))[0]);
    assert!(asked.answers(&over("Plain", &[&int]))[4]);
    assert!(!asked.answers(&over("Plain", &[&over("Owned", &[])]))[0]);
    assert!(!asked.answers(&over("Plain", &[]))[0]);
    assert!(!asked.answers(&over("Dropped", &[&int]))[0]);
    assert!(!asked.answers(&over("Conditional", &[&int]))[0]);
}

/// A copy or a drop runs no code where the struct's row says so at the
/// arguments. A drop whose row is open is judged by the fields, unless the
/// struct must be destroyed explicitly or has a destructor of its own.
#[test]
fn a_struct_s_drop_is_its_row_s_or_its_fields() {
    let drop_row = |conditions| row("IsTriviallyDeinitable", conditions);
    let fieldwise = GenericConstraint::Trivial(
        TrivialLifecycle::Deinitable,
        ConstraintOperand::Param(ParamRef {
            id: id("S", 0),
            name: "T".into(),
        }),
    );
    let asked = |conditions: Option<Vec<GenericConstraint>>, linear: bool, destroyed: bool| {
        let mut declared = structure(
            "S",
            vec![type_param("S", 0, "T", false)],
            &[("held", bounded("S", 0, "T", &[]))],
        );
        declared.declaration.conformances = conditions.map(drop_row).into_iter().collect();
        declared.declaration.explicit_destroy = linear.then(message);
        declared.declaration.members = destroyed
            .then(|| member("__deinit__"))
            .into_iter()
            .collect();
        let mut owned = structure("Owned", Vec::new(), &[]);
        owned.declaration.members = vec![member("__deinit__")];
        let mut looped = structure("Looped", Vec::new(), &[]);
        looped.fields = vec![("next".to_string(), over("Looped", &[]))];
        Asked::of(vec![declared, owned, looped], Vec::new())
    };
    let (int, owned) = (Ty::int(), over("Owned", &[]));
    let of_int = over("S", &[&int]);
    let of_owned = over("S", &[&owned]);
    for (conditions, linear, destroyed, expected) in [
        (Some(holds()), false, true, [true, true]),
        (Some(holds()), true, true, [true, true]),
        (Some(Vec::new()), false, false, [false, false]),
        (Some(vec![fieldwise.clone()]), false, true, [true, false]),
        (Some(vec![fieldwise]), true, true, [false, false]),
        (None, false, true, [false, false]),
        (None, false, false, [true, false]),
        (None, true, false, [false, false]),
    ] {
        let asked = asked(conditions, linear, destroyed);
        assert_eq!(
            [&of_int, &of_owned].map(|ty| asked.drops_by_no_code(ty)),
            expected
        );
        assert!(!asked.drops_by_no_code(&over("Looped", &[])));
    }
}

/// A `read` argument is borrowed in a register where its type is
/// register-passable and its row says dropping it runs no code.
#[test]
fn an_argument_is_borrowed_in_a_register_when_dropping_it_runs_no_code() {
    let declared = |name: &str, passable: bool, trivial: Vec<GenericConstraint>| {
        let mut declared = structure(name, Vec::new(), &[("v", Ty::int())]);
        if passable {
            declared.declaration.declared = vec![row(LangItem::RegisterPassable.linked(), holds())];
        }
        declared.declaration.conformances = vec![row("IsTriviallyDeinitable", trivial)];
        declared
    };
    let asked = Asked::of(
        vec![
            declared("Trivial", true, holds()),
            declared("Dropped", true, Vec::new()),
            declared("InMemory", false, holds()),
        ],
        vec![refining(LangItem::RegisterPassable.linked(), &[])],
    );
    let borrowed = |ty: &Ty| {
        let handle = asked.import(ty);
        asked.info.borrowed_in_register(&asked.ctx, handle)
    };
    assert!(borrowed(&Ty::int()).expect("answers"));
    let answers =
        ["Trivial", "Dropped", "InMemory"].map(|name| borrowed(&over(name, &[])).expect("answers"));
    assert_eq!(answers, [true, false, false]);
}
