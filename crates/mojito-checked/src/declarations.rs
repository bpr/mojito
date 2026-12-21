//! A program's declarations, as every phase after the check reads them.
//!
//! [`Declarations`] holds the program's own struct, function, and trait
//! declarations beside the package it imports, which a lookup resolves on
//! first use ([`ImportedDeclarations`]). It answers what the declarations
//! decide of a type (its fields, its register-passability, whether its
//! copy or drop runs code) and of a call (its requirement, its
//! [`Signature`]), so the MIR lowering and the dialects read one table
//! below both, as upstream's passes read the `lit.struct` and `kgen`
//! declarations of the module they run on.
//!
//! An importer lowers only its own declarations; the declarations a package
//! compiled come from the package, so a call into it, a type it declares,
//! and a conformance it states read exactly what the package's own bodies
//! were lowered against. The importer copies none of them and adds nothing
//! to them: its program holds the package, and a lookup that misses the
//! program's own declarations resolves the name there, decoding the
//! declaration the first time, as upstream's importer resolves a
//! declaration from the package's bytecode on first lookup. A record a
//! lookup reaches that does not decode is a miss the view notes, and the
//! program verifier reports it against the program that reached it.
//!
//! A [`Signature`] is upstream's `getFunctionType()` on a body's
//! generator: it reads a function's result, an argument's convention, or
//! its raising effect from the declaration, and types the receiver and
//! collectors, whose declared types the declaration does not spell per
//! body, by the body's entry, as upstream types its entry block arguments.
//! An undeclared body is the module initializer's: it takes no parameters,
//! returns nothing, and never raises.

use crate::declaration::{
    FunctionDeclaration, SlotParameter, StructDeclaration, TraitDeclaration, TraitRequirement,
};
use crate::package::{PackageDeclarations, ReachedFailures};
use mojito_ast::ast::ArgConvention;
use mojito_ast::lang_items::LangItem;
use mojito_types::origin::RefTy;
use mojito_types::param_expr::ParamContext;
use mojito_types::param_expr::fold::integer_value;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    CollectorDecls, ConstraintOperand, GenericConstraint, ParamDecl, Ty, TyArg, TyKind,
};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::Arc;

/// A program's MIR declarations: its own, and those of the package it
/// imports, if any, which a lookup resolves on first use.
///
/// Look a declaration up by name through [`Self::function`] and
/// [`Self::structure`]: `structs` and `functions` hold the program's own
/// declarations alone, and an own declaration hides a package one of the
/// same name.
#[derive(Debug, Clone, Default)]
pub struct Declarations {
    pub structs: Vec<StructDeclaration>,
    pub functions: Vec<FunctionDeclaration>,
    /// Every trait the program itself declares, sorted by name; an
    /// imported package's resolve through [`Self::trait_declaration`]. A
    /// compiler-known type conforms to a trait [`Self::declares_trait`]
    /// names to none, and to any other by its shape
    /// (`mojito_types::conformance::leaf_conforms`).
    pub traits: Vec<TraitDeclaration>,
    /// The imported package's declarations, attached by
    /// [`link_declarations`].
    pub imported: Option<ImportedDeclarations>,
    /// The declared lists of the collectors a body binds, which lowering
    /// spells a `*xs` parameter's body type over before the package links;
    /// a phase after the link reads them through
    /// [`Self::collector_decls`].
    pub collectors: CollectorParams,
}

impl Declarations {
    /// A package's own declarations, which its bodies were lowered against.
    pub fn of_package(package: Arc<PackageDeclarations>) -> Self {
        Self::of_package_noting(package, ReachedFailures::default())
    }

    /// A package's own declarations, each record a lookup reaches that does
    /// not decode noted in `reached`.
    pub fn of_package_noting(package: Arc<PackageDeclarations>, reached: ReachedFailures) -> Self {
        Self {
            imported: Some(ImportedDeclarations { package, reached }),
            ..Self::default()
        }
    }

