//! The symbols a type handle and its parameter arguments name: a generic
//! instance, the struct whose member table a value is read through, and the
//! `__call__` a call through a function type runs.
//!
//! Upstream's elaborator names an instance from its parameter attributes
//! (`mangleParameterValues`). `mojito-symbol` owns the spelling
//! ([`mojito_symbol::type_key`]), and [`HandleForm`] opens a type handle for
//! it, as its `TyForm` opens the check's `Ty`.

use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;
use pliron::utils::table::HMap;

use mojito_ast::lang_items::LangItem;
use mojito_symbol::symbol::contract_symbol;
use mojito_symbol::type_key::{
    AddressKind, KeyArg, KeyForm, KeyNode, KeySpace, KeyValue, TypeConstructor, instance_name,
};
use mojito_types::types::CONTRACT_BINDER_OWNER;

use crate::display::{known_space, source};
use crate::kgen::declared_params::DeclaredParams;
use crate::kgen::param::boolean::read_binder;
use crate::kgen::param::domain::{LiteralKind, holds_value, known, literal_slot, storage, vector};
use crate::kgen::param::generator::is_closed;
use crate::kgen::param::list::known_types;
use crate::kgen::param::value::PayloadValue;
use crate::kgen::param::{ParamKey, ParamPayload, PayloadBinder, PayloadNode};
use crate::kgen::parameter_evaluator::ParameterEvaluator;
use crate::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing, ScopedBinder};
use crate::kgen::pog::{DeclExtra, OptionalType, PassingKind, VariadicKind};
use crate::kgen::types::{self as kgen, FuncType, GeneratorType, ParamType, ParamTypeBody};
use crate::lit::types::{self as lit, MetaType, RefPackType, RefType, TraitType};
use crate::mojito::{ComptimeListType, RuntimePackType, VariadicPackType};
use crate::pop::memory::{holds_reference, pointer_struct};
use crate::type_facts::erase_origins;
use crate::types::{PayloadAddressSpace, PayloadTyArg, dyn_cast, isa};

/// The name of the instance of `template` that `arguments` apply. An origin
/// is no part of it.
pub fn instance_symbol(ctx: &Context, template: &str, arguments: &[PayloadTyArg]) -> String {
    let arguments: Vec<KeyArg<HandleForm<'_>>> = arguments
        .iter()
        .map(|argument| match argument {
            PayloadTyArg::Ty(ty) => KeyArg::Ty(*ty),
            PayloadTyArg::Origin { .. } => KeyArg::Origin,
            PayloadTyArg::Val(key) => KeyArg::Value(key.get(ctx).node.as_constant().map_or_else(
                || KeyValue::Residual(*key),
                |value| KeyValue::Known(value.clone()),
            )),
        })
        .collect();
    instance_name(&HandleForm(ctx), template, &arguments)
}

/// The struct declaration whose member table a value of type `ty` is read
/// through.
///
/// A struct names its own, a closed `SIMD` the `SIMD` instance its dtype and
/// width apply, and a string literal of known text the `StringLiteral`
/// instance its text applies. `None` for any other type, a symbolic `SIMD`
/// included.
pub fn member_table_name(ctx: &Context, ty: TypeHandle) -> Option<String> {
    let applied = dyn_cast::<lit::StructType>(ctx, ty)?;
    if let Some((LiteralKind::String, text)) = literal_slot(ctx, ty)
        && text.get(ctx).node.as_constant().is_some()
    {
        return Some(instance_symbol(ctx, &applied.symbol, &applied.args));
    }
    if let Some(vector) = vector(ctx, ty) {
        return known(ctx, &vector).map(|_| instance_symbol(ctx, &applied.symbol, &applied.args));
    }
    (!holds_reference(ctx, ty)).then(|| applied.symbol.clone())
}

/// The `__call__` a call through a value of type `ty` runs, that of the
/// function type `ty` is or is bounded by. `None` where that is generic, or
/// for any other type.
pub fn contract_target(ctx: &Context, ty: TypeHandle) -> Option<String> {
    let contract = callable_contract(ctx, ty)?;
    dyn_cast::<FuncType>(ctx, contract).and_then(|func| called(ctx, &func))
}

/// The `__call__` requirement of the function-type trait `ty` names, a
/// function type or a type parameter it bounds.
///
/// A generic function type spells its requirement over its parameters' slots,
/// as its identity does, so the requirement a call through the bound names is
/// the one a conforming struct's witness table records.
pub fn requirement_target(ctx: &Context, ty: TypeHandle) -> Option<String> {
    let contract = callable_contract(ctx, ty)?;
    contract_target(ctx, contract).or_else(|| {
        let generic = dyn_cast::<GeneratorType>(ctx, contract)?;
        contract_target(ctx, over_slots(ctx, &generic))
    })
}

