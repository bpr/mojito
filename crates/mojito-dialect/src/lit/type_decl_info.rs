//! What a module's declarations say of a type.
//!
//! This is upstream's `TypeDeclInfo` (`Mojo/lib/LowerLIT/CheckLifetimes.cpp`):
//! the module's symbol table, asked of a type, whose struct's declaration is
//! read at the type's arguments through a
//! [`ParameterEvaluator`](crate::kgen::parameter_evaluator::ParameterEvaluator).

use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

use pliron::builtin::ops::ModuleOp;
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::Context;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::utils::table::HMap;

use mojito_ast::lang_items::LangItem;
use mojito_native_core::target::{NativeTarget, Triple};

use super::application::application;
use super::assumptions::Assumptions;
use super::signature::PayloadEnvironment;
use super::structs::StructDeclOp;
use super::types::{RefPackType, RefType, StructType, TraitType};
use crate::conformance::{
    Conformance, TYPE_OF_ALL_TYPES, TrivialLifecycle, compiler_trait_parents, leaf_conforms,
    trivial_predicate_name, trivial_predicate_spelling,
};
use crate::declaration::{ExplicitDestroyObligation, TraitDeclaration};
use crate::interp::UninitMemAttr;
use crate::kgen::declared_params::DeclaredParams;
use crate::kgen::module::KgenModule;
use crate::kgen::param::attrs::ParamListGetAttr;
use crate::kgen::param::boolean::read_binder;
use crate::kgen::param::domain::{
    LiteralKind, declared_struct, is_function, is_numeric_literal, is_struct, known, literal_slot,
    vector,
};
use crate::kgen::param::list::known_types;
use crate::kgen::param::order::same_value;
use crate::kgen::param::type_value::{reflection_of, type_shape};
use crate::kgen::param::{ParamKey, PayloadBinder};
use crate::kgen::parameter_evaluator::{ParameterEvaluator, folded};
use crate::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use crate::kgen::pog::{ConstraintKey, ConstraintPayload, DeclExtra, PayloadOperand};
use crate::kgen::types as kgen;
use crate::kgen::types::{
    DTypeType, DeferredType, FuncType, GeneratorType, NeverType, NoneType, ParamType,
    ParamTypeBody, PointerType, SimdType, StringType, TargetType, TypeType, VariantType,
};
use crate::layout::{DeclaredFields, LayoutCx, LayoutError};
use crate::mangling::member_table_name;
use crate::mojito::{IndexType, RuntimePackType, VariadicPackType};
use crate::pop::memory::{holds_reference, pointer_struct};
use crate::pop::types::{ArrayType, FloatLiteralType, IntLiteralType};
use crate::types::{PayloadTyArg, dyn_cast, isa};
use crate::variadic_list::pack_owned;

/// The symbol table of a module, and what its rules have answered of a type.
///
/// The default declares nothing.
#[derive(Default)]
pub struct TypeDeclInfo {
    module: Rc<KgenModule>,
    answers: RefCell<HMap<(Rule, TypeHandle), bool>>,
}

impl TypeDeclInfo {
    /// The declarations of `module` and of the package it links.
    ///
    /// # Errors
    ///
    /// As [`KgenModule::of`].
    pub fn of(ctx: &Context, module: ModuleOp) -> Result<Self> {
        KgenModule::of(ctx, module).map(Self::new)
    }

    pub fn new(module: impl Into<Rc<KgenModule>>) -> Self {
        Self {
            module: module.into(),
            answers: RefCell::default(),
        }
    }

    /// Ask each rule again: a struct of the module has another declaration.
    pub fn redeclared(&self) {
        self.answers.borrow_mut().clear();
    }

    /// The declarations the module's symbols name.
    pub fn module(&self) -> &KgenModule {
        &self.module
    }

    /// The declaration a value of the struct type `ty` instantiates, beside
    /// the arguments it is read at.
    ///
    /// Upstream's `SIMD[dt, n]` is its instance, which the elaborator declares
    /// for every closed `SIMD` a body holds, read at no arguments. Any other
    /// application, and a `SIMD` with no declared instance, reads the template
    /// it names at its own arguments.
    pub fn struct_instance(
        &self,
        ctx: &Context,
        ty: TypeHandle,
    ) -> Option<(StructDeclOp, Vec<PayloadTyArg>)> {
        let applied = dyn_cast::<StructType>(ctx, ty)?;
        instance_symbol(ctx, ty)
            .and_then(|instance| self.module.lookup_struct(&instance))
            .map(|declaration| (declaration, Vec::new()))
            .or_else(|| {
                let declaration = self.module.lookup_struct(&applied.symbol)?;
                Some((declaration, applied.args.clone()))
            })
    }

    /// The declaration position of the field `field` of a value of the struct
    /// type `ty` ([`Self::struct_instance`]).
    pub fn field_position(&self, ctx: &Context, ty: TypeHandle, field: &str) -> Option<usize> {
        let (declaration, _) = self.struct_instance(ctx, ty)?;
        declaration
            .fields(ctx)
            .iter()
            .position(|(candidate, _)| candidate == field)
    }

    /// The lifecycle member `member` of the struct `ty` names, `None` for a
    /// struct without one or any other type.
    pub fn struct_member(&self, ctx: &Context, ty: TypeHandle, member: &str) -> Option<String> {
        self.nominal(ctx, ty)?.0.member(ctx, member)
    }

    /// The fields of a value of the declared struct type `ty` at its arguments
    /// ([`Self::struct_instance`], [`DeclaredParams::application`]).
    ///
    /// `None` for any other type, or one whose fields its arguments do not
    /// close. An application to the struct's own parameters has the fields as
    /// declared.
    pub fn field_types(&self, ctx: &Context, ty: TypeHandle) -> Option<Vec<(String, TypeHandle)>> {
        let (declaration, arguments) = self.struct_instance(ctx, ty)?;
        let fields = declaration.fields(ctx);
        let generator = declaration.generator(ctx)?;
        if generator.decls.is_empty() {
            return Some(fields);
        }
        let name = declaration.symbol(ctx)?;
        let application = DeclaredParams::new(ctx, &generator).application(ctx, &name, &arguments);
        fields
            .into_iter()
            .map(|(name, field)| Some((name, application.rebound_type(ctx, field)?)))
            .collect()
    }

    /// The element types a `kgen.struct.gep` of a pointer to a value of `ty`
    /// indexes, in layout order: a declared struct's fields
    /// ([`Self::field_types`]), a literal struct's elements, or a `SIMD`'s one
    /// `!kgen.simd` field. `None` for any other type.
    pub fn struct_gep_fields(&self, ctx: &Context, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
        if let Some(SimdType { width, dtype }) = vector(ctx, ty) {
            return Some(vec![SimdType::get(ctx, width, dtype).into()]);
        }
        literal_elements(ctx, ty).or_else(|| {
            let fields = self.field_types(ctx, ty)?;
            Some(fields.into_iter().map(|(_, field)| field).collect())
        })
    }

