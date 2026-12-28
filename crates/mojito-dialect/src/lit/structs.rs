//! Upstream LIT's struct declaration (`LITOps.td`): `lit.struct_decl`, its
//! `lit.struct_field`s, and its `lit.alias_decl`s, with the struct declaration
//! mapped onto them.
//!
//! A declaration crosses as upstream's slots wherever one holds it:
//!
//! - `sym_name` (legalized) and the `mojito_symbol` string, as a
//!   generator's.
//! - `params`, its parameter declarations as the input list of a
//!   `!kgen.generator` over `kgen.none`, as a function declaration's region
//!   binders cross.
//! - `canonicalTrait`, the `!lit.trait` of its declared conformances, in
//!   declaration order.
//! - `convention`, `register_passable` or `memory_only`
//!   ([`TypeConventionAttr`]); the declaration keeps no trivial
//!   register-passability.
//! - `transparentWrapper`, a unit attribute present exactly when set.
//! - `linearTypeErrorMsg`, the explicit-destroy message, present exactly
//!   when the struct has the obligation.
//! - The body: a `lit.struct_field` per field, in order; a
//!   `lit.alias_decl` per associated type (its value a type) and then per
//!   associated value (its value a `kgen.param_expr`), each sorted by
//!   member; and a `kgen.conformance` per synthesized answer, in its
//!   order, holding its trait's witness table, then one per remaining
//!   witness table ([`crate::kgen::conformance`]).
//!
//! What has no upstream slot is the `mojito.struct_decl` gap
//! ([`StructDeclAttr`]). Import refuses, by name, a declaration that
//! answers a trait twice, whose witness tables are not sorted strictly by
//! trait, or that synthesizes an answer for a trait whose witness table is
//! empty, since the body tells none of them apart.

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::{StringAttr, TypeAttr, UnitAttr};
use pliron::builtin::op_interfaces::{
    IsolatedFromAboveInterface, NOpdsInterface, NRegionsInterface, NResultsInterface,
    NoTerminatorInterface, OneRegionInterface, SingleBlockRegionInterface, SymbolOpInterface,
    SymbolTableInterface,
};
use pliron::builtin::ops::ModuleOp;
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, format, pliron_attr, pliron_op,
};
use pliron::identifier::Legaliser;
use pliron::irbuild::cloning::{IrMapping, clone_operation};
use pliron::irbuild::listener::DummyListener;
use pliron::irbuild::rewriter::IRRewriter;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;
use pliron::{input_err_noloc, verify_err};

use crate::declaration::{
    AssociatedParameter, ParameterizedAssociatedType, ParameterizedAssociatedValue,
    StructDeclaration, Witness, spells_function_type,
};

use super::types::{StructType, TraitType};
use crate::hlcf::ops::ATTR_KEY_PARAM_DECL;
use crate::kgen::conformance::{ATTR_KEY_VALUE, ConformanceOp, WitnessOp, parent_is, string};
use crate::kgen::declared_params::{DeclaredParams, holds_place, reads};
use crate::kgen::declared_signature::verify_declared_parameters;
use crate::kgen::func::import_generator;
use crate::kgen::param::{
    ParamAttr, ParamDeclAttr, ParamKey, PayloadBinder, PayloadField, import_param,
};
use crate::kgen::parameter_evaluation_context::Evaluation;
use crate::kgen::parameter_evaluator::ParameterEvaluator;
use crate::kgen::pog::{ConstraintKey, ConstraintPayload, import_constraint};
use crate::kgen::types::{GeneratorType, NoneType, TypeType};
use crate::mojito::{
    ATTR_KEY_MOJITO_STRUCT_DECL, ATTR_KEY_MOJITO_SYMBOL, Conditions, ConditionsAttr,
    PayloadAssociatedParameter, PayloadAssociatedType, PayloadAssociatedValue, PayloadDestructor,
    PayloadMember, PayloadObligatedField, PayloadProvidedDefault, StructDeclAttr,
};
use crate::types::{PayloadTyArg, dyn_cast, import_type, isa};
use mojito_types::types::{GenericConstraint, Ty};

pliron::dict_key!(
    /// The key of a `lit.struct_decl`'s or a `lit.trait_decl`'s parameter
    /// declarations.
    ATTR_KEY_PARAMS,
    "params"
);
pliron::dict_key!(
    /// The key of a `lit.struct_decl`'s declared conformances.
    ATTR_KEY_CANONICAL_TRAIT,
    "canonicalTrait"
);
pliron::dict_key!(
    /// The key of a `lit.struct_decl`'s [`TypeConventionAttr`].
    ATTR_KEY_CONVENTION,
    "convention"
);
pliron::dict_key!(
    /// The key of a `lit.struct_decl`'s transparent-wrapper unit.
    ATTR_KEY_TRANSPARENT_WRAPPER,
    "transparentWrapper"
);
pliron::dict_key!(
    /// The key of a `lit.struct_decl`'s explicit-destroy message.
    ATTR_KEY_LINEAR_TYPE_ERROR_MSG,
    "linearTypeErrorMsg"
);
pliron::dict_key!(
    /// The key of a `lit.struct_field`'s name, a string.
    ATTR_KEY_NAME,
    "name"
);
pliron::dict_key!(
    /// The key of a `lit.struct_field`'s type.
    ATTR_KEY_TYPE,
    "type"
);