    /// The signature of the body lowered as `name`, read from its
    /// declaration ([`Signature`]).
    pub fn signature(&self, name: &str) -> Signature<'_> {
        Signature::of(self.function(name))
    }

    /// The function declaration lowered as `name`.
    pub fn function(&self, name: &str) -> Option<&FunctionDeclaration> {
        self.functions
            .iter()
            .find(|declaration| declaration.lowered_name == name)
            .or_else(|| self.imported.as_ref()?.function(name))
    }

    /// The struct declaration `name`.
    pub fn structure(&self, name: &str) -> Option<&StructDeclaration> {
        self.structs
            .iter()
            .find(|declaration| declaration.name == name)
            .or_else(|| self.imported.as_ref()?.structure(name))
    }

    /// The declared lists of `VariadicList` and `VariadicPack`, which a
    /// collector's type is spelled over.
    pub fn collector_decls(&self) -> mojito_types::types::CollectorDecls<'_> {
        mojito_types::types::CollectorDecls {
            list: self.struct_params(LangItem::VariadicList.linked()),
            pack: self.struct_params(LangItem::VariadicPack.linked()),
        }
    }

    /// The declared lists a `VariadicList`'s construction is spelled over:
    /// the struct's and its `@implicit` constructor's.
    pub fn list_decls(&self) -> ListDecls<'_> {
        ListDecls {
            list: self.struct_params(LangItem::VariadicList.linked()),
            constructor: self
                .function(mojito_ast::lang_items::LangMethod::VariadicListInit.symbol())
                .map_or(&[][..], |declaration| declaration.param_decls.as_slice()),
        }
    }

    /// The compile-time parameters the struct `name` declares, none for an
    /// undeclared one.
    pub fn struct_params(&self, name: &str) -> &[ParamDecl] {
        self.structure(name)
            .map_or(&[][..], |declaration| declaration.param_decls.as_slice())
    }

    /// The symbol of the lifecycle member `member` (`__deinit__`,
    /// `__copyinit__`, `__moveinit__`) the struct `name` owns, from its
    /// declaration's member table.
    pub fn lifecycle_member(&self, name: &str, member: &str) -> Option<&str> {
        self.structure(name)?.member(member)
    }

    /// The lifecycle member `member` of the struct `ty` names, `None` for a
    /// struct without one or any other type.
    pub fn struct_member(&self, ty: &Ty, member: &str) -> Option<&str> {
        match ty.kind() {
            struct_ty if let Some((name, _)) = struct_ty.as_non_simd_struct() => {
                self.lifecycle_member(name, member)
            }
            _ => None,
        }
    }

    /// The member a call through a bound runs on a `receiver`.
    ///
    /// It is the one the receiver's struct (a reference's referent's, an
    /// instance's template's, a `SIMD` application's among them) records in
    /// its witness tables for the requirement whose dispatch symbol is
    /// `requirement`, as upstream's substitution folds the witness lookup
    /// at any conforming struct; `None` for any other type, or a struct
    /// that records none.
    pub fn witness(&self, receiver: &Ty, requirement: &str) -> Option<&str> {
        match receiver.kind() {
            TyKind::Ref(reference) => self.witness(&reference.referent, requirement),
            TyKind::Struct(name, _) => self
                .structure(mojito_types::types::struct_template(name))?
                .witness(requirement),
            _ => None,
        }
    }

    /// The `__call__` a call through a `def(...)` bound runs on a
    /// `receiver`: the member the receiver's struct (a reference's
    /// referent's, an instance's template's) records for its `def(...)`
    /// conformance, the one requirement of that function-type trait. A
    /// bound spelled over a callee's binders names the requirement under
    /// a signature the struct's table never spells, so the conformance is
    /// found by its trait. `None` for any other type, or a struct
    /// declaring none.
    pub fn callable_witness(&self, receiver: &Ty) -> Option<&str> {
        match receiver.kind() {
            TyKind::Ref(reference) => self.callable_witness(&reference.referent),
            struct_ty if let Some((name, _)) = struct_ty.as_non_simd_struct() => self
                .structure(mojito_types::types::struct_template(name))?
                .callable_witness(),
            _ => None,
        }
    }

    /// The type the associated projection `base.name[args]` names: the
    /// member the struct `base` names (an instance's template's) declares,
    /// at `base`'s arguments; `None` for any other base, or a member the
    /// struct does not declare closed there.
    pub fn associated_type(&self, base: &Ty, name: &str, args: &[TyArg]) -> Option<Ty> {
        let (struct_name, arguments) = base.kind().as_non_simd_struct()?;
        self.structure(mojito_types::types::struct_template(struct_name))?
            .associated_type(arguments, name, args)
    }

    /// The copy initializer a copy construction (`T(copy=x)`) of `ty` runs:
    /// the `__copyinit__` the struct `ty` names (an instance's template's)
    /// records in its member table. `None` for a struct whose copy is its
    /// trivial fieldwise copy, and any other type.
    pub fn copy_initializer(&self, ty: &Ty) -> Option<&str> {
        match ty.kind() {
            TyKind::Struct(name, _) => {
                self.lifecycle_member(mojito_types::types::struct_template(name), "__copyinit__")
            }
            _ => None,
        }
    }

    /// The destructor a drop of a value of type `ty` names: the `__deinit__`
    /// its struct's member table records, `None` for a struct without one
    /// or any other type. Drop producers name it; consumers read the drop.
    pub fn destructor(&self, ty: &Ty) -> Option<&str> {
        self.struct_member(ty, "__deinit__")
    }

    /// Whether the program or its package declares the trait `name`,
    /// decoding nothing.
    pub fn declares_trait(&self, name: &str) -> bool {
        self.own_trait(name).is_some()
            || self
                .imported
                .as_ref()
                .is_some_and(|imported| imported.package().declares_trait(name))
    }

    /// The trait declaration `name`: the program's own, else its package's,
    /// decoded on first use.
    pub fn trait_declaration(&self, name: &str) -> Option<&TraitDeclaration> {
        self.own_trait(name)
            .or_else(|| self.imported.as_ref()?.trait_declaration(name))
    }

    /// Every trait declaration: the program's own, then each of its
    /// package's the program does not declare, decoded on first use.
    pub fn trait_declarations(&self) -> impl Iterator<Item = &TraitDeclaration> {
        let imported = self.imported.iter().flat_map(move |imported| {
            imported
                .package()
                .traits()
                .filter(|name| self.own_trait(name).is_none())
                .filter_map(|name| imported.trait_declaration(name))
        });
        self.traits.iter().chain(imported)
    }

    /// Whether the declared trait `candidate` refines `required`, directly
    /// or through its parents (`Comparable` refines `Equatable`).
    pub fn trait_refines(&self, candidate: &str, required: &str) -> bool {
        mojito_types::conformance::refines(
            &|name| {
                self.trait_declaration(name)
                    .map(|declaration| declaration.refines.as_slice())
            },
            candidate,
            required,
        )
    }

    /// Whether the declared trait `candidate` is the lang trait `item` or
    /// refines it.
    pub fn is_or_refines(&self, candidate: &str, item: LangItem) -> bool {
        candidate == item.linked() || self.trait_refines(candidate, item.linked())
    }

    /// The declaration a value of the struct type `ty` instantiates, beside
    /// the arguments it is read at. Upstream's `SIMD[dt, n]` is its
    /// instance, which the elaborator declares for every closed `SIMD` a
    /// body holds ([`mojito_symbol::symbol::member_table_name`]), read at no
    /// arguments; any other application, and a `SIMD` with no declared
    /// instance (the source program's, or one no body holds), reads the
    /// template it names at its own arguments, a numeric literal's
    /// field-less `IntLiteral` or `FloatLiteral` among them.
    pub fn struct_instance<'t>(&self, ty: &'t Ty) -> Option<(&StructDeclaration, &'t [TyArg])> {
        struct_instance_in(ty, |name| self.structure(name))
    }

    /// The declaration position of the field `field` of a value of the
    /// struct type `ty` ([`Self::struct_instance`]).
    pub fn field_position(&self, ty: &Ty, field: &str) -> Option<usize> {
        let (declaration, _) = self.struct_instance(ty)?;
        declaration
            .fields
            .iter()
            .position(|(candidate, _)| candidate == field)
    }

    /// The fields of a value of the declared struct type `ty` at its
    /// arguments ([`Self::struct_instance`],
    /// [`mojito_types::types::struct_field_types`]); `None` for any other
    /// type, or one whose fields its arguments do not close. A struct
    /// applied to its type pack element by element (`Tuple[Int, Int]`)
    /// binds the pack to the list of those types
    /// ([`mojito_types::types::declared_pack_arguments`]), as its
    /// construction does.
    pub fn field_types(&self, ty: &Ty) -> Option<Cow<'_, [(String, Ty)]>> {
        let (declaration, arguments) = self.struct_instance(ty)?;
        let decls = declaration.argument_view();
        let view = declaration.view_arguments(arguments);
        let fields = mojito_types::types::struct_field_types(
            &decls,
            &mojito_types::types::declared_pack_arguments(&declaration.name, &decls, &view),
            &declaration.fields,
        )?;
        let decls = &declaration.param_decls;
        if ParamDecl::mutability_binders(decls).next().is_none() {
            return Some(fields);
        }
        // An origin's `mut=` binder is no argument binder, but a field type
        // may read it (`Span[Self.T, Self.origin]`).
        fields
            .iter()
            .map(|(name, field)| {
                mojito_types::types::bind_instance_mutabilities(decls, arguments, field, &|name| {
                    self.structure(name)
                        .map(|structure| structure.param_decls.as_slice())
                })
                .map(|field| (name.clone(), field))
            })
            .collect::<Option<Vec<_>>>()
            .map(Cow::Owned)
    }

    /// The element types a `kgen.struct.gep` of a pointer to a value of
    /// `ty` indexes, in layout order: a declared struct's fields
    /// ([`Self::field_types`]), a literal struct's elements, or a `SIMD`'s
    /// one `!kgen.simd` field. `None` for any other type.
    pub fn struct_gep_fields(&self, ty: &Ty) -> Option<Vec<Ty>> {
        if let Some(storage) = mojito_types::types::simd_storage(ty) {
            return Some(vec![storage]);
        }
        match ty.kind() {
            TyKind::Tuple(elements) | TyKind::RuntimePack(elements) => Some(elements.clone()),
            _ => self
                .field_types(ty)
                .map(|fields| fields.iter().map(|(_, field)| field.clone()).collect()),
        }
    }

    /// Whether a copy of a value of `ty` is the value itself, as upstream's
    /// parser loads a register-passable trivial value into an SSA value: a
    /// compiler-known type upstream declares `TrivialRegisterPassable`
    /// (`types::trivially_register_passable_leaf`), or a struct that
    /// declares it unconditionally, directly or through a refining trait.
    /// The trait forbids a custom copy constructor or destructor and requires
    /// every field to conform, so such a struct also owns no
    /// `__copyinit__` or `__deinit__` and holds only fields this answers
    /// for, each judged at the struct's arguments ([`Self::field_types`]).
    /// A field the arguments leave open answers no, and a conditional
    /// conformance until the elaborator decides it. A type parameter
    /// answers yes where a bound is or refines `TrivialRegisterPassable`,
    /// since every type it binds is one of these. A `thin` function value
    /// answers yes: it is a bare code pointer, which the pin declares
    /// `TrivialRegisterPassable` (`conforms_to` over a `def(Int) thin ->
    /// Int` is `True`), where a capturing one holds its environment.
    pub fn copy_is_identity(&self, ty: &Ty) -> bool {
        if mojito_types::types::trivially_register_passable_leaf(ty.kind()) {
            return true;
        }
        let name = match ty.kind() {
            TyKind::Func(func) => {
                return matches!(
                    func.environment,
                    mojito_types::origin::CallableEnvironment::Thin
                );
            }
            struct_ty if let Some((name, _)) = struct_ty.as_non_simd_struct() => name,
            TyKind::Param { bounds, .. } => {
                return bounds
                    .iter()
                    .any(|bound| self.is_or_refines(bound, LangItem::TrivialRegisterPassable));
            }
            _ => return false,
        };
        self.structure(name).is_some_and(|declaration| {
            self.declares_trivial_register_passable(declaration)
                && self.field_types(ty).is_some_and(|fields| {
                    fields.iter().all(|(_, field)| self.copy_is_identity(field))
                })
        })
    }

    /// The one field a value of the struct `name` is held as below the MIR
    /// waist, as upstream's `LowerKGENToLLVM` lowers a register-passable
    /// `!kgen.struct` of one element to that element: the pin's
    /// unoptimized LLVM passes `L(TrivialRegisterPassable){v: Int}` as
    /// `i64`, and `R(Movable, RegisterPassable){v: Int}` with a
    /// `__deinit__` as `i64` too. The struct declares `RegisterPassable` or
    /// `TrivialRegisterPassable` unconditionally
    /// ([`StructDeclaration::register_passable`], decided on the
    /// template) and has exactly one field; the trait already requires that
    /// field to conform, and the answer is the declaration's, so every
    /// instance of a template, erased ones included, agrees. A lifecycle
    /// member runs on the held value, taking and returning it as its field.
    pub fn register_field(&self, name: &str) -> Option<&(String, Ty)> {
        let declaration = self.structure(name)?;
        match declaration.fields.as_slice() {
            [field] if declaration.register_passable => Some(field),
            _ => None,
        }
    }

    /// Whether `ty` is an instance of a struct carrying
    /// `@__transparent_wrapper` ([`StructDeclaration::transparent_wrapper`]),
    /// which upstream's `LowerLIT` replaces by its one field.
    pub fn transparent_wrapper(&self, ty: &Ty) -> bool {
        self.struct_instance(ty)
            .is_some_and(|(declaration, _)| declaration.transparent_wrapper)
    }

    /// Whether a value of `ty` is its one field once upstream's `LowerLIT`
    /// has run (`SingletonTypeHelper`): a register-passable
    /// [`Self::transparent_wrapper`] of one field (`Int`, `Bool`,
    /// `Pointer`), whose creation and field read are no operation there.
    /// Any other struct of one field stays a `!kgen.struct`.
    pub fn flattened_singleton(&self, ty: &Ty) -> bool {
        self.transparent_wrapper(ty)
            && self
                .struct_gep_fields(ty)
                .is_some_and(|fields| fields.len() == 1)
            && self.register_passable(ty)
    }

    /// The type LLVM translation sees for a value of `ty`: a struct whose
    /// declaration ([`Self::struct_instance`]) [`Self::register_field`]
    /// answers for is its one field at the struct's arguments
    /// ([`Self::field_types`]), unwrapped again while the field is such a
    /// struct, as upstream's `LowerKGENToLLVM` lowers it; any other type is
    /// itself. A `SIMD` is its instance's `!kgen.simd` storage field. A
    /// literal struct (`TyKind::Tuple`, upstream's `!kgen.struct`) is never
    /// unwrapped, even of one element. A `Pointer` application is the
    /// opaque pointer in its own address space, `LowerKGENToLLVM`'s
    /// `ptr addrspace(N)` (a `!kgen.pointer` to `None`), whichever instance
    /// the program's one `Pointer` declaration was laid out from.
    /// No origin's `mut=` value changes a layout, so each is deferred.
    pub fn translated_type(&self, ty: &Ty) -> Ty {
        let mut translated = mojito_types::types::map_struct_arguments(ty, &|name, arguments| {
            self.structure(name).map_or_else(
                || arguments.clone(),
                |structure| {
                    mojito_types::types::defer_mutability_arguments(
                        &structure.param_decls,
                        arguments.clone(),
                    )
                },
            )
        });
        loop {
            if let Some((_, space)) = translated.kind().pointer_layout() {
                return Ty::kgen_pointer(Ty::none(), space);
            }
            let Some((declaration, _)) = self.struct_instance(&translated) else {
                return translated;
            };
            let field = self
                .register_field(&declaration.name)
                .and_then(|_| self.field_types(&translated))
                .and_then(|fields| match fields.as_ref() {
                    [(_, field)] => Some(field.clone()),
                    _ => None,
                });
            match field {
                Some(field) => translated = field,
                None => return translated,
            }
        }
    }

    /// The type LLVM translation sees for an LLVM intrinsic call's operand
    /// or result of `ty`: [`Self::translated_type`], with a literal
    /// struct's elements each translated, as `LowerKGENToLLVM` lowers a
    /// `!kgen.struct` element-wise (`vector.deinterleave2`'s result).
    pub fn translated_intrinsic_type(&self, ty: &Ty) -> Ty {
        let translated = self.translated_type(ty);
        match translated.kind() {
            TyKind::Tuple(elements) => TyKind::Tuple(
                elements
                    .iter()
                    .map(|element| self.translated_intrinsic_type(element))
                    .collect(),
            )
            .into(),
            _ => translated,
        }
    }

    /// Whether a value of `ty` is register-passable, as upstream's
    /// `getRegisterPassability` answers anything but `MemoryOnly`: a type
    /// whose copy is the value itself ([`Self::copy_is_identity`]), a
    /// `StringLiteral` or `None`, an MLIR type (`!kgen.string`,
    /// `!kgen.generator`) or a
    /// function value other than a closure's storage (a struct), which
    /// upstream holds as a raw MLIR value, a tuple or pack of
    /// register-passable elements, a type parameter bound by
    /// `RegisterPassable` or a refinement of it, or a struct declaring
    /// `RegisterPassable` or `TrivialRegisterPassable` unconditionally,
    /// directly or through a refining trait, or conditionally where its
    /// conditions hold at the struct's arguments, as upstream's
    /// `getRegisterPassability` judges a conditional conformance at the
    /// instance (`Optional[Int]`). Anything else is memory-only, which
    /// upstream passes to and returns from a call by address: a conditional
    /// conformance its arguments leave open and a type parameter with no
    /// such bound included, as `MemoryOnly` is upstream's default.
    pub fn register_passable(&self, ty: &Ty) -> bool {
        if self.copy_is_identity(ty) {
            return true;
        }
        match ty.kind() {
            kind if kind.is_string_literal() => true,
            TyKind::None
            | TyKind::KgenString
            | TyKind::KgenDeferred
            | TyKind::KgenTarget
            | TyKind::Generator(_)
            | TyKind::PopIntLiteral
            | TyKind::PopFloatLiteral => true,
            TyKind::Func(_) | TyKind::GenericFunc(_) => true,
            TyKind::Tuple(items) | TyKind::RuntimePack(items) => {
                items.iter().all(|item| self.register_passable(item))
            }
            TyKind::PopArray { element, .. } => self.register_passable(element),
            TyKind::Param { bounds, .. } => bounds
                .iter()
                .any(|bound| self.refines_register_passable(bound)),
            struct_ty if let Some((name, arguments)) = struct_ty.as_non_simd_struct() => {
                self.structure(name).is_some_and(|declaration| {
                    declaration.declared.iter().any(|row| {
                        self.refines_register_passable(&row.trait_name)
                            && (matches!(
                                row.conditions.as_slice(),
                                [GenericConstraint::Bool(true)]
                            ) || row_holds_at(
                                &row.conditions,
                                &declaration.argument_view(),
                                &declaration.view_arguments(arguments),
                                &|ty, trait_name| self.passability_conformance(ty, trait_name),
                            ) == Some(true))
                    })
                })
            }
            _ => false,
        }
    }

    /// Whether the struct `name` declares itself register-passable for
    /// every instance: a `RegisterPassable` or `TrivialRegisterPassable`
    /// conformance, direct or through a refining trait, under no
    /// condition, as its declaration records
    /// ([`StructDeclaration::register_passable`]). It is upstream's
    /// `getRegisterPassability` of the struct's own `Self`, which judges a
    /// conditional conformance by its generic default, `MemoryOnly`.
    pub fn declares_register_passable(&self, name: &str) -> bool {
        self.structure(name)
            .is_some_and(|declaration| declaration.register_passable)
    }

    /// Whether an initializer of the struct `owner`, raising or not,
    /// passes its `out self` result in memory, as upstream's signature
    /// makes an `out` result a `byref_result` input
    /// ([`crate::declaration::FunctionDeclaration::byref_result`]): when
    /// the struct does not declare itself register-passable for every
    /// instance ([`Self::declares_register_passable`]), or when it raises.
    pub fn initializer_byref_result(&self, owner: &str, raises: bool) -> bool {
        raises || !self.declares_register_passable(owner)
    }

    /// Whether `ty` conforms to `trait_name` where the trait is one
    /// register-passability decides: `RegisterPassable` by
    /// [`Self::register_passable`], `TrivialRegisterPassable` by
    /// [`Self::copy_is_identity`], and an `IsTrivially*` predicate by
    /// [`Self::trivial_lifecycle`]; `None` for any other trait.
    fn passability_conformance(&self, ty: &Ty, trait_name: &str) -> Option<bool> {
        match LangItem::of_linked(trait_name) {
            Some(LangItem::RegisterPassable) => Some(self.register_passable(ty)),
            Some(LangItem::TrivialRegisterPassable) => Some(self.copy_is_identity(ty)),
            _ => mojito_types::types::trivial_predicate_name(trait_name)
                .and_then(|kind| self.trivial_lifecycle(ty, kind)),
        }
    }

    /// Whether `ty`'s `kind` lifecycle operation is trivial, as upstream's
    /// `IsTrivially*[T]` answers: yes for a `TrivialRegisterPassable` type
    /// ([`Self::copy_is_identity`]), and for a struct whose row for the
    /// predicate holds at its arguments; `None` where the arguments, or a
    /// type parameter, leave it open.
    fn trivial_lifecycle(
        &self,
        ty: &Ty,
        kind: mojito_types::types::TrivialLifecycle,
    ) -> Option<bool> {
        if self.copy_is_identity(ty) {
            return Some(true);
        }
        let (name, arguments) = ty.kind().as_non_simd_struct()?;
        let declaration = self.structure(name)?;
        let spelling = mojito_types::types::trivial_predicate_spelling(kind);
        declaration
            .conformances
            .iter()
            .find(|row| row.trait_name == spelling)
            .map_or(Some(false), |row| {
                row_holds_at(
                    &row.conditions,
                    &declaration.argument_view(),
                    &declaration.view_arguments(arguments),
                    &|ty, trait_name| self.passability_conformance(ty, trait_name),
                )
            })
    }

    /// Record each struct's declaration-level register-passability
    /// ([`StructDeclaration::register_passable`]) from its declared rows,
    /// before the elaborator decides any condition.
    pub fn decide_register_passability(&mut self) {
        let decided: Vec<bool> = self
            .structs
            .iter()
            .map(|declaration| {
                declaration.declared.iter().any(|row| {
                    self.refines_register_passable(&row.trait_name)
                        && matches!(row.conditions.as_slice(), [GenericConstraint::Bool(true)])
                })
            })
            .collect();
        for (declaration, register_passable) in self.structs.iter_mut().zip(decided) {
            declaration.register_passable = register_passable;
        }
    }

    /// Whether `declaration` declares `TrivialRegisterPassable`
    /// unconditionally, directly or through a refining trait, and so owns no
    /// `__copyinit__` or `__deinit__`, which the trait forbids.
    fn declares_trivial_register_passable(&self, declaration: &StructDeclaration) -> bool {
        declaration.declared.iter().any(|row| {
            self.is_or_refines(&row.trait_name, LangItem::TrivialRegisterPassable)
                && matches!(row.conditions.as_slice(), [GenericConstraint::Bool(true)])
        }) && ["__copyinit__", "__deinit__"]
            .iter()
            .all(|member| declaration.member(member).is_none())
    }

    /// Whether `trait_name` is or refines `RegisterPassable` or
    /// `TrivialRegisterPassable`.
    fn refines_register_passable(&self, trait_name: &str) -> bool {
        [
            LangItem::RegisterPassable,
            LangItem::TrivialRegisterPassable,
        ]
        .into_iter()
        .any(|item| self.is_or_refines(trait_name, item))
    }

    /// Whether dropping a value of `ty` runs no code, as upstream's
    /// `IsTriviallyDeinitable` answers: a compiler-known scalar
    /// ([`has_no_destructor`]), a pointer or reference, a parametric
    /// function type no runtime value has, a function value that captures
    /// nothing, a `Tuple`'s private storage (upstream's trivially
    /// destructible `!kgen.struct`; the declared `Tuple.__deinit__`
    /// destroys the elements), a pack or `Variant` storage of such types,
    /// as `_DefaultVariantStorage`'s `__unsafe_is_trivially_deinitable`
    /// answers, a `!pop.array`, which never destroys its elements, a struct
    /// with no explicit-destroy obligation whose `IsTriviallyDeinitable` row
    /// holds at its arguments, as upstream's `CheckLifetimes` binds a
    /// destructor's `__unsafe_is_trivially_deinitable` witness to the
    /// instance's parameters and calls none where it is `True`
    /// (`VariadicList[T, False]`), or a struct with no declared destructor
    /// whose every field answers so, judged at the struct's
    /// arguments ([`Self::field_types`]) or, when they leave one open, as
    /// declared. A destructor the struct's `IsTriviallyDeinitable`
    /// conformance conditions on its fields is the synthesized one, which
    /// only destroys them, so it runs no code where they run none: the
    /// conformance holds at those arguments (`P[Int]` over a field `T`). A
    /// struct whose `IsTriviallyDeinitable` row holds no condition, which no
    /// instance satisfies, answers no, whether or not its member table
    /// still lists the destructor an instance inlined everywhere. A type
    /// parameter answers yes where a bound is or refines
    /// `TrivialRegisterPassable`, whose conformer has the synthesized
    /// trivial `__deinit__` and no custom one, so every type it binds
    /// answers yes. Any other type parameter, an associated type, and
    /// anything unknown answer no.
    pub fn drop_runs_no_code(&self, ty: &Ty) -> bool {
        self.drop_runs_no_code_within(ty, &mut Vec::new())
    }

    /// Whether copying a value of `ty` runs no initializer, as upstream's
    /// `IsTriviallyCopyable` answers: a value whose copy is the identity
    /// ([`Self::copy_is_identity`]), a compiler-known value with no
    /// destructor ([`has_no_destructor`]), a pointer or reference, a
    /// function value that captures nothing, compiler-private tuple, pack,
    /// or `Variant` storage of such types, as
    /// `_DefaultVariantStorage`'s `__unsafe_is_trivially_copyable` answers,
    /// a `!pop.array`, whose copy copies its elements' bits, or a
    /// struct whose `IsTriviallyCopyable` row holds at its arguments, which
    /// a struct declaring its own copy initializer never has. Upstream
    /// copies such a value bit for bit, so its lifetime check sees no copy
    /// initialization to turn into a move. Anything else, and a row the
    /// arguments leave open, answers no.
    pub fn copy_runs_no_code(&self, ty: &Ty) -> bool {
        if self.copy_is_identity(ty) || has_no_destructor(ty) {
            return true;
        }
        match ty.kind() {
            TyKind::KgenPointer { .. } | TyKind::Ref(_) | TyKind::LitRefPack { .. } => true,
            TyKind::Func(func) => func.environment.captures().is_none(),
            pointer if pointer.is_pointer() => true,
            TyKind::Tuple(items) | TyKind::RuntimePack(items) | TyKind::Variant(items) => {
                items.iter().all(|item| self.copy_runs_no_code(item))
            }
            TyKind::PopArray { .. } => true,
            struct_ty if let Some((name, arguments)) = struct_ty.as_non_simd_struct() => {
                self.structure(name).is_some_and(|declaration| {
                    declaration.conformances.iter().any(|row| {
                        row.trait_name == "IsTriviallyCopyable"
                            && row_holds_at(
                                &row.conditions,
                                &declaration.argument_view(),
                                &declaration.view_arguments(arguments),
                                &|_, _| None,
                            ) == Some(true)
                    })
                })
            }
            _ => false,
        }
    }

    /// [`Self::drop_runs_no_code`], `visiting` the structs under way: a
    /// recursive struct answers no.
    fn drop_runs_no_code_within(&self, ty: &Ty, visiting: &mut Vec<SymbolRef>) -> bool {
        if has_no_destructor(ty) {
            return true;
        }
        match ty.kind() {
            TyKind::KgenPointer { .. } | TyKind::Ref(_) | TyKind::LitRefPack { .. } => true,
            // A parametric function type no runtime value has, and a
            // function value that captures nothing.
            TyKind::GenericFunc(_) if !ty.is_runtime_function() => true,
            TyKind::Func(func) => func.environment.captures().is_none(),
            pointer if pointer.is_pointer() => true,
            TyKind::Tuple(_) => true,
            TyKind::RuntimePack(items) | TyKind::Variant(items) => items
                .iter()
                .all(|item| self.drop_runs_no_code_within(item, visiting)),
            TyKind::PopArray { .. } => true,
            TyKind::Param { bounds, .. } => bounds
                .iter()
                .any(|bound| self.is_or_refines(bound, LangItem::TrivialRegisterPassable)),
            struct_ty
                if let Some((name, arguments)) = struct_ty.as_non_simd_struct()
                    && !visiting.contains(name) =>
            {
                let Some(declaration) = self.structure(name) else {
                    return false;
                };
                let row = declaration
                    .conformances
                    .iter()
                    .find(|row| row.trait_name == "IsTriviallyDeinitable");
                if declaration.explicit_destroy.is_some() {
                    return false;
                }
                if let Some(holds) = row.and_then(|row| {
                    row_holds_at(
                        &row.conditions,
                        &declaration.argument_view(),
                        &declaration.view_arguments(arguments),
                        &|_, _| None,
                    )
                }) {
                    return holds;
                }
                let fieldwise = row.is_some_and(|row| {
                    !matches!(row.conditions.as_slice(), [] | [GenericConstraint::Bool(_)])
                });
                if declaration.member("__deinit__").is_some() && !fieldwise {
                    return false;
                }
                visiting.push(name.clone());
                let trivial = self
                    .field_types(ty)
                    .unwrap_or(Cow::Borrowed(&declaration.fields))
                    .iter()
                    .all(|(_, field)| self.drop_runs_no_code_within(field, visiting));
                visiting.pop();
                trivial
            }
            _ => false,
        }
    }

    /// The requirement a call through `bounds` selects by its `dispatch`
    /// symbol: one a bound trait declares, or a parent it refines, nearest
    /// first. A compiler-known lifecycle trait no declaration answers is
    /// read by its upstream declaration (`TraitDeclaration::lifecycle`), so
    /// `x.copy()` over `T: Copyable` binds `Copyable`'s `copy`.
    pub fn bound_requirement(
        &self,
        bounds: &[String],
        dispatch: &str,
    ) -> Option<&TraitRequirement> {
        self.declaring_trait(bounds, dispatch)
            .map(|(_, requirement)| requirement)
    }

    /// The requirement a witness of `trait_name`'s `requirement` names:
    /// its dispatch symbol among the requirements of its trait, as
    /// upstream's `#kgen.get_witness` names an entry of the conformance's
    /// table.
    pub fn witness_requirement(
        &self,
        trait_name: &str,
        requirement: &str,
    ) -> Option<&TraitRequirement> {
        self.bound_requirement(&[trait_name.to_string()], requirement)
    }

    /// [`Self::bound_requirement`], with the name of the trait declaring
    /// it: the trait a witness of the requirement is looked up in.
    pub fn declaring_trait(
        &self,
        bounds: &[String],
        dispatch: &str,
    ) -> Option<(String, &TraitRequirement)> {
        let mut visited = BTreeSet::new();
        let mut pending: VecDeque<&str> = bounds.iter().map(String::as_str).collect();
        while let Some(name) = pending.pop_front() {
            if !visited.insert(name) {
                continue;
            }
            let Some(declaration) = self
                .trait_declaration(name)
                .or_else(|| TraitDeclaration::lifecycle(name))
            else {
                continue;
            };
            if let Some(requirement) = declaration
                .requirements
                .iter()
                .find(|requirement| requirement.dispatch == dispatch)
            {
                return Some((name.to_string(), requirement));
            }
            pending.extend(declaration.refines.iter().map(String::as_str));
        }
        None
    }

    /// The requirement a method or subscript call of the trait-dispatch
    /// symbol `target` binds over a receiver of type `receiver`, as
    /// upstream's `lit.call` names `@Trait::method`: the one the bound it
    /// was selected through declares (`refined_bound`, upstream's downcast
    /// receiver, and the element bound of a pack element receiver), else
    /// the one the receiver type parameter's own bounds
    /// declare, through any reference to it.
    pub fn call_requirement(
        &self,
        target: &str,
        receiver: Option<&Ty>,
        refined_bound: Option<&[String]>,
    ) -> Option<&TraitRequirement> {
        if !mojito_symbol::symbol::is_trait_dispatch_symbol(target) {
            return None;
        }
        let bounds = refined_bound.or_else(|| {
            match receiver.map(|receiver| receiver_value_ty(receiver).kind()) {
                Some(TyKind::Param { bounds, .. }) => Some(bounds.as_slice()),
                _ => None,
            }
        })?;
        self.bound_requirement(bounds, target)
    }

    /// Whether the struct `owner`'s method `method` (its symbol's part after
    /// the receiver separator) is reached from `owner`'s type, so its
    /// member table names its instances: a special method (lifecycle,
    /// operator, or protocol), or a requirement of a trait `owner` declares,
    /// directly or through a parent, as upstream nests these members under
    /// the struct's symbol and its conformances' witness tables. A
    /// conformance to a trait no declaration answers for reaches every
    /// method. A method of no struct is reached from no type.
    pub fn reached_from_type(&self, owner: &str, method: &str) -> bool {
        let Some(declaration) = self.structure(owner) else {
            return false;
        };
        let source = method.split('$').next().unwrap_or(method);
        if source.len() > 4 && source.starts_with("__") && source.ends_with("__") {
            return true;
        }
        let mut visited = BTreeSet::new();
        let mut pending: VecDeque<&str> = declaration
            .declared
            .iter()
            .map(|row| row.trait_name.as_str())
            .collect();
        while let Some(name) = pending.pop_front() {
            if !visited.insert(name) {
                continue;
            }
            let Some(declaration) = self.trait_declaration(name) else {
                if mojito_types::conformance::LIFECYCLE_TRAITS.contains(&name) {
                    continue;
                }
                return true;
            };
            if declaration
                .requirements
                .iter()
                .any(|requirement| requirement.name == source)
            {
                return true;
            }
            pending.extend(declaration.refines.iter().map(String::as_str));
        }
        false
    }

    /// Every declaration, the imported package's decoded and joined to the
    /// program's own: own structs, then the package's in package order;
    /// own functions, then the package's the program does not lower. For a
    /// consumer of the whole program, such as its disassembly.
    #[must_use]
    pub fn materialized(&self) -> Self {
        let mut declarations = Self {
            structs: self.structs.clone(),
            functions: self.functions.clone(),
            traits: self.traits.clone(),
            imported: None,
            collectors: self.collectors.clone(),
        };
        if let Some(imported) = &self.imported {
            imported.materialize_into(&mut declarations);
        }
        declarations
    }

    fn own_trait(&self, name: &str) -> Option<&TraitDeclaration> {
        self.traits
            .binary_search_by(|declaration| declaration.name.as_str().cmp(name))
            .ok()
            .map(|position| &self.traits[position])
    }
}