    /// Whether a copy of a value of `ty` is the value itself, as upstream's
    /// parser loads a register-passable trivial value into an SSA value.
    ///
    /// It is for a compiler-known type upstream declares
    /// `TrivialRegisterPassable` and for a struct that declares it
    /// unconditionally, directly or through a refining trait. The trait forbids
    /// a custom copy constructor or destructor and requires every field to
    /// conform, so such a struct also owns no `__copyinit__` or `__deinit__` and
    /// holds only fields this answers for, each judged at the struct's
    /// arguments. A field the arguments leave open answers no, and so does a
    /// conditional conformance until the elaborator decides it. A type parameter
    /// answers yes where a bound is or refines `TrivialRegisterPassable`, and a
    /// `thin` function value does, being a bare code pointer.
    ///
    /// # Errors
    ///
    /// A trait of the linked package with no op ([`KgenModule::lookup_trait`]).
    pub fn copy_is_identity(&self, ctx: &Context, ty: TypeHandle) -> Result<bool> {
        self.answer((Rule::CopyIsIdentity, ty), || {
            if is_trivially_register_passable_leaf(ctx, ty) {
                return Ok(true);
            }
            if let Some(func) = dyn_cast::<FuncType>(ctx, ty) {
                return Ok(func.metadata.origins.environment == PayloadEnvironment::Thin);
            }
            if let Some(bounds) = parameter_bounds(ctx, ty) {
                return self.any_refines(ctx, &bounds, &[LangItem::TrivialRegisterPassable]);
            }
            let Some((declaration, _)) = self.nominal(ctx, ty) else {
                return Ok(false);
            };
            if !self.declares_trivial_register_passable(ctx, declaration)? {
                return Ok(false);
            }
            self.field_types(ctx, ty).map_or(Ok(false), |fields| {
                all(fields, |(_, field)| self.copy_is_identity(ctx, field))
            })
        })
    }

    /// Whether `ty` is an instance of a struct carrying
    /// `@__transparent_wrapper`, which upstream's `LowerLIT` replaces by its one
    /// field.
    pub fn transparent_wrapper(&self, ctx: &Context, ty: TypeHandle) -> bool {
        self.struct_instance(ctx, ty)
            .is_some_and(|(declaration, _)| declaration.is_transparent_wrapper(ctx))
    }

    /// Whether a value of `ty` is its one field once upstream's `LowerLIT` has
    /// run (`SingletonTypeHelper`): a register-passable
    /// [`Self::transparent_wrapper`] of one field (`Int`, `Bool`, `Pointer`),
    /// whose creation and field read are no operation there. Any other struct of
    /// one field stays a `!kgen.struct`.
    ///
    /// # Errors
    ///
    /// As [`Self::copy_is_identity`].
    pub fn flattened_singleton(&self, ctx: &Context, ty: TypeHandle) -> Result<bool> {
        self.answer((Rule::FlattenedSingleton, ty), || {
            let one_field = self.transparent_wrapper(ctx, ty)
                && self
                    .struct_gep_fields(ctx, ty)
                    .is_some_and(|fields| fields.len() == 1);
            Ok(one_field && self.register_passable(ctx, ty)?)
        })
    }

    /// The type LLVM translation sees for a value of `ty`, as upstream's
    /// `LowerKGENToLLVM` lowers it.
    ///
    /// A struct whose declaration is register-passable and holds one field is
    /// that field at the struct's arguments, unwrapped again while the field is
    /// such a struct: a `SIMD` is its `!kgen.simd` storage. A `Pointer`
    /// application is the opaque `ptr addrspace(N)`, a `!kgen.pointer` to `None`
    /// in its own address space. Any other type is itself, a literal
    /// `!kgen.struct` of one element included. No origin's `mut=` value changes a
    /// layout, so each is left open.
    pub fn translated_type(&self, ctx: &Context, ty: TypeHandle) -> TypeHandle {
        let open = OpenMutabilities(&self.module);
        let mut translated = Replacing::new(ctx, &open).ty(ty).unwrap_or(ty);
        loop {
            let pointer = pointer_struct(ctx, translated);
            if let Some(space) = pointer.and_then(|pointer| pointer.space(ctx)) {
                return PointerType::get(ctx, NoneType::get(ctx).into(), space).into();
            }
            match self.register_field(ctx, translated) {
                Some(field) => translated = field,
                None => return translated,
            }
        }
    }

    /// The type LLVM translation sees for an LLVM intrinsic call's result of
    /// `ty`: [`Self::translated_type`], with a `!kgen.struct`'s elements each
    /// translated, as `LowerKGENToLLVM` lowers one element-wise
    /// (`vector.deinterleave2`'s result).
    pub fn translated_intrinsic_type(&self, ctx: &Context, ty: TypeHandle) -> TypeHandle {
        let translated = self.translated_type(ctx, ty);
        let elements = dyn_cast::<kgen::StructType>(ctx, translated).map(|held| held.0.clone());
        elements.map_or(translated, |elements| {
            let elements = elements
                .into_iter()
                .map(|element| self.translated_intrinsic_type(ctx, element))
                .collect();
            kgen::StructType::get(ctx, elements).into()
        })
    }

    /// Whether a value of `ty` is register-passable, as upstream's
    /// `getRegisterPassability` answers anything but `MemoryOnly`.
    ///
    /// It is for a type whose copy is the value itself, a `StringLiteral` or
    /// `None`, an MLIR type or a function value, which upstream holds as a raw
    /// MLIR value, a tuple or pack of register-passable elements, a type
    /// parameter bounded by `RegisterPassable` or a refinement of it, and a
    /// struct declaring one of those traits where its conditions hold at the
    /// struct's arguments (`Optional[Int]`). Anything else is memory-only: a
    /// conditional conformance its arguments leave open and a type parameter
    /// with no such bound included, as `MemoryOnly` is upstream's default.
    ///
    /// # Errors
    ///
    /// As [`Self::copy_is_identity`].
    pub fn register_passable(&self, ctx: &Context, ty: TypeHandle) -> Result<bool> {
        self.answer((Rule::RegisterPassable, ty), || {
            if self.copy_is_identity(ctx, ty)?
                || is_string_literal(ctx, ty)
                || isa::<StringType>(ctx, ty)
                || isa::<DeferredType>(ctx, ty)
                || isa::<TargetType>(ctx, ty)
                || isa::<GeneratorType>(ctx, ty)
                || isa::<IntLiteralType>(ctx, ty)
                || isa::<FloatLiteralType>(ctx, ty)
                || isa::<FuncType>(ctx, ty)
            {
                return Ok(true);
            }
            if let Some(elements) = literal_elements(ctx, ty) {
                return all(elements, |element| self.register_passable(ctx, element));
            }
            if let Some(element) = dyn_cast::<ArrayType>(ctx, ty).map(|array| array.element) {
                return self.register_passable(ctx, element);
            }
            if let Some(bounds) = parameter_bounds(ctx, ty) {
                return self.any_refines(ctx, &bounds, &REGISTER_PASSABLE);
            }
            let Some((declaration, arguments)) = self.nominal(ctx, ty) else {
                return Ok(false);
            };
            for (trait_name, conditions) in declaration.declared_conformances(ctx) {
                if self.any_refines(ctx, &[trait_name], &REGISTER_PASSABLE)?
                    && (is_unconditional(ctx, &conditions)
                        || self.passability_row(ctx, (declaration, &arguments), &conditions)?
                            == Some(true))
                {
                    return Ok(true);
                }
            }
            Ok(false)
        })
    }