/// `lit.struct_decl`: a struct declaration, its body its fields, its
/// associated members, and its conformance tables.
#[pliron_op(
    name = "lit.struct_decl",
    format,
    interfaces = [
        OneRegionInterface,
        SingleBlockRegionInterface,
        NoTerminatorInterface,
        SymbolOpInterface,
        SymbolTableInterface,
        IsolatedFromAboveInterface,
        NOpdsInterface<0>,
        NResultsInterface<0>
    ],
)]
pub struct StructDeclOp;

impl StructDeclOp {
    /// The symbol the declaration carries.
    pub fn symbol(&self, ctx: &Context) -> Option<String> {
        string(ctx, self.get_operation(), &ATTR_KEY_MOJITO_SYMBOL)
    }

    /// The body's one block.
    pub fn body(&self, ctx: &Context) -> Ptr<BasicBlock> {
        self.get_body(ctx, 0)
    }

    /// The symbol of the lifecycle member `member` (`__deinit__`,
    /// `__copyinit__`, `__moveinit__`) the struct owns, from its member
    /// table.
    pub fn member(&self, ctx: &Context, member: &str) -> Option<String> {
        self.members(ctx)
            .into_iter()
            .find_map(|(name, symbol)| (name == member).then_some(symbol))
    }

    /// Each lifecycle member the struct owns ([`Self::member`]), beside its
    /// symbol.
    pub fn members(&self, ctx: &Context) -> Vec<(String, String)> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<StructDeclAttr>(&ATTR_KEY_MOJITO_STRUCT_DECL)
            .map_or_default(|extra| {
                extra
                    .members
                    .iter()
                    .map(|entry| (entry.member.clone(), entry.symbol.clone()))
                    .collect()
            })
    }

    /// The member witnessing the requirement whose dispatch symbol is
    /// `requirement` (`__trait_dispatch.__len__$ov$SelfRead`).
    ///
    /// `None` when no conformance's table records it. Every table that
    /// records the requirement names the same member, the dispatch symbol
    /// spelling its signature.
    pub fn witness(&self, ctx: &Context, requirement: &str) -> Option<String> {
        self.conformances(ctx).into_iter().find_map(|conformance| {
            conformance
                .witnesses(ctx)
                .into_iter()
                .filter_map(|witness| witness.entry(ctx))
                .find_map(|(recorded, member)| (recorded == requirement).then_some(member))
        })
    }

    /// The `__call__` witnessing the struct's `def(...)` conformance, the
    /// one requirement of that function-type trait; `None` for a struct
    /// declaring none.
    ///
    /// A call through a `def(...)` bound names the requirement under the
    /// bound's own spelling of its signature, which a generic struct's
    /// conformance spells over its parameters, so the conformance is found
    /// by its trait, of which a struct declares at most one.
    pub fn callable_witness(&self, ctx: &Context) -> Option<String> {
        self.conformances(ctx)
            .into_iter()
            .filter(|conformance| {
                conformance
                    .trait_name(ctx)
                    .is_some_and(|name| spells_function_type(&name))
            })
            .find_map(|conformance| conformance.witnesses(ctx).first()?.entry(ctx))
            .map(|(_, member)| member)
    }

    /// The type the associated type `name` of the struct at `arguments`
    /// names, applied to `args` (`IteratorType[o]` of `List[Int]` is
    /// `_ListIter[Int, o]`), as upstream reads an alias of a type value's
    /// declaration at the type's own arguments.
    ///
    /// `None` when `arguments` name no instance (none for a struct declaring
    /// parameters, or no origin for one declaring origins), or the struct does
    /// not declare the member closed at them: an argument only the elaborator
    /// binds (a pack, a function, a deferred value, an omitted default). An
    /// origin's `mut=` parameter an application leaves open stays its own
    /// reference in what reads it.
    ///
    /// What the declaration names is evaluated in `context`, as upstream's
    /// `withEvaluator` sets the context that asked.
    pub fn associated_type(
        &self,
        ctx: &Context,
        arguments: &[PayloadTyArg],
        name: &str,
        args: &[PayloadTyArg],
        context: Evaluation<'_>,
    ) -> Option<TypeHandle> {
        let generator = self.generator(ctx)?;
        let mut evaluator = DeclaredParams::new(ctx, &generator).instance(ctx, arguments)?;
        evaluator.set_evaluation_context(context);
        let (params, template) = self.associated_member(ctx, name, args.len())?;
        for (param, argument) in params.iter().zip(args) {
            bind_member(ctx, param, argument, &mut evaluator)?;
        }
        evaluator.rebound_type(ctx, template).ok()
    }

    /// The associated type `name` taking `arity` arguments, as the struct
    /// declares it over its own parameters, beside the parameters of its own.
    /// `None` when the struct declares none.
    pub fn associated_member(
        &self,
        ctx: &Context,
        name: &str,
        arity: usize,
    ) -> Option<(Vec<PayloadAssociatedParameter>, TypeHandle)> {
        if arity == 0
            && let Some(alias) = self.alias_type(ctx, name)
        {
            return Some((Vec::new(), alias));
        }
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<StructDeclAttr>(&ATTR_KEY_MOJITO_STRUCT_DECL)?
            .parameterized_associated_types
            .iter()
            .find(|member| member.name == name)
            .filter(|member| member.params.len() == arity)
            .map(|member| (member.params.clone(), member.template))
    }

    /// The value of the compile-time member `name`, one taking no arguments,
    /// as the struct declares it over its own parameters.
    pub fn associated_value(&self, ctx: &Context, name: &str) -> Option<ParamKey> {
        self.aliases(ctx)
            .into_iter()
            .find_map(|alias| {
                let named = alias.param_decl(ctx)?.binder.name == name;
                named.then(|| alias.param_value(ctx)).flatten()
            })
            .map(|value| value.0)
    }

    /// The compile-time value member `name` with parameters of its own.
    pub fn parameterized_value(&self, ctx: &Context, name: &str) -> Option<PayloadAssociatedValue> {
        let (_, values) = self.parameterized_members(ctx);
        values.into_iter().find(|member| member.name == name)
    }

    /// Each field's name and type, in declaration order.
    pub fn fields(&self, ctx: &Context) -> Vec<(String, TypeHandle)> {
        self.body(ctx)
            .deref(ctx)
            .iter(ctx)
            .filter_map(|op| Operation::get_op::<StructFieldOp>(op, ctx))
            .filter_map(|field| field.field(ctx))
            .collect()
    }

    /// The struct's compile-time members with no parameter of their own, in
    /// order.
    pub fn aliases(&self, ctx: &Context) -> Vec<AliasDeclOp> {
        self.body(ctx)
            .deref(ctx)
            .iter(ctx)
            .filter_map(|op| Operation::get_op::<AliasDeclOp>(op, ctx))
            .collect()
    }

    /// The struct's compile-time members with parameters of their own: its
    /// types, and its values.
    pub fn parameterized_members(
        &self,
        ctx: &Context,
    ) -> (Vec<PayloadAssociatedType>, Vec<PayloadAssociatedValue>) {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<StructDeclAttr>(&ATTR_KEY_MOJITO_STRUCT_DECL)
            .map_or_default(|extra| {
                (
                    extra.parameterized_associated_types.clone(),
                    extra.parameterized_associated_values.clone(),
                )
            })
    }

    /// Each trait the struct declares it conforms to beside the conditions it
    /// does so under, any of which suffices.
    pub fn declared_conformances(&self, ctx: &Context) -> Vec<(String, Vec<ConstraintKey>)> {
        let traits = type_attr(ctx, self.get_operation(), &ATTR_KEY_CANONICAL_TRAIT)
            .and_then(|handle| dyn_cast::<TraitType>(ctx, handle))
            .map_or_default(|traits| traits.0.clone());
        let operation = self.get_operation().deref(ctx);
        let conditions = operation
            .attributes
            .get::<StructDeclAttr>(&ATTR_KEY_MOJITO_STRUCT_DECL)
            .map_or_default(|extra| extra.declared.clone());
        traits
            .into_iter()
            .zip(conditions)
            .map(|(name, row)| (name, row.conditions))
            .collect()
    }

    /// The struct's conformance tables, in order.
    pub fn conformances(&self, ctx: &Context) -> Vec<ConformanceOp> {
        self.body(ctx)
            .deref(ctx)
            .iter(ctx)
            .filter_map(|op| Operation::get_op::<ConformanceOp>(op, ctx))
            .collect()
    }

    /// The conditions under which the struct conforms to `trait_name`, any of
    /// which suffices, where the declaration pass synthesized an answer.
    pub fn conformance(&self, ctx: &Context, trait_name: &str) -> Option<Vec<ConstraintKey>> {
        self.conformances(ctx)
            .into_iter()
            .filter(|table| table.trait_name(ctx).as_deref() == Some(trait_name))
            .find_map(|table| table.conditions(ctx))
            .map(|ConditionsAttr(conditions)| conditions)
    }

    /// Whether the struct carries `@__transparent_wrapper`, which `LowerLIT`
    /// replaces by its one field.
    pub fn is_transparent_wrapper(&self, ctx: &Context) -> bool {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<UnitAttr>(&ATTR_KEY_TRANSPARENT_WRAPPER)
            .is_some()
    }

    /// The message of a struct whose values must be destroyed explicitly.
    pub fn linear_type_error_msg(&self, ctx: &Context) -> Option<String> {
        string(ctx, self.get_operation(), &ATTR_KEY_LINEAR_TYPE_ERROR_MSG)
    }

    /// The `!kgen.generator` whose input list is the struct's parameters.
    pub fn generator(&self, ctx: &Context) -> Option<GeneratorType> {
        Some(dyn_cast::<GeneratorType>(ctx, self.params(ctx)?)?.clone())
    }

    /// [`Self::generator`]'s handle.
    pub fn params(&self, ctx: &Context) -> Option<TypeHandle> {
        type_attr(ctx, self.get_operation(), &ATTR_KEY_PARAMS)
    }

    /// The struct applied to its own parameters, upstream's `Self`.
    pub fn self_type(&self, ctx: &Context) -> Option<TypeHandle> {
        let generator = self.generator(ctx)?;
        let arguments = DeclaredParams::new(ctx, &generator).own_arguments(ctx);
        Some(StructType::get(ctx, self.symbol(ctx)?, arguments).into())
    }

    /// The name of the module that declares the struct, which reflection
    /// spells its type by.
    pub fn module_path(&self, ctx: &Context) -> Option<String> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<StructDeclAttr>(&ATTR_KEY_MOJITO_STRUCT_DECL)
            .map(|extra| extra.module.clone())
    }

    /// Whether the struct's `convention` is `register_passable`.
    pub fn is_register_passable(&self, ctx: &Context) -> bool {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<TypeConventionAttr>(&ATTR_KEY_CONVENTION)
            .is_some_and(|convention| convention.0 == TypeConvention::RegisterPassable)
    }

    /// The instance `name` of this declaration, its fields of the closed types
    /// `fields`, as upstream's elaborator makes a `StructInstanceOp` of a
    /// `StructGeneratorOp` and clones its body (`Elaborator.cpp:1979`).
    ///
    /// The clone declares no parameter, no associated member, no witness, and an
    /// empty member table. `holds` decides each conformance's conditions, any of
    /// which suffices: one it decides holds under a true condition or under none,
    /// and a synthesized answer it does not decide is left out. A declared trait
    /// it does not decide is left out too.
    ///
    /// The op is unlinked, and keeps this one's `sym_name`, which whoever places
    /// it legalizes ([`SymbolOpInterface::set_symbol_name`]).
    ///
    /// # Errors
    ///
    /// A declaration that does not carry its slots, which its verifier refuses.
    pub fn instantiate(
        self,
        ctx: &mut Context,
        name: &str,
        fields: &[TypeHandle],
        holds: &dyn Fn(&Context, &[ConstraintKey]) -> Option<bool>,
    ) -> Result<Self> {
        let decided = |ctx: &Context, conditions: &[ConstraintKey]| {
            let held = holds(ctx, conditions)?;
            Some(
                held.then(|| Uniqued::new(ctx, ConstraintPayload::Bool(true)))
                    .into_iter()
                    .collect::<Vec<_>>(),
            )
        };
        let (traits, declared): (Vec<String>, Vec<Conditions>) = self
            .declared_conformances(ctx)
            .into_iter()
            .filter_map(|(trait_name, conditions)| {
                let conditions = decided(ctx, &conditions)?;
                Some((trait_name, Conditions { conditions }))
            })
            .unzip();
        let params = import_generator(ctx, &[], NoneType::get(ctx).into())?;
        let canonical = TraitType::get(ctx, traits).into();
        let extra = StructDeclAttr {
            declared,
            members: Vec::new(),
            parameterized_associated_types: Vec::new(),
            parameterized_associated_values: Vec::new(),
            ..struct_decl(&self.get_operation().deref(ctx), name)?.clone()
        };
        let instance = Self::from_operation(clone_operation(
            self.get_operation(),
            ctx,
            &mut IRRewriter::<DummyListener>::default(),
            &mut IrMapping::new(),
        ));
        {
            let attributes = &mut instance.get_operation().deref_mut(ctx).attributes;
            let symbol = StringAttr::new(name.to_string());
            attributes.set(ATTR_KEY_MOJITO_SYMBOL.clone(), symbol);
            attributes.set(ATTR_KEY_PARAMS.clone(), TypeAttr::new(params));
            attributes.set(ATTR_KEY_CANONICAL_TRAIT.clone(), TypeAttr::new(canonical));
            attributes.set(ATTR_KEY_MOJITO_STRUCT_DECL.clone(), extra);
        }
        let mut fields = fields.iter();
        let body: Vec<Ptr<Operation>> = instance.body(ctx).deref(ctx).iter(ctx).collect();
        for inner in body {
            if let Some(conformance) = Operation::get_op::<ConformanceOp>(inner, ctx) {
                let conditions = conformance
                    .conditions(ctx)
                    .and_then(|ConditionsAttr(conditions)| decided(ctx, &conditions));
                if let Some(conditions) = conditions {
                    conformance.decide(ctx, ConditionsAttr(conditions));
                } else {
                    Operation::erase(inner, ctx);
                }
            } else if Operation::is_op::<StructFieldOp>(inner, ctx) {
                if let Some(ty) = fields.next() {
                    let attributes = &mut inner.deref_mut(ctx).attributes;
                    attributes.set(ATTR_KEY_TYPE.clone(), TypeAttr::new(*ty));
                }
            } else {
                Operation::erase(inner, ctx);
            }
        }
        Ok(instance)
    }

    /// Record `symbol` under the key `member` in the struct's member table,
    /// kept sorted by key, then symbol; an entry already there stays.
    pub fn record_member(&self, ctx: &Context, member: &str, symbol: &str) {
        self.edit_members(ctx, |members| {
            if let Err(position) = members.binary_search_by(|entry| {
                (entry.member.as_str(), entry.symbol.as_str()).cmp(&(member, symbol))
            }) {
                members.insert(
                    position,
                    PayloadMember {
                        member: member.to_string(),
                        symbol: symbol.to_string(),
                    },
                );
            }
        });
    }

    /// Drop each entry of the struct's member table whose symbol `keeps` does
    /// not answer for.
    pub fn retain_members(&self, ctx: &Context, keeps: impl Fn(&str) -> bool) {
        self.edit_members(ctx, |members| members.retain(|entry| keeps(&entry.symbol)));
    }

    fn edit_members(self, ctx: &Context, edit: impl FnOnce(&mut Vec<PayloadMember>)) {
        let mut operation = self.get_operation().deref_mut(ctx);
        if let Some(extra) = operation
            .attributes
            .get_mut::<StructDeclAttr>(&ATTR_KEY_MOJITO_STRUCT_DECL)
        {
            edit(&mut extra.members);
        }
    }

    /// The type the struct's `lit.alias_decl` `name` declares.
    fn alias_type(self, ctx: &Context, name: &str) -> Option<TypeHandle> {
        self.aliases(ctx)
            .into_iter()
            .find(|alias| {
                alias
                    .param_decl(ctx)
                    .is_some_and(|decl| decl.binder.name == name)
                    && alias.type_value(ctx).is_some()
            })?
            .type_value(ctx)
    }
}