/// A package's declarations as one importer sees them: the package's own,
/// shared by every importer in the process, and the records this importer's
/// lookups reached that do not decode, its own.
#[derive(Debug, Clone)]
pub struct ImportedDeclarations {
    package: Arc<PackageDeclarations>,
    reached: ReachedFailures,
}

impl ImportedDeclarations {
    /// The function declaration `name`, decoded on first use.
    pub fn function(&self, name: &str) -> Option<&FunctionDeclaration> {
        let declaration = self.package.function(name);
        if declaration.is_none() {
            self.reached
                .note(&self.package, self.package.function_entry(name));
        }
        declaration
    }

    /// The struct declaration `name`, decoded on first use.
    pub fn structure(&self, name: &str) -> Option<&StructDeclaration> {
        let declaration = self.package.structure(name);
        if declaration.is_none() {
            self.reached
                .note(&self.package, self.package.struct_entry(name));
        }
        declaration
    }

    /// The trait declaration `name`, decoded on first use.
    pub fn trait_declaration(&self, name: &str) -> Option<&TraitDeclaration> {
        let declaration = self.package.trait_declaration(name);
        if declaration.is_none() {
            self.reached
                .note(&self.package, self.package.trait_entry(name));
        }
        declaration
    }

    /// The package's declarations.
    pub const fn package(&self) -> &Arc<PackageDeclarations> {
        &self.package
    }