/// The function type, generic or not, that `ty` is or is bounded by.
pub fn callable_contract(ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
    if let Some(parameter) = dyn_cast::<ParamType>(ctx, ty) {
        return match &parameter.0 {
            ParamTypeBody::Binder { callable_bound, .. } => {
                callable_bound.and_then(|bound| callable_contract(ctx, bound))
            }
            _ => None,
        };
    }
    let generic = dyn_cast::<GeneratorType>(ctx, ty);
    isa::<FuncType>(ctx, generic.map_or(ty, |generic| generic.body)).then_some(ty)
}

/// The dialects' types and parameter values.
struct HandleForm<'c>(&'c Context);

impl HandleForm<'_> {
    /// An open type list keys by its elements, as its closed tuple does, and
    /// a type node by its type.
    fn argument(&self, argument: &PayloadTyArg) -> KeyArg<Self> {
        let ctx = self.0;
        let key = match argument {
            PayloadTyArg::Ty(ty) => return KeyArg::Ty(*ty),
            PayloadTyArg::Origin { .. } => return KeyArg::Origin,
            PayloadTyArg::Val(key) => *key,
        };
        let known = match &key.get(ctx).node {
            PayloadNode::Constant(value) => Some(value.clone()),
            PayloadNode::TypeShape(ty) => Some(PayloadValue::Type(*ty)),
            _ => known_types(ctx, key, None).map(|types| {
                PayloadValue::Tuple(types.into_iter().map(PayloadValue::Type).collect())
            }),
        };
        KeyArg::Value(known.map_or(KeyValue::Residual(key), KeyValue::Known))
    }

    fn reference(&self, kind: AddressKind, reference: &RefType) -> KeyNode<Self> {
        KeyNode::Address {
            kind,
            mutability: reference
                .origin
                .mutability(self.0)
                .and_then(|slot| slot.known()),
            referent: reference.referent,
            space: self.space(&reference.address_space),
        }
    }

    fn space(&self, space: &PayloadAddressSpace) -> KeySpace {
        known_space(self.0, space).map_or_else(
            || KeySpace::Symbolic(source(self.0, space).to_string()),
            KeySpace::Known,
        )
    }

    fn application(&self, ty: TypeHandle, applied: &lit::StructType) -> KeyNode<Self> {
        let ctx = self.0;
        if let Some((kind, slot)) = literal_slot(ctx, ty) {
            let value = source(ctx, &PayloadTyArg::Val(slot)).to_string();
            let item = match kind {
                LiteralKind::String => return KeyNode::StringLiteral(value),
                LiteralKind::Int => LangItem::IntLiteral,
                LiteralKind::Float => LangItem::FloatLiteral,
            };
            return KeyNode::NumericLiteral { item, value };
        }
        if vector(ctx, ty).is_some() {
            return KeyNode::Text(source(ctx, ty).to_string());
        }
        if let Some(reference) = pointer_struct(ctx, ty).and_then(|held| held.reference(ctx)) {
            return self.reference(AddressKind::Pointer, &reference);
        }
        KeyNode::Struct {
            name: applied.symbol.clone(),
            arguments: self.arguments(&applied.args),
        }
    }

    fn arguments(&self, arguments: &[PayloadTyArg]) -> Vec<KeyArg<Self>> {
        arguments
            .iter()
            .map(|argument| self.argument(argument))
            .collect()
    }

    fn parameter(&self, ty: TypeHandle, parameter: &ParamTypeBody) -> KeyNode<Self> {
        match parameter {
            ParamTypeBody::Binder {
                binder,
                bounds,
                callable_bound,
                trait_param,
            } => KeyNode::Param {
                name: binder.name.clone(),
                bounds: bounds.clone(),
                callable_bound: *callable_bound,
                trait_param: trait_param.as_ref().map(|param| param.name.clone()),
            },
            ParamTypeBody::SelfType => KeyNode::SelfType,
            ParamTypeBody::Assoc { base, name, args } => KeyNode::Assoc {
                base: *base,
                name: name.clone(),
                arguments: self.arguments(args),
            },
            ParamTypeBody::Expr(_) => KeyNode::Text(source(self.0, ty).to_string()),
        }
    }
}