impl Verify for StructDeclOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation();
        if !parent_is::<ModuleOp>(ctx, op) {
            return verify_err!(
                self.loc(ctx),
                "a `lit.struct_decl` sits in a `builtin.module`"
            );
        }
        let Some(name) = self.symbol(ctx) else {
            return verify_err!(self.loc(ctx), "a `lit.struct_decl` carries its symbol");
        };
        let attributes = &op.deref(ctx).attributes;
        let params = type_attr(ctx, op, &ATTR_KEY_PARAMS)
            .and_then(|handle| dyn_cast::<GeneratorType>(ctx, handle))
            .filter(|generator| isa::<NoneType>(ctx, generator.body));
        let Some(params) = params else {
            return verify_err!(
                self.loc(ctx),
                "a `lit.struct_decl`'s `params` are a `!kgen.generator` over `kgen.none`"
            );
        };
        verify_declared_parameters(ctx, &self.loc(ctx), &name, &params)?;
        let Some(declared) = type_attr(ctx, op, &ATTR_KEY_CANONICAL_TRAIT)
            .and_then(|handle| dyn_cast::<TraitType>(ctx, handle))
        else {
            return verify_err!(
                self.loc(ctx),
                "a `lit.struct_decl`'s `canonicalTrait` is a `!lit.trait`"
            );
        };
        let Some(convention) = attributes.get::<TypeConventionAttr>(&ATTR_KEY_CONVENTION) else {
            return verify_err!(
                self.loc(ctx),
                "a `lit.struct_decl` carries its `convention`"
            );
        };
        if !matches!(
            convention.0,
            TypeConvention::MemoryOnly | TypeConvention::RegisterPassable
        ) {
            return verify_err!(
                self.loc(ctx),
                "a `lit.struct_decl`'s `convention` is `memory_only` or `register_passable`"
            );
        }
        let Some(extra) = attributes.get::<StructDeclAttr>(&ATTR_KEY_MOJITO_STRUCT_DECL) else {
            return verify_err!(
                self.loc(ctx),
                "a `lit.struct_decl` carries its `mojito.struct_decl`"
            );
        };
        if extra.declared.len() != declared.0.len() {
            return verify_err!(
                self.loc(ctx),
                "a `lit.struct_decl` holds one condition list per `canonicalTrait` symbol"
            );
        }
        for member in &extra.parameterized_associated_values {
            let params = dyn_cast::<GeneratorType>(ctx, member.params)
                .filter(|generator| isa::<NoneType>(ctx, generator.body));
            let Some(params) = params else {
                return verify_err!(
                    self.loc(ctx),
                    "associated value `{}`'s parameters are a `!kgen.generator` over `kgen.none`",
                    member.name
                );
            };
            verify_declared_parameters(ctx, &self.loc(ctx), &member.name, &params)?;
        }
        let has_message = attributes
            .get::<StringAttr>(&ATTR_KEY_LINEAR_TYPE_ERROR_MSG)
            .is_some();
        if !has_message
            && (extra.explicit_destroy_declared || !extra.explicit_destroy_fields.is_empty())
        {
            return verify_err!(
                self.loc(ctx),
                "a `lit.struct_decl` without a `linearTypeErrorMsg` has no explicit-destroy facts"
            );
        }
        let block = self.body(ctx);
        if block.deref(ctx).iter(ctx).any(|inner| {
            !Operation::is_op::<StructFieldOp>(inner, ctx)
                && !Operation::is_op::<AliasDeclOp>(inner, ctx)
                && !Operation::is_op::<ConformanceOp>(inner, ctx)
        }) {
            return verify_err!(
                self.loc(ctx),
                "a `lit.struct_decl` holds fields, alias declarations, and conformance tables alone"
            );
        }
        Ok(())
    }
}