    /// Why each record this view's lookups reached does not decode, in
    /// package order.
    pub fn failures(&self) -> Vec<String> {
        self.reached.messages(&self.package)
    }

    /// Append every package declaration `declarations` does not declare
    /// itself, in package order, its traits sorted by name.
    fn materialize_into(&self, declarations: &mut Declarations) {
        let own: BTreeSet<String> = declarations
            .structs
            .iter()
            .map(|declaration| declaration.name.clone())
            .collect();
        for (position, name) in self.package.struct_names().enumerate() {
            if !own.contains(name) {
                match self.package.structure_at(position) {
                    Some(declaration) => declarations.structs.push(declaration.clone()),
                    None => self
                        .reached
                        .note(&self.package, self.package.struct_entry(name)),
                }
            }
        }
        let lowered: BTreeSet<String> = declarations
            .functions
            .iter()
            .map(|declaration| declaration.lowered_name.clone())
            .collect();
        for (position, name) in self.package.function_names().enumerate() {
            if !lowered.contains(name) {
                match self.package.function_at(position) {
                    Some(declaration) => declarations.functions.push(declaration.clone()),
                    None => self
                        .reached
                        .note(&self.package, self.package.function_entry(name)),
                }
            }
        }
        for name in self.package.traits() {
            if let Err(position) = declarations
                .traits
                .binary_search_by(|declaration| declaration.name.as_str().cmp(name))
                && let Some(declaration) = self.trait_declaration(name)
            {
                declarations.traits.insert(position, declaration.clone());
            }
        }
    }
}