    /// Whether a `read` argument of type `ty` is borrowed in a register,
    /// upstream's `imm_reg`: a register-passable type whose destructor is
    /// trivial. Its signature gives any other one an implicit origin.
    ///
    /// # Errors
    ///
    /// As [`Self::copy_is_identity`].
    pub fn borrowed_in_register(&self, ctx: &Context, ty: TypeHandle) -> Result<bool> {
        Ok(self.register_passable(ctx, ty)?
            && self.trivial_lifecycle(ctx, ty, TrivialLifecycle::Deinitable)? == Some(true))
    }

    /// Whether dropping a value of `ty` runs no code, as upstream's
    /// `IsTriviallyDeinitable` answers.
    ///
    /// It runs none for a compiler-known scalar ([`has_no_destructor`]), a
    /// pointer or reference, a parametric function type no runtime value has, a
    /// function value that captures nothing, a `Tuple`'s private storage
    /// (upstream's trivially destructible `!kgen.struct`: the declared
    /// `Tuple.__deinit__` destroys the elements), a pack or `Variant` storage of
    /// such types, and a `!pop.array`, which never destroys its elements.
    ///
    /// A struct answers by its `IsTriviallyDeinitable` row where its arguments
    /// decide it, as upstream's `CheckLifetimes` binds a destructor's
    /// `__unsafe_is_trivially_deinitable` witness to the instance's parameters
    /// and calls none where it is `True` (`VariadicList[T, False]`). Where they
    /// leave the row open, one that must be destroyed explicitly answers no, and
    /// so does one with a destructor of its own. A destructor the row conditions
    /// on the fields is the synthesized one, which only destroys them, so it runs
    /// no code where they run none, judged at the struct's arguments or, when
    /// they leave one open, as declared.
    ///
    /// A type parameter answers yes where a bound is or refines
    /// `TrivialRegisterPassable`, whose conformer has the synthesized trivial
    /// `__deinit__`. Any other type parameter, an associated type, and anything
    /// unknown answer no.
    ///
    /// # Errors
    ///
    /// As [`Self::copy_is_identity`].
    pub fn drop_runs_no_code(&self, ctx: &Context, ty: TypeHandle) -> Result<bool> {
        self.answer((Rule::DropRunsNoCode, ty), || {
            self.drop_runs_no_code_within(ctx, ty, &mut Vec::new())
        })
    }

    /// Whether copying a value of `ty` runs no initializer, as upstream's
    /// `IsTriviallyCopyable` answers.
    ///
    /// It runs none for a value whose copy is the identity, a compiler-known
    /// value with no destructor ([`has_no_destructor`]), a pointer or reference,
    /// a function value that captures nothing, compiler-private tuple, pack, or
    /// `Variant` storage of such types, a `!pop.array`, whose copy copies its
    /// elements' bits, and a struct whose `IsTriviallyCopyable` row holds at its
    /// arguments, which one declaring its own copy initializer never has.
    /// Upstream copies such a value bit for bit, so its lifetime check sees no
    /// copy initialization to turn into a move. Anything else, and a row the
    /// arguments leave open, answers no.
    ///
    /// # Errors
    ///
    /// As [`Self::copy_is_identity`].
    pub fn copy_runs_no_code(&self, ctx: &Context, ty: TypeHandle) -> Result<bool> {
        self.answer((Rule::CopyRunsNoCode, ty), || {
            if self.copy_is_identity(ctx, ty)?
                || has_no_destructor(ctx, ty)
                || captures_nothing(ctx, ty)
                || isa::<ArrayType>(ctx, ty)
            {
                return Ok(true);
            }
            let elements = literal_elements(ctx, ty).or_else(|| alternatives(ctx, ty));
            if let Some(elements) = elements {
                return all(elements, |element| self.copy_runs_no_code(ctx, element));
            }
            let Some((declaration, arguments)) = self.nominal(ctx, ty) else {
                return Ok(false);
            };
            let spelling = trivial_predicate_spelling(TrivialLifecycle::Copyable);
            let Some(row) = declaration.conformance(ctx, spelling) else {
                return Ok(false);
            };
            let holds = row_holds_at(ctx, (declaration, &arguments), &row, &|_, _| Ok(None))?;
            Ok(holds == Some(true))
        })
    }

    /// Whether a read of a value of `ty` may copy it with no `.copy()` spelled,
    /// its conformance to `ImplicitlyCopyable`.
    ///
    /// A type whose copy is the identity, an address, and a function value that
    /// captures nothing may; so may a type parameter one of whose bounds is or
    /// refines the trait, and an aggregate all of whose elements may. A struct
    /// answers by its declared conformance, whose condition must hold at its
    /// arguments; one they leave open answers no.
    ///
    /// # Errors
    ///
    /// As [`Self::copy_is_identity`].
    pub fn implicitly_copyable(&self, ctx: &Context, ty: TypeHandle) -> Result<bool> {
        self.answer((Rule::ImplicitlyCopyable, ty), || {
            if self.copy_is_identity(ctx, ty)?
                || has_no_destructor(ctx, ty)
                || captures_nothing(ctx, ty)
            {
                return Ok(true);
            }
            if let Some(bounds) = parameter_bounds(ctx, ty) {
                for bound in bounds {
                    if (self.module).is_or_refines_trait(ctx, &bound, IMPLICITLY_COPYABLE)? {
                        return Ok(true);
                    }
                }
                return Ok(false);
            }
            let elements = literal_elements(ctx, ty).or_else(|| alternatives(ctx, ty));
            if let Some(elements) = elements {
                return all(elements, |element| self.implicitly_copyable(ctx, element));
            }
            let Some((declaration, arguments)) = self.nominal(ctx, ty) else {
                return Ok(false);
            };
            let Some(row) = declaration.conformance(ctx, IMPLICITLY_COPYABLE) else {
                return Ok(false);
            };
            let conforms = |ty, trait_name: &str| match trait_name {
                IMPLICITLY_COPYABLE => self.implicitly_copyable(ctx, ty).map(Some),
                _ => self.passability_conformance(ctx, ty, trait_name),
            };
            let holds = row_holds_at(ctx, (declaration, &arguments), &row, &conforms)?;
            Ok(holds == Some(true))
        })
    }