/// `lit.struct_field`: one field's name and type.
#[pliron_op(
    name = "lit.struct_field",
    format,
    interfaces = [NRegionsInterface<0>, NOpdsInterface<0>, NResultsInterface<0>],
)]
pub struct StructFieldOp;

impl StructFieldOp {
    /// The field `name` of type `ty`.
    pub fn new(ctx: &mut Context, name: &str, ty: TypeHandle) -> Self {
        let op = crate::hlcf::ops::new_op::<Self>(ctx, vec![], vec![], 0);
        let attributes = &mut op.get_operation().deref_mut(ctx).attributes;
        attributes.set(ATTR_KEY_NAME.clone(), StringAttr::new(name.to_string()));
        attributes.set(ATTR_KEY_TYPE.clone(), TypeAttr::new(ty));
        op
    }

    /// The field's name and type.
    pub fn field(&self, ctx: &Context) -> Option<(String, TypeHandle)> {
        let op = self.get_operation();
        Some((
            string(ctx, op, &ATTR_KEY_NAME)?,
            type_attr(ctx, op, &ATTR_KEY_TYPE)?,
        ))
    }
}

impl Verify for StructFieldOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if !parent_is::<StructDeclOp>(ctx, self.get_operation()) {
            return verify_err!(self.loc(ctx), "a `lit.struct_field` sits in a struct");
        }
        if self.field(ctx).is_none() {
            return verify_err!(self.loc(ctx), "a `lit.struct_field` has a name and a type");
        }
        Ok(())
    }
}