/// A body's signature, read from its declaration: upstream's
/// `getFunctionType()` on the body's generator.
#[derive(Debug, Clone, Copy)]
pub struct Signature<'d> {
    declaration: Option<&'d FunctionDeclaration>,
}

impl<'d> Signature<'d> {
    /// The signature `declaration` gives its body; an undeclared body's
    /// ([`Self::undeclared`]) for `None`.
    pub const fn of(declaration: Option<&'d FunctionDeclaration>) -> Self {
        Self { declaration }
    }

    /// The module initializer's signature: no parameters, a `None`
    /// result, and no raise.
    pub const fn undeclared() -> Self {
        Self { declaration: None }
    }

    /// The declaration the signature reads, `None` for an undeclared body.
    pub const fn declaration(&self) -> Option<&'d FunctionDeclaration> {
        self.declaration
    }

    /// The parameter slots a body binds: its receiver, its regular
    /// parameters, its collectors, and its `byref_result`.
    pub fn slot_count(&self) -> usize {
        self.declaration.map_or(0, |declaration| {
            usize::from(declaration.has_receiver)
                + declaration.param_types.len()
                + usize::from(declaration.variadic.is_some())
                + usize::from(declaration.kw_variadic.is_some())
                + usize::from(declaration.byref_result())
        })
    }

    /// The slot of the `byref_result` the result initializes, the last
    /// parameter slot ([`FunctionDeclaration::byref_result`]); `None`
    /// when the function returns its result as its value.
    pub fn result_slot(&self) -> Option<usize> {
        self.declaration
            .filter(|declaration| declaration.byref_result())
            .map(|_| self.slot_count() - 1)
    }

    /// Whether the result is passed in memory
    /// ([`FunctionDeclaration::byref_result`]).
    pub fn byref_result(&self) -> bool {
        self.declaration
            .is_some_and(FunctionDeclaration::byref_result)
    }

    /// The convention slot `slot` binds by.
    pub fn convention(&self, slot: usize) -> Option<ArgConvention> {
        let declaration = self.declaration.filter(|_| slot < self.slot_count())?;
        match declaration.slot_parameter(slot) {
            SlotParameter::Receiver => declaration.receiver_convention,
            SlotParameter::Position(index) => {
                declaration.param_conventions.get(index).copied().flatten()
            }
            SlotParameter::Variadic => declaration.variadic_convention,
            SlotParameter::KwVariadic => declaration.kw_variadic_convention,
            SlotParameter::Result => Some(ArgConvention::Out),
        }
    }

    /// Whether slot `slot` is consuming (`var`): the callee owns, and
    /// drops, the value.
    pub fn is_owned(&self, slot: usize) -> bool {
        matches!(self.convention(slot), Some(ArgConvention::Var))
    }

    /// Whether slot `slot` is a `deinit` parameter, consumed at its drop
    /// point without its whole-value `__deinit__`.
    pub fn is_deinit(&self, slot: usize) -> bool {
        matches!(self.convention(slot), Some(ArgConvention::Deinit))
    }

    /// Whether slot `slot` is a written-back reference (`mut`/`ref`).
    pub fn is_ref(&self, slot: usize) -> bool {
        ArgConvention::is_reference(self.convention(slot))
    }

    /// The type slot `slot` binds: a regular parameter's value type (a
    /// `ref` argument's referent, [`FunctionDeclaration::value_ty`]), the
    /// `byref_result`'s declared result, and the receiver's or a
    /// collector's as `entry` types it, a body's entry slot or a function
    /// op's entry-block argument, as upstream types its entry block.
    pub fn param_ty_with(
        &self,
        slot: usize,
        entry: impl FnOnce(usize) -> Option<Ty>,
    ) -> Option<Ty> {
        let declaration = self.declaration.filter(|_| slot < self.slot_count())?;
        match declaration.slot_parameter(slot) {
            SlotParameter::Position(index) => declaration.value_ty(index).cloned(),
            SlotParameter::Result => Some(declaration.ret_ty.clone()),
            SlotParameter::Receiver | SlotParameter::Variadic | SlotParameter::KwVariadic => {
                entry(slot)
            }
        }
    }

    /// The type of every parameter slot, in slot order, as
    /// [`Self::param_ty_with`] gives it; a slot `entry` types by nothing
    /// is left out.
    pub fn param_tys_with(&self, entry: impl Fn(usize) -> Option<Ty>) -> Vec<Ty> {
        (0..self.slot_count())
            .filter_map(|slot| self.param_ty_with(slot, &entry))
            .collect()
    }

    /// What the body returns: the declared result, or the `None` type
    /// when the result is passed in memory, as upstream's full result type
    /// is `None` beside a `byref_result`, and for an undeclared body.
    pub fn ret_ty(&self) -> Ty {
        self.declaration
            .filter(|declaration| !declaration.byref_result())
            .map_or_else(Ty::none, |declaration| declaration.ret_ty.clone())
    }

    /// Whether the result is a reference.
    pub fn returns_reference(&self) -> bool {
        self.declaration
            .is_some_and(|declaration| declaration.returns_reference)
    }

    /// Whether the function raises.
    pub fn raises(&self) -> bool {
        self.declaration
            .is_some_and(|declaration| declaration.raises)
    }

    /// The declared error type of a typed `raises`.
    pub fn error_ty(&self) -> Option<&'d Ty> {
        self.declaration?.error_ty.as_ref()
    }

    /// Whether a call of the function can leave by a raise: it raises,
    /// and its error type is not `Never`, which elaborating a `raises E`
    /// at `E = Never` leaves and which no raise produces.
    pub fn can_raise(&self) -> bool {
        self.raises() && self.error_ty().is_none_or(|ty| *ty != TyKind::Never)
    }

    /// The reference mask of every slot, the receiver included.
    pub fn ref_mask(&self) -> Vec<bool> {
        (0..self.slot_count())
            .map(|slot| self.is_ref(slot))
            .collect()
    }
}