    /// Whether a value of `ty` can be implicitly destroyed where `known` holds,
    /// as upstream's `getDestructorForType` answers.
    ///
    /// It can for a register-passable trivial type, whose destructor does
    /// nothing, and for any type that is neither a parameter nor a struct.
    ///
    /// A type parameter is judged by the composition of its bounds and what
    /// `known` states of it: one trait that is or refines `Deinitable` gives it a
    /// destructor, and otherwise it is linear, with the message of the
    /// composition's first trait. An associated type is not asked.
    ///
    /// A struct is judged by its declared conformance to `Deinitable`, whose
    /// condition `known` must prove at the struct's arguments: one it leaves open
    /// is no proof. A struct that spells no such conformance has the implicit one.
    ///
    /// # Errors
    ///
    /// As [`Self::copy_is_identity`].
    pub fn destructor_for_type(
        &self,
        ctx: &Context,
        ty: TypeHandle,
        known: &Assumptions,
    ) -> Result<SpecialMemberInfo> {
        if known.is_contradictory() || self.copy_is_identity(ctx, ty)? {
            return Ok(SpecialMemberInfo::Available);
        }
        if let Some(param) = dyn_cast::<ParamType>(ctx, ty) {
            let Some(mut bounds) = composition(ctx, &param.0) else {
                return Ok(SpecialMemberInfo::Available);
            };
            bounds.extend(known.traits_of(ctx, ty));
            let message = self.linear_message(ctx, &bounds)?;
            return Ok(message.map_or(SpecialMemberInfo::Available, |message| {
                SpecialMemberInfo::Unavailable {
                    message,
                    archetype: true,
                }
            }));
        }
        let Some((declaration, arguments)) = self.nominal(ctx, ty) else {
            return Ok(SpecialMemberInfo::Available);
        };
        let conformances = declaration.declared_conformances(ctx);
        let Some((_, conditions)) = conformances.iter().find(|(name, _)| name == DEINITABLE) else {
            return Ok(SpecialMemberInfo::Available);
        };
        let holds = row_holds_at(ctx, (declaration, &arguments), conditions, &|ty, name| {
            self.conforms_where(ctx, ty, name, known)
        })?;
        if holds == Some(true) {
            return Ok(SpecialMemberInfo::Available);
        }
        let message = declaration.linear_type_error_msg(ctx).unwrap_or_else(|| {
            let name = declaration.symbol(ctx).unwrap_or_default();
            ExplicitDestroyObligation::default_message(&name, true)
        });
        Ok(SpecialMemberInfo::Unavailable {
            message,
            archetype: false,
        })
    }

    /// Whether an owned (`var`) argument of type `ty` stays behind its address
    /// once upstream's `LowerArgConventions` has lowered it.
    ///
    /// Upstream's caller passes every owned argument `owned_in_mem`, and
    /// `LowerArgConventions` lowers it to a register only for a
    /// register-passable type whose store size on the target is at most
    /// `MEM_TO_REG_SIZE_LIMIT`. So it does for a memory-only type, and for a
    /// register-passable one over that size, where `lowerPointerType` keeps
    /// the `owned_in_mem` pointer the caller's temporary passes. A collector's
    /// pack is upstream's `VariadicPack`, a register-passable struct of one
    /// `!lit.ref.pack`, so it is passed as its value.
    ///
    /// The size is the native layout's on the one supported target triple. A
    /// register-passable type no layout closes (a type parameter bound by
    /// `RegisterPassable`, before elaboration) is passed as its value until an
    /// instance closes it.
    ///
    /// # Errors
    ///
    /// As [`Self::copy_is_identity`].
    pub fn owned_in_memory(&self, ctx: &Context, ty: TypeHandle) -> Result<bool> {
        self.answer((Rule::OwnedInMemory, ty), || {
            if isa::<RefType>(ctx, ty)
                || isa::<VariadicPackType>(ctx, ty)
                || isa::<RuntimePackType>(ctx, ty)
                || pack_owned(ctx, ty).is_some()
            {
                return Ok(false);
            }
            if !self.register_passable(ctx, ty)? {
                return Ok(true);
            }
            let target = NativeTarget::new(Triple::X86_64UnknownLinuxGnu);
            let layout = LayoutCx {
                target: &target,
                structs: &SpelledFields(&self.module),
            };
            Ok(layout
                .layout_of(ctx, ty)
                .is_ok_and(|layout| layout.size > MEM_TO_REG_SIZE_LIMIT))
        })
    }

    /// Whether `ty` conforms to `trait_name`, or to the `IsTrivially*` predicate
    /// it spells, where `known` holds. `None` where only an instance decides.
    fn conforms_where(
        &self,
        ctx: &Context,
        ty: TypeHandle,
        trait_name: &str,
        known: &Assumptions,
    ) -> Result<Option<bool>> {
        if trait_name == DEINITABLE {
            let destructor = self.destructor_for_type(ctx, ty, known)?;
            return Ok(Some(destructor == SpecialMemberInfo::Available));
        }
        let stated = known.traits_of(ctx, ty);
        if let Some(kind) = trivial_predicate_name(trait_name) {
            if stated.iter().any(|name| name == trait_name) {
                return Ok(Some(true));
            }
            return match kind {
                TrivialLifecycle::Deinitable if !isa::<ParamType>(ctx, ty) => self
                    .drop_runs_no_code(ctx, ty)
                    .map(|trivial| trivial.then_some(true)),
                _ => self.trivial_lifecycle(ctx, ty, kind),
            };
        }
        let holds = |name: &str| self.module.is_or_refines_trait(ctx, name, trait_name);
        if let Some(param) = dyn_cast::<ParamType>(ctx, ty) {
            let bounds = composition(ctx, &param.0).unwrap_or_default();
            return any(bounds.iter().chain(&stated), |name| holds(name))
                .map(|proven| proven.then_some(true));
        }
        let mut element =
            |ty: TypeHandle, name: &str| match self.conforms_where(ctx, ty, name, known) {
                Ok(Some(true)) => Conformance::Proven,
                _ => Conformance::Unknown,
            };
        if let Some(leaf) = leaf_conforms(ctx, ty, trait_name, &mut element) {
            return Ok((leaf == Conformance::Proven).then_some(true));
        }
        let Some((declaration, arguments)) = self.struct_instance(ctx, ty) else {
            return Ok(None);
        };
        let lifecycle = declaration.conformance(ctx, trait_name);
        let declared = declaration.declared_conformances(ctx);
        let rows = lifecycle
            .into_iter()
            .map(|row| (trait_name.to_string(), row));
        any(rows.chain(declared), |(name, conditions)| {
            Ok(holds(&name)?
                && row_holds_at(ctx, (declaration, &arguments), &conditions, &|ty, name| {
                    self.conforms_where(ctx, ty, name, known)
                })? == Some(true))
        })
        .map(|proven| proven.then_some(true))
    }