/// `lit.alias_decl`: an associated member, its `paramDecl` its name and
/// meta-type, its `value` a type (an associated type) or a
/// `kgen.param_expr` (an associated value).
#[pliron_op(
    name = "lit.alias_decl",
    format,
    interfaces = [NRegionsInterface<0>, NOpdsInterface<0>, NResultsInterface<0>],
)]
pub struct AliasDeclOp;

impl AliasDeclOp {
    /// The declaration's binder and meta-type.
    pub fn param_decl(&self, ctx: &Context) -> Option<ParamDeclAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<ParamDeclAttr>(&ATTR_KEY_PARAM_DECL)
            .cloned()
    }

    /// The value, when it is a type.
    pub fn type_value(&self, ctx: &Context) -> Option<TypeHandle> {
        type_attr(ctx, self.get_operation(), &ATTR_KEY_VALUE)
    }

    /// The value, when it is a parameter expression.
    pub fn param_value(&self, ctx: &Context) -> Option<ParamAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<ParamAttr>(&ATTR_KEY_VALUE)
            .cloned()
    }

    fn new(ctx: &mut Context, decl: ParamDeclAttr, value: AliasValue) -> Self {
        let op = crate::hlcf::ops::new_op::<Self>(ctx, vec![], vec![], 0);
        let attributes = &mut op.get_operation().deref_mut(ctx).attributes;
        attributes.set(ATTR_KEY_PARAM_DECL.clone(), decl);
        match value {
            AliasValue::Type(ty) => attributes.set(ATTR_KEY_VALUE.clone(), TypeAttr::new(ty)),
            AliasValue::Param(param) => attributes.set(ATTR_KEY_VALUE.clone(), param),
        }
        op
    }
}