/// The declared lists a list's construction is spelled over:
/// `VariadicList`'s, its instance's, and its `@implicit` constructor's
/// whole list, the constructor's application's.
#[derive(Debug, Clone, Copy, Default)]
pub struct ListDecls<'a> {
    pub list: &'a [ParamDecl],
    pub constructor: &'a [ParamDecl],
}

/// The declared lists of the collectors a body binds, `VariadicList`'s and
/// `VariadicPack`'s, which a body's lowering holds while the package
/// declaring them is not yet linked.
#[derive(Debug, Clone, Default)]
pub struct CollectorParams {
    list: Vec<ParamDecl>,
    pack: Vec<ParamDecl>,
}

impl CollectorParams {
    /// The lists `structure` gives the two structs, none for one it does
    /// not declare.
    pub fn of<'a>(structure: impl Fn(&str) -> Option<&'a [ParamDecl]>) -> Self {
        let params = |item: mojito_ast::lang_items::LangItem| {
            structure(item.linked()).map_or_default(<[ParamDecl]>::to_vec)
        };
        Self {
            list: params(mojito_ast::lang_items::LangItem::VariadicList),
            pack: params(mojito_ast::lang_items::LangItem::VariadicPack),
        }
    }

    /// The lists, borrowed.
    pub fn decls(&self) -> CollectorDecls<'_> {
        CollectorDecls {
            list: &self.list,
            pack: &self.pack,
        }
    }
}