    /// Why a value known by the traits `bounds` alone cannot be implicitly
    /// destroyed, as upstream's `getMessageIfTraitIsLinear` answers over the
    /// composition `canonicalizeTraitCompositionSymbols` closes.
    ///
    /// The composition is each trait with its ancestors and `AnyType`, ordered
    /// by symbol path: the declaring module's, then the trait's name. `None`
    /// where one of them has a destructor, being or refining `Deinitable`, and
    /// else the message of the first.
    fn linear_message(&self, ctx: &Context, bounds: &[String]) -> Result<Option<String>> {
        let mut pending: Vec<String> = bounds
            .iter()
            .filter(|bound| *bound != TYPE_OF_ALL_TYPES && trivial_predicate_name(bound).is_none())
            .cloned()
            .collect();
        if !pending.is_empty() || bounds.is_empty() {
            pending.push("AnyType".to_string());
        }
        let mut closure: Vec<(Vec<String>, String, String)> = Vec::new();
        while let Some(name) = pending.pop() {
            if closure.iter().any(|(_, seen, _)| *seen == name) {
                continue;
            }
            let declared = self.module.lookup_trait(&name)?;
            let (module, message) = if let Some(declaration) = declared {
                pending.extend(declaration.parents(ctx).unwrap_or_default());
                (
                    declaration.module_path(ctx).unwrap_or_default(),
                    declaration.linear_type_error_msg(ctx),
                )
            } else {
                let parents = compiler_trait_parents(&name);
                pending.extend(parents.iter().map(ToString::to_string));
                (
                    TraitDeclaration::lifecycle_module(&name)
                        .unwrap_or("std")
                        .to_string(),
                    (name != DEINITABLE).then(|| TraitDeclaration::linear_message(&name)),
                )
            };
            let Some(message) = message else {
                return Ok(None);
            };
            let mut path: Vec<String> = module.split('.').map(str::to_string).collect();
            path.push(name.rsplit('$').next().unwrap_or(&name).to_string());
            closure.push((path, name, message));
        }
        Ok(Some(closure.into_iter().min().map_or_else(
            || "type conforms to no traits".to_string(),
            |(_, _, message)| message,
        )))
    }

    /// The one field, at its arguments, a value of the struct type `ty` is held
    /// as below the waist, as upstream's `LowerKGENToLLVM` lowers a
    /// register-passable `!kgen.struct` of one element to that element.
    ///
    /// The template's convention decides it, so each of its instances agrees.
    fn register_field(&self, ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
        let (declaration, _) = self.struct_instance(ctx, ty)?;
        if !declaration.is_register_passable(ctx) {
            return None;
        }
        match self.field_types(ctx, ty)?.as_slice() {
            [(_, field)] => Some(*field),
            _ => None,
        }
    }

    /// The answer the rule and type `asked` have, `decide`d once.
    fn answer(
        &self,
        asked: (Rule, TypeHandle),
        decide: impl FnOnce() -> Result<bool>,
    ) -> Result<bool> {
        if let Some(answer) = self.answers.borrow().get(&asked) {
            return Ok(*answer);
        }
        let answer = decide()?;
        self.answers.borrow_mut().insert(asked, answer);
        Ok(answer)
    }

    /// The declaration the struct type `ty` names, beside its arguments; `None`
    /// for a `SIMD`, whose copies and lanes are the compiler's own rules, and
    /// for any other type.
    fn nominal(&self, ctx: &Context, ty: TypeHandle) -> Option<(StructDeclOp, Vec<PayloadTyArg>)> {
        let applied = declared_struct(ctx, ty)?;
        let declaration = self.module.lookup_struct(&applied.symbol)?;
        Some((declaration, applied.args.clone()))
    }

    /// Whether one of `traits` is or refines one of `required`.
    fn any_refines(&self, ctx: &Context, traits: &[String], required: &[LangItem]) -> Result<bool> {
        for candidate in traits {
            for item in required {
                if self.module.is_or_refines(ctx, candidate, *item)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Whether `declaration` declares `TrivialRegisterPassable` under no
    /// condition, directly or through a refining trait, and so owns no
    /// `__copyinit__` or `__deinit__`, which the trait forbids.
    fn declares_trivial_register_passable(
        &self,
        ctx: &Context,
        declaration: StructDeclOp,
    ) -> Result<bool> {
        if ["__copyinit__", "__deinit__"]
            .iter()
            .any(|member| declaration.member(ctx, member).is_some())
        {
            return Ok(false);
        }
        let traits: Vec<String> = declaration
            .declared_conformances(ctx)
            .into_iter()
            .filter(|(_, conditions)| is_unconditional(ctx, conditions))
            .map(|(trait_name, _)| trait_name)
            .collect();
        self.any_refines(ctx, &traits, &[LangItem::TrivialRegisterPassable])
    }

    /// [`row_holds_at`] of a register-passability row, which a conformance
    /// [`Self::passability_conformance`] decides answers.
    fn passability_row(
        &self,
        ctx: &Context,
        applied: (StructDeclOp, &[PayloadTyArg]),
        conditions: &[ConstraintKey],
    ) -> Result<Option<bool>> {
        row_holds_at(ctx, applied, conditions, &|ty, trait_name| {
            self.passability_conformance(ctx, ty, trait_name)
        })
    }

    /// Whether `ty` conforms to `trait_name` where the trait is one
    /// register-passability decides: `RegisterPassable`,
    /// `TrivialRegisterPassable`, and an `IsTrivially*` predicate; `None` for any
    /// other trait.
    fn passability_conformance(
        &self,
        ctx: &Context,
        ty: TypeHandle,
        trait_name: &str,
    ) -> Result<Option<bool>> {
        match LangItem::of_linked(trait_name) {
            Some(LangItem::RegisterPassable) => self.register_passable(ctx, ty).map(Some),
            Some(LangItem::TrivialRegisterPassable) => self.copy_is_identity(ctx, ty).map(Some),
            _ => trivial_predicate_name(trait_name)
                .map_or(Ok(None), |kind| self.trivial_lifecycle(ctx, ty, kind)),
        }
    }

    /// Whether `ty`'s `kind` lifecycle operation is trivial, as upstream's
    /// `IsTrivially*[T]` answers: yes for a `TrivialRegisterPassable` type, and
    /// for a struct whose row for the predicate holds at its arguments; `None`
    /// where the arguments, or a type parameter, leave it open.
    fn trivial_lifecycle(
        &self,
        ctx: &Context,
        ty: TypeHandle,
        kind: TrivialLifecycle,
    ) -> Result<Option<bool>> {
        if self.copy_is_identity(ctx, ty)? {
            return Ok(Some(true));
        }
        let Some((declaration, arguments)) = self.nominal(ctx, ty) else {
            return Ok(None);
        };
        declaration
            .conformance(ctx, trivial_predicate_spelling(kind))
            .map_or(Ok(Some(false)), |row| {
                self.passability_row(ctx, (declaration, &arguments), &row)
            })
    }

    /// [`Self::drop_runs_no_code`], `visiting` the structs under way: a
    /// recursive struct answers no.
    fn drop_runs_no_code_within(
        &self,
        ctx: &Context,
        ty: TypeHandle,
        visiting: &mut Vec<String>,
    ) -> Result<bool> {
        if has_no_destructor(ctx, ty)
            || captures_nothing(ctx, ty)
            || isa::<kgen::StructType>(ctx, ty)
            || isa::<ArrayType>(ctx, ty)
            || is_parametric_function(ctx, ty)
        {
            return Ok(true);
        }
        let elements = dyn_cast::<RuntimePackType>(ctx, ty).map(|pack| pack.0.clone());
        if let Some(elements) = elements.or_else(|| alternatives(ctx, ty)) {
            return all(elements, |element| {
                self.drop_runs_no_code_within(ctx, element, visiting)
            });
        }
        if let Some(bounds) = parameter_bounds(ctx, ty) {
            return self.any_refines(ctx, &bounds, &[LangItem::TrivialRegisterPassable]);
        }
        let Some((declaration, arguments)) = self.nominal(ctx, ty) else {
            return Ok(false);
        };
        let Some(name) = declaration
            .symbol(ctx)
            .filter(|name| !visiting.contains(name))
        else {
            return Ok(false);
        };
        let row = declaration.conformance(
            ctx,
            trivial_predicate_spelling(TrivialLifecycle::Deinitable),
        );
        if let Some(row) = &row
            && let Some(holds) =
                row_holds_at(ctx, (declaration, &arguments), row, &|_, _| Ok(None))?
        {
            return Ok(holds);
        }
        if declaration.linear_type_error_msg(ctx).is_some() {
            return Ok(false);
        }
        let fieldwise = row.is_some_and(|row| match row.as_slice() {
            [] => false,
            [condition] => !matches!(condition.get(ctx), ConstraintPayload::Bool(_)),
            _ => true,
        });
        if declaration.member(ctx, "__deinit__").is_some() && !fieldwise {
            return Ok(false);
        }
        visiting.push(name);
        let fields = self
            .field_types(ctx, ty)
            .unwrap_or_else(|| declaration.fields(ctx));
        let trivial = all(fields, |(_, field)| {
            self.drop_runs_no_code_within(ctx, field, visiting)
        });
        visiting.pop();
        trivial
    }
}

/// What a type has for a lifecycle member, upstream's `SpecialMemberInfo`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpecialMemberInfo {
    /// The type has it, whether or not it runs any code.
    Available,
    /// The type does not have it.
    Unavailable {
        /// Why not.
        message: String,
        /// Whether the type is a parameter, which a bound could give one.
        archetype: bool,
    },
}

/// Whether `ty` is a compiler-known scalar or KGEN value, whose drop runs no
/// code: a `!kgen.string` is a borrowed descriptor of static text, and a
/// `!kgen.generator` of a value holds nothing.
pub fn has_no_destructor(ctx: &Context, ty: TypeHandle) -> bool {
    vector(ctx, ty).is_some()
        || is_struct(ctx, ty, LangItem::Bool)
        || literal_slot(ctx, ty).is_some()
        || is_scalar_storage(ctx, ty)
        || isa::<NoneType>(ctx, ty)
        || isa::<NeverType>(ctx, ty)
        || isa::<StringType>(ctx, ty)
        || is_value_generator(ctx, ty)
}

/// Whether `ty` is an `index`, an `i1`, or a `ui8`.
pub fn is_machine_scalar(ctx: &Context, ty: TypeHandle) -> bool {
    isa::<IndexType>(ctx, ty)
        || dyn_cast::<IntegerType>(ctx, ty).is_some_and(|integer| {
            matches!(
                (integer.width(), integer.signedness()),
                (1, Signedness::Signless) | (8, Signedness::Unsigned)
            )
        })
}

/// Whether `ty` is a compiler-known type upstream declares
/// `TrivialRegisterPassable`, whose copy is a bit copy. A `StringLiteral` is a
/// declared struct, judged by its declared conformance.
pub fn is_trivially_register_passable_leaf(ctx: &Context, ty: TypeHandle) -> bool {
    is_scalar_storage(ctx, ty)
        || isa::<NoneType>(ctx, ty)
        || is_address(ctx, ty)
        || vector(ctx, ty).is_some()
        || is_numeric_literal(ctx, ty)
}

/// Whether `Copyable.copy` on a value of `ty` has no callee, as a compiler's own
/// value (a pointer, a tuple, a pack, a variant) copies by its read.
///
/// A struct, a `SIMD` and a literal included, a type parameter, a reference, and
/// a function value resolve their `copy` through a declaration or a trait's
/// dispatch.
pub fn builtin_copy_is_value_read(ctx: &Context, ty: TypeHandle) -> bool {
    let is_nominal = isa::<StructType>(ctx, ty) && !holds_reference(ctx, ty);
    !(is_nominal || isa::<ParamType>(ctx, ty) || isa::<RefType>(ctx, ty) || is_function(ctx, ty))
}

/// Whether `ty` is a `StringLiteral` of a string, known or not.
pub fn is_string_literal(ctx: &Context, ty: TypeHandle) -> bool {
    matches!(literal_slot(ctx, ty), Some((LiteralKind::String, _)))
}

/// A rule of [`TypeDeclInfo`] whose answers it keeps.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Rule {
    CopyIsIdentity,
    FlattenedSingleton,
    RegisterPassable,
    DropRunsNoCode,
    CopyRunsNoCode,
    ImplicitlyCopyable,
    OwnedInMemory,
}

/// The fields of a struct as its declaration spells them, at no arguments: a
/// generic struct's are symbolic, so a type over one has no layout until its
/// instance is declared, which the call and the template it names agree on.
struct SpelledFields<'m>(&'m KgenModule);