impl Verify for AliasDeclOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if !parent_is::<StructDeclOp>(ctx, self.get_operation()) {
            return verify_err!(self.loc(ctx), "a `lit.alias_decl` sits in a struct");
        }
        let Some(decl) = self.param_decl(ctx) else {
            return verify_err!(self.loc(ctx), "a `lit.alias_decl` carries its `paramDecl`");
        };
        let typed = match (self.type_value(ctx), self.param_value(ctx)) {
            (Some(_), None) => isa::<TypeType>(ctx, decl.ty),
            (None, Some(param)) => param.payload(ctx).ty == decl.ty,
            _ => false,
        };
        if !typed {
            return verify_err!(
                self.loc(ctx),
                "a `lit.alias_decl`'s value is a type or a parameter expression of its declared type"
            );
        }
        Ok(())
    }
}

/// `lit.type_convention<…>`: upstream's `TypeConvention`, whether a struct
/// is register-passable.
#[pliron_attr(name = "lit.type_convention", format = "`<` $0 `>`", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct TypeConventionAttr(pub TypeConvention);

/// Upstream's `TypeConvention` cases.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum TypeConvention {
    /// `memory_only`.
    MemoryOnly,
    /// `register_passable`.
    RegisterPassable,
    /// `register_passable_trivial`.
    RegisterPassableTrivial,
    /// `unspecified`.
    Unspecified,
}

/// What the `lit.struct_decl` of a declaration holds, before the op is made:
/// its slots, then its body's ops, as a package's record holds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructForm {
    /// The `mojito_symbol`.
    pub name: String,
    pub params: TypeHandle,
    pub canonical_trait: TypeHandle,
    pub register_passable: bool,
    pub transparent_wrapper: bool,
    pub linear_type_error_msg: Option<String>,
    pub extra: StructDeclAttr,
    pub fields: Vec<MemberForm>,
    pub associated_types: Vec<MemberForm>,
    pub associated_values: Vec<PayloadField>,
    pub conformances: Vec<ConformanceForm>,
}

impl StructForm {
    /// The form of `declaration`. A trait answered twice, or witness tables
    /// out of order, are refused by name.
    ///
    /// # Errors
    ///
    /// Such a declaration, or one with a type that does not import.
    pub fn of(ctx: &Context, declaration: &StructDeclaration) -> Result<Self> {
        let members = |members: &[(String, Ty)]| {
            members
                .iter()
                .map(|(name, ty)| {
                    Ok(MemberForm {
                        name: name.clone(),
                        ty: import_type(ctx, ty)?,
                    })
                })
                .collect::<Result<_>>()
        };
        Ok(Self {
            name: declaration.name.clone(),
            params: import_generator(ctx, &declaration.param_decls, NoneType::get(ctx).into())?,
            canonical_trait: TraitType::get(
                ctx,
                declaration
                    .declared
                    .iter()
                    .map(|row| row.trait_name.clone())
                    .collect(),
            )
            .into(),
            register_passable: declaration.register_passable,
            transparent_wrapper: declaration.transparent_wrapper,
            linear_type_error_msg: declaration
                .explicit_destroy
                .as_ref()
                .map(|obligation| obligation.message.clone()),
            extra: struct_extra(ctx, declaration)?,
            fields: members(&declaration.fields)?,
            associated_types: members(&declaration.associated_types)?,
            associated_values: declaration
                .associated_values
                .iter()
                .map(|(name, value)| {
                    Ok(PayloadField {
                        name: name.clone(),
                        value: import_param(ctx, value)?.0,
                    })
                })
                .collect::<Result<_>>()?,
            conformances: conformance_forms(ctx, declaration)?,
        })
    }