/// Attach `package`'s declarations to `declarations`, an importer's own.
pub fn link_declarations(declarations: &mut Declarations, package: &Arc<PackageDeclarations>) {
    declarations.imported = Some(ImportedDeclarations {
        package: Arc::clone(package),
        reached: ReachedFailures::default(),
    });
}

/// The declaration `structure` finds for a value of the struct type
/// `ty`, beside the arguments it is read at.
///
/// It reads `ty` as [`Declarations::struct_instance`] does: a closed
/// instance's own declaration
/// ([`mojito_symbol::symbol::member_table_name`]) at no arguments, or else
/// the template `ty` names at its own arguments.
pub fn struct_instance_in<'d, 't, D>(
    ty: &'t Ty,
    structure: impl Fn(&str) -> Option<&'d D>,
) -> Option<(&'d D, &'t [TyArg])> {
    let TyKind::Struct(name, arguments) = ty.kind() else {
        return None;
    };
    mojito_symbol::symbol::member_table_name(ty)
        .filter(|instance| **instance != **name)
        .and_then(|instance| structure(&instance))
        .map(|declaration| (declaration, &[][..]))
        .or_else(|| Some((structure(name)?, arguments.as_slice())))
}

/// The type of the value an entry register of type `entry` binds: a
/// by-address parameter's entry is a `!kgen.pointer` to it, any other's
/// the value itself.
pub fn entry_parameter_ty(entry: &Ty) -> &Ty {
    entry.kind().kgen_pointee().unwrap_or(entry)
}