impl DeclaredFields for SpelledFields<'_> {
    fn declared_fields(
        &self,
        ctx: &Context,
        ty: TypeHandle,
    ) -> std::result::Result<Option<Cow<'_, [TypeHandle]>>, LayoutError> {
        let declaration = dyn_cast::<StructType>(ctx, ty)
            .and_then(|applied| self.0.lookup_struct(&applied.symbol));
        Ok(declaration.map(|declaration| {
            let fields = declaration.fields(ctx);
            fields.into_iter().map(|(_, field)| field).collect()
        }))
    }
}

/// Leaves open the `mut=` argument of each origin of the struct applications in
/// a type, but a pointer's, which the reference it holds decides.
///
/// It goes through a type's elements, referents, and type arguments, and into no
/// parameter, function, or list.
struct OpenMutabilities<'m>(&'m KgenModule);

impl ParameterReplacer for OpenMutabilities<'_> {
    fn try_replace_param(
        &self,
        _walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        Ok(Some(key))
    }

    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        let Some(applied) = dyn_cast::<StructType>(ctx, ty) else {
            let is_walked = isa::<RefType>(ctx, ty)
                || isa::<kgen::StructType>(ctx, ty)
                || isa::<RuntimePackType>(ctx, ty)
                || isa::<VariantType>(ctx, ty);
            return Ok((!is_walked).then_some(ty));
        };
        let mut arguments = applied
            .args
            .iter()
            .map(|argument| match argument {
                PayloadTyArg::Ty(held) => walk.ty(*held).map(PayloadTyArg::Ty),
                other => Ok(other.clone()),
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let generator = (!holds_reference(ctx, ty))
            .then(|| self.0.lookup_struct(&applied.symbol)?.generator(ctx))
            .flatten();
        if let Some(generator) = generator {
            open_mutabilities(ctx, &DeclaredParams::new(ctx, &generator), &mut arguments);
        }
        Ok(Some(application(ctx, &applied.symbol, arguments)))
    }
}

/// The store size, in bytes, up to which upstream's `LowerArgConventions`
/// passes an owned argument in a register: its `mem-to-reg-size-limit`
/// option (`maxInlineSize`).
const MEM_TO_REG_SIZE_LIMIT: u64 = 256;

/// The trait of a type with a destructor.
const DEINITABLE: &str = "Deinitable";

/// The trait of a type a read may copy.
const IMPLICITLY_COPYABLE: &str = "ImplicitlyCopyable";

/// The traits a register-passable struct declares one of.
const REGISTER_PASSABLE: [LangItem; 2] = [
    LangItem::RegisterPassable,
    LangItem::TrivialRegisterPassable,
];