    /// The `lit.struct_decl` holding the form, its symbol legalized by
    /// `legalizer`.
    pub fn build(self, ctx: &mut Context, legalizer: &mut Legaliser) -> StructDeclOp {
        let name = &self.name;
        let op = crate::hlcf::ops::new_op::<StructDeclOp>(ctx, vec![], vec![], 1);
        op.set_symbol_name(ctx, legalizer.legalise(name));
        {
            let attributes = &mut op.get_operation().deref_mut(ctx).attributes;
            attributes.set(
                ATTR_KEY_MOJITO_SYMBOL.clone(),
                StringAttr::new(name.clone()),
            );
            attributes.set(ATTR_KEY_PARAMS.clone(), TypeAttr::new(self.params));
            attributes.set(
                ATTR_KEY_CANONICAL_TRAIT.clone(),
                TypeAttr::new(self.canonical_trait),
            );
            attributes.set(
                ATTR_KEY_CONVENTION.clone(),
                TypeConventionAttr(if self.register_passable {
                    TypeConvention::RegisterPassable
                } else {
                    TypeConvention::MemoryOnly
                }),
            );
            if self.transparent_wrapper {
                attributes.set(ATTR_KEY_TRANSPARENT_WRAPPER.clone(), UnitAttr::new());
            }
            if let Some(message) = self.linear_type_error_msg {
                attributes.set(
                    ATTR_KEY_LINEAR_TYPE_ERROR_MSG.clone(),
                    StringAttr::new(message),
                );
            }
            attributes.set(ATTR_KEY_MOJITO_STRUCT_DECL.clone(), self.extra);
        }
        let block = BasicBlock::new(ctx, None, vec![]);
        block.insert_at_front(op.get_region(ctx), ctx);
        let mut ops = Vec::new();
        for field in &self.fields {
            ops.push(StructFieldOp::new(ctx, &field.name, field.ty).get_operation());
        }
        for (index, member) in self.associated_types.iter().enumerate() {
            let decl = ParamDeclAttr {
                binder: member_binder(name, index, &member.name),
                ty: TypeType::get(ctx).into(),
            };
            ops.push(AliasDeclOp::new(ctx, decl, AliasValue::Type(member.ty)).get_operation());
        }
        let types = self.associated_types.len();
        for (index, member) in self.associated_values.iter().enumerate() {
            let value = ParamAttr(member.value);
            let decl = ParamDeclAttr {
                binder: member_binder(name, types + index, &member.name),
                ty: value.payload(ctx).ty,
            };
            ops.push(AliasDeclOp::new(ctx, decl, AliasValue::Param(value)).get_operation());
        }
        for table in self.conformances {
            let conditions = table.conditions.map(ConditionsAttr);
            let conformance = ConformanceOp::new(ctx, &table.trait_name, conditions);
            let into = conformance.get_body(ctx, 0);
            for witness in &table.witnesses {
                WitnessOp::new(ctx, &witness.requirement, &witness.member)
                    .get_operation()
                    .insert_at_back(into, ctx);
            }
            ops.push(conformance.get_operation());
        }
        for inner in ops {
            inner.insert_at_back(block, ctx);
        }
        op
    }
}

/// A `lit.struct_field`, or a `lit.alias_decl` whose value is a type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberForm {
    pub name: String,
    pub ty: TypeHandle,
}

/// One `kgen.conformance`: a trait's synthesized answer, its witness table,
/// or both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConformanceForm {
    pub trait_name: String,
    /// The conditions of the synthesized answer, when there is one.
    pub conditions: Option<Vec<ConstraintKey>>,
    pub witnesses: Vec<Witness>,
}

/// The `lit.struct_decl` standing for `declaration`, its symbol legalized
/// by `legalizer`.
///
/// # Errors
///
/// As [`StructForm::of`].
pub fn import_struct(
    ctx: &mut Context,
    legalizer: &mut Legaliser,
    declaration: &StructDeclaration,
) -> Result<StructDeclOp> {
    Ok(StructForm::of(ctx, declaration)?.build(ctx, legalizer))
}

/// A `lit.alias_decl`'s value.
enum AliasValue {
    Type(TypeHandle),
    Param(ParamAttr),
}

/// The `mojito.struct_decl` the `lit.struct_decl` `op` of the struct `name`
/// carries.
fn struct_decl<'op>(op: &'op Operation, name: &str) -> Result<&'op StructDeclAttr> {
    op.attributes
        .get::<StructDeclAttr>(&ATTR_KEY_MOJITO_STRUCT_DECL)
        .map_or_else(
            || input_err_noloc!("struct `{name}` carries its `mojito.struct_decl`"),
            Ok,
        )
}

/// Bind the parameter `param` of an associated type to `argument`, one its
/// application leaves open to nothing. `None` for an argument of another kind,
/// or a placeholder.
fn bind_member(
    ctx: &Context,
    param: &PayloadAssociatedParameter,
    argument: &PayloadTyArg,
    evaluator: &mut ParameterEvaluator<'_>,
) -> Option<()> {
    use PayloadAssociatedParameter as Parameter;
    match (param, argument) {
        (Parameter::Origin(id), PayloadTyArg::Origin { origin, .. }) => {
            evaluator.set_origin_binding(*id, *origin);
        }
        (Parameter::Type(binder), PayloadTyArg::Ty(ty)) => {
            evaluator.set_type_binding(ctx, (&binder.owner, binder.slot), *ty);
        }
        (Parameter::Value(binder), PayloadTyArg::Val(value)) => {
            if holds_place(ctx, *value) {
                return None;
            }
            if !reads(ctx, argument, (&binder.owner, binder.slot)) {
                evaluator.set_decl_binding(&binder.owner, binder.slot, *value);
            }
        }
        _ => return None,
    }
    Some(())
}

/// The type attribute `key` of `op`.
fn type_attr(
    ctx: &Context,
    op: Ptr<Operation>,
    key: &pliron::identifier::Identifier,
) -> Option<TypeHandle> {
    op.deref(ctx)
        .attributes
        .get::<TypeAttr>(key)
        .map(|attr| TypeHandle::from(attr.clone()))
}

/// The binder of the associated member `member` at `index` of the struct
/// `owner`: its spelling, owned by the struct at its position.
fn member_binder(owner: &str, index: usize, member: &str) -> PayloadBinder {
    PayloadBinder {
        owner: owner.to_string(),
        slot: index as u64,
        name: member.to_string(),
    }
}