/// The value a receiver or callee operand of `ty` passes: the referent of
/// the reference it is passed as ([`addressed_receiver`]).
#[must_use]
pub fn receiver_value_ty(ty: &Ty) -> &Ty {
    addressed_receiver(ty).map_or(ty, |reference| &reference.referent)
}

/// The reference a receiver, or a bound's callee, operand of type
/// `operand` passes.
///
/// A receiver's value is always a nominal type (a struct, a type
/// parameter, a trait), since no type declares a method on a reference, so
/// `ref<Self>` against `Self` is exactly an operand of reference type.
#[must_use]
pub fn addressed_receiver(operand: &Ty) -> Option<&RefTy> {
    match operand.kind() {
        TyKind::Ref(reference) => Some(reference),
        _ => None,
    }
}

/// A compiler-known scalar or KGEN value, whose drop runs no code: a
/// `!kgen.string` is a borrowed descriptor of static text, and a
/// `!kgen.generator` holds nothing.
pub fn has_no_destructor(ty: &Ty) -> bool {
    ty.is_simd()
        || ty.is_bool()
        || ty.is_string_literal()
        || ty.is_numeric_literal()
        || matches!(
            ty.kind(),
            TyKind::None
                | TyKind::Never
                | TyKind::Index
                | TyKind::I1
                | TyKind::Ui8
                | TyKind::KgenDtype
                | TyKind::KgenString
                | TyKind::KgenSimd { .. }
                | TyKind::KgenAddressSimd { .. }
                | TyKind::Generator(_)
        )
}

/// Whether a conformance row's `conditions` hold at a struct
/// application's `arguments` over its binders `decls`: any condition
/// holding proves it and none means no instance conforms. A conformance
/// of a type is what `conforms` answers for it. `None` where a condition
/// asks what these arguments leave open or what only the elaborator
/// decides (a conformance `conforms` leaves open, a field's facet).
fn row_holds_at(
    conditions: &[GenericConstraint],
    decls: &[ParamDecl],
    arguments: &[TyArg],
    conforms: &dyn Fn(&Ty, &str) -> Option<bool>,
) -> Option<bool> {
    let context = ParamContext::detached();
    let bindings = mojito_types::types::struct_argument_bindings(&context, decls, arguments);
    let packs = struct_pack_arguments(decls, arguments);
    let judge = Judge {
        context: &context,
        bindings: &bindings,
        packs: &packs,
        conforms,
    };
    let mut verdict = Some(false);
    for condition in conditions {
        match judge.holds(condition) {
            Some(true) => return Some(true),
            Some(false) => {}
            None => verdict = None,
        }
    }
    verdict
}

/// The element types a struct application's `arguments` give each of its
/// declared variadic type binders `decls`: every argument from the
/// binder's position on, as a pack's elements trail its application
/// (`Tuple[Int, Bool]`).
fn struct_pack_arguments(
    decls: &[ParamDecl],
    arguments: &[TyArg],
) -> HashMap<mojito_types::param_expr::ParamId, Vec<Ty>> {
    decls
        .iter()
        .enumerate()
        .filter_map(|(position, decl)| match decl {
            ParamDecl::Type {
                id, variadic: true, ..
            } => arguments
                .get(position..)?
                .iter()
                .map(|argument| match argument {
                    TyArg::Ty(ty) => Some(ty.clone()),
                    TyArg::Val(_) | TyArg::Origin(..) => None,
                })
                .collect::<Option<Vec<_>>>()
                .map(|elements| (id.clone(), elements)),
            _ => None,
        })
        .collect()
}

/// The verdict of a conformance row's conditions at one struct
/// application: its binders' `bindings`, its packs' elements `packs`, and
/// the conformances `conforms` decides.
struct Judge<'a> {
    context: &'a ParamContext,
    bindings: &'a mojito_types::param_expr::ParamBindings,
    packs: &'a HashMap<mojito_types::param_expr::ParamId, Vec<Ty>>,
    conforms: &'a dyn Fn(&Ty, &str) -> Option<bool>,
}

impl Judge<'_> {
    /// [`row_holds_at`] of one condition.
    fn holds(&self, condition: &GenericConstraint) -> Option<bool> {
        let (context, bindings) = (self.context, self.bindings);
        let holds = |inner: &GenericConstraint| self.holds(inner);
        match condition {
            GenericConstraint::Conforms {
                operand,
                trait_name,
            } => match operand {
                ConstraintOperand::Param(param) => {
                    (self.conforms)(bindings.types().get(&param.id)?, trait_name)
                }
                ConstraintOperand::Type(ty) => (self.conforms)(ty, trait_name),
                ConstraintOperand::Values(list) => match list.as_ref() {
                    ConstraintOperand::Param(param) => self
                        .packs
                        .get(&param.id)?
                        .iter()
                        .try_fold(true, |all, element| {
                            Some(all && (self.conforms)(element, trait_name)?)
                        }),
                    _ => None,
                },
                _ => None,
            },
            GenericConstraint::Trivial(kind, operand) => {
                let ty = match operand {
                    ConstraintOperand::Param(param) => bindings.types().get(&param.id)?,
                    ConstraintOperand::Type(ty) => ty,
                    _ => return None,
                };
                (self.conforms)(ty, mojito_types::types::trivial_predicate_spelling(*kind))
            }
            GenericConstraint::WithMessage(inner, _) => holds(inner),
            GenericConstraint::Bool(value) => Some(*value),
            GenericConstraint::Not(inner) => holds(inner).map(|value| !value),
            GenericConstraint::And(left, right) => match (holds(left), holds(right)) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            },
            GenericConstraint::Or(left, right) => match (holds(left), holds(right)) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            },
            GenericConstraint::Eq(left, right) | GenericConstraint::Ne(left, right) => {
                let value = |operand: &ConstraintOperand| {
                    let expression = match operand {
                        ConstraintOperand::Expr(expression) => expression.clone(),
                        ConstraintOperand::Value(value) => return Some(value.clone()),
                        ConstraintOperand::Param(param) => bindings.lookup(param)?.clone(),
                        _ => return None,
                    };
                    context
                        .replace(&expression, bindings)
                        .and_then(|replaced| context.fold(&replaced))
                        .ok()?
                        .as_constant()
                        .cloned()
                };
                let (left, right) = (value(left)?, value(right)?);
                let equal = match (integer_value(&left), integer_value(&right)) {
                    (Some(left), Some(right)) => left == right,
                    _ => left == right,
                };
                Some(equal == matches!(condition, GenericConstraint::Eq(..)))
            }
            _ => None,
        }
    }
}