/// Whether `holds` answers yes for each of `items`, asked until one does not.
fn all<T>(
    items: impl IntoIterator<Item = T>,
    mut holds: impl FnMut(T) -> Result<bool>,
) -> Result<bool> {
    for item in items {
        if !holds(item)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether `holds` answers yes for one of `items`, asked until one does.
fn any<T>(
    items: impl IntoIterator<Item = T>,
    mut holds: impl FnMut(T) -> Result<bool>,
) -> Result<bool> {
    for item in items {
        if holds(item)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The traits bounding the type parameter `param`, upstream's `!lit.trait` of
/// its parameter.
///
/// An element of a pack is bounded as the pack is, and one of any other list,
/// such as a struct's reflected field types, by nothing. `None` for a parameter
/// this asks nothing of: a callable's, one whose bound is a parameter itself, a
/// trait's `Self`, and an associated type.
fn composition(ctx: &Context, param: &ParamTypeBody) -> Option<Vec<String>> {
    match param {
        ParamTypeBody::Binder {
            bounds,
            callable_bound: None,
            trait_param: None,
            ..
        } => Some(bounds.clone()),
        ParamTypeBody::Expr(key) => {
            if let Some(TraitType(traits)) = dyn_cast::<TraitType>(ctx, key.ty(ctx)).as_deref() {
                return Some(traits.clone());
            }
            let is_element = key
                .dyn_cast::<ParamListGetAttr>(ctx)
                .is_some_and(|element| read_binder(ctx, element.param_list).is_none());
            (is_element || reflection_of(ctx, *key).is_some()).then(Vec::new)
        }
        ParamTypeBody::Binder { .. } | ParamTypeBody::SelfType | ParamTypeBody::Assoc { .. } => {
            None
        }
    }
}

/// The types of the pack the arguments `rest` begin with, which the value of its
/// `TypeList` ends. `None` where a parameter gives them.
fn pack_types(ctx: &Context, rest: &[PayloadTyArg]) -> Option<Vec<TypeHandle>> {
    match rest.first() {
        Some(PayloadTyArg::Val(list)) => known_types(ctx, *list, None),
        _ => Some(
            rest.iter()
                .map_while(|argument| match argument {
                    PayloadTyArg::Ty(ty) => Some(*ty),
                    PayloadTyArg::Val(_) | PayloadTyArg::Origin(_) => None,
                })
                .collect(),
        ),
    }
}

/// Leave open each origin's `mut=` argument among `arguments`, an application
/// spelled over every parameter `declared` holds or, elaborated, over all but
/// its origins.
fn open_mutabilities(ctx: &Context, declared: &DeclaredParams<'_>, arguments: &mut [PayloadTyArg]) {
    let params = declared.params();
    let spells_origins = arguments.len() == params.len();
    let spelled: Vec<_> = params
        .iter()
        .filter(|param| spells_origins || !param.is_origin())
        .collect();
    if spelled.len() != arguments.len() {
        return;
    }
    for (param, argument) in spelled.into_iter().zip(arguments) {
        if param.is_mutability {
            *argument = param.deferred(ctx);
        }
    }
}

/// The elements of a `!kgen.struct` or of a runtime pack.
pub fn literal_elements(ctx: &Context, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
    let elements = dyn_cast::<kgen::StructType>(ctx, ty).map(|held| held.0.clone());
    elements.or_else(|| Some(dyn_cast::<RuntimePackType>(ctx, ty)?.0.clone()))
}

/// The alternatives of a `!kgen.variant`.
fn alternatives(ctx: &Context, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
    Some(dyn_cast::<VariantType>(ctx, ty)?.0.clone())
}

/// The traits bounding `ty`, when it is a type parameter.
pub fn parameter_bounds(ctx: &Context, ty: TypeHandle) -> Option<Vec<String>> {
    match &dyn_cast::<ParamType>(ctx, ty)?.0 {
        ParamTypeBody::Binder { bounds, .. } => Some(bounds.clone()),
        _ => None,
    }
}

/// Whether `ty` is a scalar of a type the machine has, or a `!kgen.simd`.
fn is_scalar_storage(ctx: &Context, ty: TypeHandle) -> bool {
    is_machine_scalar(ctx, ty) || isa::<DTypeType>(ctx, ty) || isa::<SimdType>(ctx, ty)
}

/// Whether `ty` is an address: a pointer, a reference, or a pack of them.
fn is_address(ctx: &Context, ty: TypeHandle) -> bool {
    isa::<PointerType>(ctx, ty)
        || isa::<RefType>(ctx, ty)
        || isa::<RefPackType>(ctx, ty)
        || pointer_struct(ctx, ty).is_some()
}

/// Whether `ty` is an address, or a function value that captures nothing.
fn captures_nothing(ctx: &Context, ty: TypeHandle) -> bool {
    is_address(ctx, ty)
        || dyn_cast::<FuncType>(ctx, ty).is_some_and(|func| {
            !matches!(
                func.metadata.origins.environment,
                PayloadEnvironment::Capturing(_)
            )
        })
}

/// Whether `ty` is a generator whose body is no function.
fn is_value_generator(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<GeneratorType>(ctx, ty)
        .is_some_and(|generator| !isa::<FuncType>(ctx, generator.body))
}

/// Whether `ty` is a generic function's type, of which no runtime value is: one
/// that declares more than origins.
pub fn is_parametric_function(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<GeneratorType>(ctx, ty).is_some_and(|generator| {
        isa::<FuncType>(ctx, generator.body)
            && !generator
                .decls
                .iter()
                .all(|decl| matches!(decl, DeclExtra::Origin { .. }))
    })
}

/// The symbol of the instance `ty` has a declaration of its own under: a closed
/// `SIMD`'s, or that of a `StringLiteral` of known text.
pub(crate) fn instance_symbol(ctx: &Context, ty: TypeHandle) -> Option<String> {
    let closed = vector(ctx, ty).is_some_and(|vector| known(ctx, &vector).is_some())
        || matches!(literal_slot(ctx, ty), Some((LiteralKind::String, text))
            if text.is_constant(ctx));
    closed.then(|| member_table_name(ctx, ty)).flatten()
}

/// Whether the one condition of `conditions` always holds.
fn is_unconditional(ctx: &Context, conditions: &[ConstraintKey]) -> bool {
    matches!(conditions, [condition] if *condition.get(ctx) == ConstraintPayload::Bool(true))
}

/// Whether a type conforms to a trait, where the asker decides it.
type Conforms<'a> = dyn Fn(TypeHandle, &str) -> Result<Option<bool>> + 'a;

/// Whether a conformance row's `conditions` hold where its struct's
/// `declaration` is applied to `arguments`.
///
/// Any condition holding proves it, and none means no instance conforms. A
/// conformance of a type is what `conforms` answers for it. `None` where a
/// condition asks what these arguments leave open or what only the elaborator
/// decides (a conformance `conforms` leaves open, a field's facet).
fn row_holds_at(
    ctx: &Context,
    (declaration, arguments): (StructDeclOp, &[PayloadTyArg]),
    conditions: &[ConstraintKey],
    conforms: &Conforms<'_>,
) -> Result<Option<bool>> {
    let judge = Judge::new(ctx, (declaration, arguments), conforms);
    let mut verdict = Some(false);
    for condition in conditions {
        match judge.holds(*condition)? {
            Some(true) => return Ok(Some(true)),
            Some(false) => {}
            None => verdict = None,
        }
    }
    Ok(verdict)
}

/// The verdict of a conformance row's conditions at one struct application: what
/// it binds the struct's parameters to, and the conformances `conforms` decides.
struct Judge<'a> {
    ctx: &'a Context,
    evaluator: ParameterEvaluator<'a>,
    bound: HMap<(String, u64), Bound>,
    conforms: &'a Conforms<'a>,
}

/// What one application gives a parameter of its struct.
enum Bound {
    Type(TypeHandle),
    Value(ParamKey),
    /// The types of a pack, spelled one by one from its position on.
    Pack(Vec<TypeHandle>),
}

impl<'a> Judge<'a> {
    fn new(
        ctx: &'a Context,
        (declaration, arguments): (StructDeclOp, &[PayloadTyArg]),
        conforms: &'a Conforms<'a>,
    ) -> Self {
        let mut judge = Self {
            ctx,
            evaluator: ParameterEvaluator::new(),
            bound: HMap::default(),
            conforms,
        };
        let Some(generator) = declaration.generator(ctx) else {
            return judge;
        };
        let declared = DeclaredParams::new(ctx, &generator);
        let arguments = declared.view(arguments);
        for (position, param) in declared.arguments_params().enumerate() {
            let bound = if param.is_type_pack() {
                arguments
                    .get(position..)
                    .and_then(|rest| pack_types(ctx, rest))
                    .map(Bound::Pack)
            } else if param.is_variadic() {
                None
            } else {
                match (param.decl, arguments.get(position)) {
                    (DeclExtra::Type { .. }, Some(PayloadTyArg::Ty(ty))) => Some(Bound::Type(*ty)),
                    (DeclExtra::Value { .. }, Some(PayloadTyArg::Val(key)))
                        if !key.isa::<UninitMemAttr>(ctx) =>
                    {
                        Some(Bound::Value(*key))
                    }
                    _ => None,
                }
            };
            let Some(bound) = bound else { continue };
            if let Some(argument) = arguments.get(position)
                && !matches!(bound, Bound::Pack(_))
            {
                param.bind_open(ctx, argument, &mut judge.evaluator);
            }
            let (owner, slot) = param.id();
            judge.bound.insert((owner.to_string(), slot), bound);
        }
        judge
    }

    /// [`row_holds_at`] of one condition.
    fn holds(&self, condition: ConstraintKey) -> Result<Option<bool>> {
        Ok(match condition.get(self.ctx) {
            ConstraintPayload::Conforms {
                operand,
                trait_name,
            } => match operand {
                PayloadOperand::Param(_) | PayloadOperand::Type(_) => {
                    let Some(ty) = self.operand_type(operand) else {
                        return Ok(None);
                    };
                    (self.conforms)(ty, trait_name)?
                }
                PayloadOperand::Values(list) => {
                    let [PayloadOperand::Param(pack)] = list.as_slice() else {
                        return Ok(None);
                    };
                    let Some(Bound::Pack(elements)) = self.bound(pack) else {
                        return Ok(None);
                    };
                    for element in elements {
                        let holds = (self.conforms)(*element, trait_name)?;
                        if holds != Some(true) {
                            return Ok(holds);
                        }
                    }
                    Some(true)
                }
                PayloadOperand::Value(_)
                | PayloadOperand::PackLength(_)
                | PayloadOperand::Expr(_) => None,
            },
            ConstraintPayload::Trivial { lifecycle, operand } => {
                let Some(ty) = self.operand_type(operand) else {
                    return Ok(None);
                };
                (self.conforms)(ty, trivial_predicate_spelling(*lifecycle))?
            }
            ConstraintPayload::WithMessage { condition, .. }
            | ConstraintPayload::Located {
                clause: condition, ..
            } => self.holds(*condition)?,
            ConstraintPayload::Bool(value) => Some(*value),
            ConstraintPayload::Not(inner) => self.holds(*inner)?.map(|value| !value),
            ConstraintPayload::And(left, right) => {
                match (self.holds(*left)?, self.holds(*right)?) {
                    (Some(false), _) | (_, Some(false)) => Some(false),
                    (Some(true), Some(true)) => Some(true),
                    _ => None,
                }
            }
            ConstraintPayload::Or(left, right) => match (self.holds(*left)?, self.holds(*right)?) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            },
            ConstraintPayload::Eq(left, right) => self.equal(left, right),
            ConstraintPayload::Ne(left, right) => self.equal(left, right).map(|equal| !equal),
            ConstraintPayload::PackPredicate { .. }
            | ConstraintPayload::PackContains { .. }
            | ConstraintPayload::Lt(..)
            | ConstraintPayload::Le(..)
            | ConstraintPayload::Gt(..)
            | ConstraintPayload::Ge(..) => None,
        })
    }

    /// Whether two operands are one constant, integers compared by value; `None`
    /// while either is open.
    fn equal(&self, left: &PayloadOperand, right: &PayloadOperand) -> Option<bool> {
        let (left, right) = (self.constant(left)?, self.constant(right)?);
        let ctx = self.ctx;
        Some(match (left.as_integer(ctx), right.as_integer(ctx)) {
            (Some(left), Some(right)) => left == right,
            _ => same_value(ctx, left, right),
        })
    }

    /// The constant `operand` is at the application's arguments.
    fn constant(&self, operand: &PayloadOperand) -> Option<ParamKey> {
        let ctx = self.ctx;
        let key = match operand {
            PayloadOperand::Value(value) => return Some(*value),
            PayloadOperand::Expr(key) => *key,
            PayloadOperand::Param(binder) => match self.bound(binder)? {
                Bound::Type(ty) => type_shape(ctx, *ty, TypeType::get(ctx).into()),
                Bound::Value(key) => *key,
                Bound::Pack(_) => return None,
            },
            PayloadOperand::Type(_) | PayloadOperand::PackLength(_) | PayloadOperand::Values(_) => {
                return None;
            }
        };
        let key = folded(ctx, self.evaluator.rebound_param(ctx, key).ok()?).ok()?;
        Some(key).filter(|key| key.is_constant(ctx))
    }

    /// The type `operand` names: a parameter's is the one it is bound to, and
    /// any other as the row spells it.
    fn operand_type(&self, operand: &PayloadOperand) -> Option<TypeHandle> {
        match operand {
            PayloadOperand::Type(ty) => Some(*ty),
            PayloadOperand::Param(binder) => match self.bound(binder)? {
                Bound::Type(ty) => Some(*ty),
                Bound::Value(_) | Bound::Pack(_) => None,
            },
            PayloadOperand::Value(_)
            | PayloadOperand::PackLength(_)
            | PayloadOperand::Values(_)
            | PayloadOperand::Expr(_) => None,
        }
    }

    fn bound(&self, binder: &PayloadBinder) -> Option<&Bound> {
        self.bound.get(&(binder.owner.clone(), binder.slot))
    }
}

#[cfg(test)]
mod tests;