/// The conformance tables of `declaration`: one per synthesized answer, in
/// its order, holding its trait's witness table if there is one, then one
/// per remaining witness table, in its order.
fn conformance_forms(
    ctx: &Context,
    declaration: &StructDeclaration,
) -> Result<Vec<ConformanceForm>> {
    let StructDeclaration {
        name,
        conformances,
        witness_tables,
        ..
    } = declaration;
    let unique = conformances.iter().enumerate().all(|(index, row)| {
        conformances[..index]
            .iter()
            .all(|earlier| earlier.trait_name != row.trait_name)
    });
    let sorted = witness_tables
        .windows(2)
        .all(|pair| pair[0].trait_name < pair[1].trait_name);
    if !unique || !sorted {
        return input_err_noloc!(
            "struct `{name}` answers a trait twice or its witness tables are not sorted \
             strictly by trait"
        );
    }
    let mut tables: Vec<ConformanceForm> = conformances
        .iter()
        .map(|row| {
            Ok(ConformanceForm {
                trait_name: row.trait_name.clone(),
                conditions: Some(import_conditions(ctx, &row.conditions)?),
                witnesses: Vec::new(),
            })
        })
        .collect::<Result<_>>()?;
    for table in witness_tables {
        match tables
            .iter_mut()
            .take(conformances.len())
            .find(|entry| entry.trait_name == table.trait_name)
        {
            Some(entry) if table.witnesses.is_empty() => {
                return input_err_noloc!(
                    "struct `{name}`'s empty witness table for `{}` shares its trait with a \
                     synthesized answer, whose table would read as no witness table",
                    entry.trait_name
                );
            }
            Some(entry) => entry.witnesses.clone_from(&table.witnesses),
            None => tables.push(ConformanceForm {
                trait_name: table.trait_name.clone(),
                conditions: None,
                witnesses: table.witnesses.clone(),
            }),
        }
    }
    Ok(tables)
}

/// What `declaration` keeps beyond its op's slots and body.
fn struct_extra(ctx: &Context, declaration: &StructDeclaration) -> Result<StructDeclAttr> {
    let mut destructors: Vec<_> = declaration
        .explicit_destructors
        .iter()
        .map(|(name, raises)| PayloadDestructor {
            name: name.clone(),
            raises: *raises,
        })
        .collect();
    destructors.sort_by(|left, right| left.name.cmp(&right.name));
    let (declared, mut fields) =
        declaration
            .explicit_destroy
            .as_ref()
            .map_or((false, Vec::new()), |obligation| {
                (
                    obligation.declared,
                    obligation
                        .fields
                        .iter()
                        .map(|(field, owner)| PayloadObligatedField {
                            field: field.clone(),
                            owner: owner.clone(),
                        })
                        .collect(),
                )
            });
    fields.sort_by(|left, right| left.field.cmp(&right.field));
    Ok(StructDeclAttr {
        module: declaration.module.clone(),
        declared: declaration
            .declared
            .iter()
            .map(|row| {
                Ok(Conditions {
                    conditions: import_conditions(ctx, &row.conditions)?,
                })
            })
            .collect::<Result<_>>()?,
        members: declaration
            .members
            .iter()
            .map(|entry| PayloadMember {
                member: entry.member.clone(),
                symbol: entry.symbol.clone(),
            })
            .collect(),
        explicit_destructors: destructors,
        explicit_destroy_declared: declared,
        explicit_destroy_fields: fields,
        provided_defaults: declaration
            .provided_defaults
            .iter()
            .map(|(name, arity)| PayloadProvidedDefault {
                name: name.clone(),
                arity: *arity as u64,
            })
            .collect(),
        parameterized_associated_types: declaration
            .parameterized_associated_types
            .iter()
            .map(|member| import_associated_type(ctx, member))
            .collect::<Result<_>>()?,
        parameterized_associated_values: declaration
            .parameterized_associated_values
            .iter()
            .map(|member| import_associated_value(ctx, member))
            .collect::<Result<_>>()?,
    })
}

fn import_conditions(
    ctx: &Context,
    conditions: &[GenericConstraint],
) -> Result<Vec<ConstraintKey>> {
    conditions
        .iter()
        .map(|condition| import_constraint(ctx, condition))
        .collect()
}

fn import_associated_type(
    ctx: &Context,
    member: &ParameterizedAssociatedType,
) -> Result<PayloadAssociatedType> {
    Ok(PayloadAssociatedType {
        name: member.name.clone(),
        params: member
            .params
            .iter()
            .map(|param| match param {
                AssociatedParameter::Type(binder) => {
                    PayloadAssociatedParameter::Type(PayloadBinder::from_ref(binder))
                }
                AssociatedParameter::Value(binder) => {
                    PayloadAssociatedParameter::Value(PayloadBinder::from_ref(binder))
                }
                AssociatedParameter::Origin(id) => PayloadAssociatedParameter::Origin(id.0),
            })
            .collect(),
        template: import_type(ctx, &member.template)?,
    })
}

fn import_associated_value(
    ctx: &Context,
    member: &ParameterizedAssociatedValue,
) -> Result<PayloadAssociatedValue> {
    Ok(PayloadAssociatedValue {
        name: member.name.clone(),
        params: import_generator(ctx, &member.params, NoneType::get(ctx).into())?,
        body: import_param(ctx, &member.body)?.0,
    })
}

#[cfg(test)]
mod tests;