impl KeyForm for HandleForm<'_> {
    type Ty = TypeHandle;
    type Value = PayloadValue;
    type Expr = ParamKey;

    fn node(&self, ty: &TypeHandle) -> KeyNode<Self> {
        use TypeConstructor as Constructor;
        let (ctx, ty) = (self.0, *ty);
        let one = |constructor, held| KeyNode::Applied(constructor, vec![held]);
        if let Some(applied) = dyn_cast::<lit::StructType>(ctx, ty) {
            self.application(ty, &applied)
        } else if let Some(parameter) = dyn_cast::<ParamType>(ctx, ty) {
            self.parameter(ty, &parameter.0)
        } else if let Some(vector) = storage(ctx, ty) {
            KeyNode::Storage(source(ctx, &vector).to_string())
        } else if let Some(element) = dyn_cast::<ComptimeListType>(ctx, ty) {
            one(Constructor::ComptimeList, element.0)
        } else if let Some(element) = dyn_cast::<kgen::ParamListType>(ctx, ty) {
            one(Constructor::ParamList, element.0)
        } else if let Some(element) = dyn_cast::<VariadicPackType>(ctx, ty) {
            one(Constructor::VariadicPack, element.0)
        } else if let Some(held) = dyn_cast::<MetaType>(ctx, ty) {
            match dyn_cast::<TraitType>(ctx, held.0) {
                Some(traits) => KeyNode::AnyTrait(traits.0.clone()),
                None => one(Constructor::AnyStruct, held.0),
            }
        } else if let Some(traits) = dyn_cast::<TraitType>(ctx, ty) {
            KeyNode::Trait(traits.0.clone())
        } else if let Some(elements) = dyn_cast::<kgen::StructType>(ctx, ty) {
            KeyNode::Applied(Constructor::Tuple, elements.0.clone())
        } else if let Some(elements) = dyn_cast::<RuntimePackType>(ctx, ty) {
            KeyNode::Applied(Constructor::RuntimePack, elements.0.clone())
        } else if let Some(alternatives) = dyn_cast::<kgen::VariantType>(ctx, ty) {
            KeyNode::Applied(Constructor::Variant, alternatives.0.clone())
        } else if let Some(pack) = dyn_cast::<RefPackType>(ctx, ty) {
            KeyNode::Applied(Constructor::RefPack, pack.elements.clone())
        } else if let Some(reference) = dyn_cast::<RefType>(ctx, ty) {
            self.reference(AddressKind::Ref, &reference)
        } else if let Some(pointer) = dyn_cast::<kgen::PointerType>(ctx, ty) {
            KeyNode::Address {
                kind: AddressKind::KgenPointer,
                mutability: None,
                referent: pointer.element,
                space: self.space(&pointer.address_space),
            }
        } else if isa::<kgen::StringType>(ctx, ty) {
            KeyNode::KgenString
        } else if isa::<kgen::DeferredType>(ctx, ty) {
            KeyNode::KgenDeferred
        } else if isa::<kgen::TargetType>(ctx, ty) {
            KeyNode::KgenTarget
        } else {
            KeyNode::Text(source(ctx, ty).to_string())
        }
    }

    fn is_receiver(&self, receiver: &TypeHandle, ty: &TypeHandle) -> bool {
        receiver == ty || erase_origins(self.0, *receiver) == erase_origins(self.0, *ty)
    }

    fn value_text(&self, value: &PayloadValue) -> String {
        source(self.0, value).to_string()
    }

    fn erased_value_text(&self, value: &PayloadValue) -> String {
        source(self.0, &erased_value(self.0, value)).to_string()
    }

    fn expression_text(&self, expression: &ParamKey) -> String {
        source(self.0, *expression).to_string()
    }

    fn value_binder(&self, expression: &ParamKey) -> Option<(String, TypeHandle)> {
        let ty = expression.get(self.0).ty;
        read_binder(self.0, *expression)
            .filter(|_| holds_value(self.0, ty))
            .map(|binder| (binder.name.clone(), ty))
    }

    fn is_closed_application(&self, expression: &ParamKey) -> bool {
        applies(self.0, *expression) && is_closed(self.0, *expression)
    }
}

/// Each type pack of a contract, by its identity, beside the type that stands
/// for its slot.
#[derive(Default)]
struct PackSlots(HMap<(String, u64), TypeHandle>);

impl ParameterReplacer for PackSlots {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let Some(held) = dyn_cast::<ParamType>(walk.context(), ty) else {
            return Ok(None);
        };
        let ParamTypeBody::Binder { binder, .. } = &held.0 else {
            return Ok(None);
        };
        let (owner, slot) = (binder.owner.clone(), binder.slot);
        let bound = self.0.get(&(owner.clone(), slot)).copied();
        Ok(bound.filter(|_| !walk.hides(&ScopedBinder::Param { owner, slot })))
    }

    fn binds(&self, binder: &ScopedBinder) -> bool {
        matches!(binder, ScopedBinder::Param { owner, slot }
            if self.0.contains_key(&(owner.clone(), *slot)))
    }
}

/// The `__call__` of the arguments `func` takes: its regular ones, then a
/// collector's element, and a keyword collector's apart.
fn called(ctx: &Context, func: &FuncType) -> Option<String> {
    let taken = dyn_cast::<FunctionType>(ctx, func.values)?.arg_types();
    let of = |kinds: &[VariadicKind]| -> Vec<TypeHandle> {
        func.args
            .pogs
            .iter()
            .zip(&taken)
            .filter(|(pog, _)| {
                pog.passing != PassingKind::Implicit && kinds.contains(&pog.variadic)
            })
            .map(|(_, ty)| *ty)
            .collect()
    };
    let mut parameters = of(&[VariadicKind::NotVararg]);
    parameters.extend(of(&[VariadicKind::PosVararg, VariadicKind::PackVararg]));
    let keywords = of(&[VariadicKind::KwVararg]);
    Some(contract_symbol(
        &HandleForm(ctx),
        &parameters,
        keywords.first(),
    ))
}

/// The function type of the generic `contract` with each parameter it declares
/// the slot it has there, so two that differ only in their parameters' names
/// are one.
fn over_slots(ctx: &Context, contract: &GeneratorType) -> TypeHandle {
    let mut packs = PackSlots::default();
    let mut evaluator = ParameterEvaluator::new();
    let rebound = |packs: &PackSlots, evaluator: &ParameterEvaluator<'_>, ty| {
        Replacing::new(ctx, packs)
            .ty(ty)
            .and_then(|ty| evaluator.rebound_type(ctx, ty))
            .unwrap_or(ty)
    };
    for (index, param) in (0..).zip(DeclaredParams::new(ctx, contract).params()) {
        let slot = PayloadBinder {
            owner: CONTRACT_BINDER_OWNER.to_string(),
            slot: u64::from(index),
            name: format!("${index}"),
        };
        let read = |node| {
            let ty = param.value_type(ctx);
            Uniqued::new(ctx, ParamPayload { ty, node })
        };
        let (owner, place) = param.id();
        match param.decl {
            DeclExtra::Type { callable_bound, .. } => {
                let callable_bound = match callable_bound {
                    OptionalType::Some(bound) => Some(rebound(&packs, &evaluator, *bound)),
                    OptionalType::Absent => None,
                };
                let bounds = dyn_cast::<TraitType>(ctx, param.input);
                let body = ParamTypeBody::Binder {
                    binder: slot.clone(),
                    bounds: bounds.map_or_else(Vec::new, |bounds| bounds.0.clone()),
                    callable_bound,
                    trait_param: None,
                };
                let ty = ParamType::get(ctx, body).into();
                if param.is_variadic() {
                    packs.0.insert((owner.to_string(), place), ty);
                    evaluator.set_decl_binding(owner, place, read(PayloadNode::DeclRef(slot)));
                } else {
                    evaluator.set_type_binding(ctx, (owner, place), ty);
                }
            }
            DeclExtra::Value { .. } => {
                let node = PayloadNode::IndexRef { depth: 0, index };
                evaluator.set_decl_binding(owner, place, read(node));
            }
            DeclExtra::Origin { .. } => {}
        }
    }
    rebound(&packs, &evaluator, contract.body)
}

/// `value` with the origins of the types it is or lists erased.
fn erased_value(ctx: &Context, value: &PayloadValue) -> PayloadValue {
    match value {
        PayloadValue::Type(ty) => PayloadValue::Type(erase_origins(ctx, *ty)),
        PayloadValue::Tuple(elements) => PayloadValue::Tuple(
            elements
                .iter()
                .map(|element| erased_value(ctx, element))
                .collect(),
        ),
        value => value.clone(),
    }
}

/// Whether a function is applied in `key`.
fn applies(ctx: &Context, key: ParamKey) -> bool {
    let node = &key.get(ctx).node;
    matches!(node, PayloadNode::Apply { .. })
        || node.operands().into_iter().any(|part| applies(ctx, part))
}

#[cfg(test)]
mod tests;
