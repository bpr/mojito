//! A parameter list while a declaration's parameters are read, upstream's
//! `TypeCheckedParamList` (`Signatures.h`).
//!
//! Upstream appends each parameter to the arrays its generator type is made of
//! as it checks it, so a later parameter reads the real one. The arrays here are
//! a [`GeneratorType`]'s own, over nothing until [`ParamList::over`].
//!
//! A parameter is named by its declaration and slot, where upstream names one by
//! its name until the signature closes and its position after. So one that
//! another is placed ahead of moves, with every reference to it.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::lang_items::LangItem;

use super::declared_params::{Clauses, DeclaredParam, DeclaredParams};
use super::param::generator::{closed, declared_type, retaining, signature_of};
use super::param::renaming::{Identity, Renamed, Renaming};
use super::pog::{
    BodyConstraint, ConstraintKey, ConstraintOwner, DeclExtra, OptionalBinder, OptionalNumber,
    OptionalType, PassingKind, PogDefault, PogList, PogMetadata, VariadicKind,
};
use super::types::{GeneratorType, NoneType, ParamListType};
use crate::kgen::param::binder::{ParamId, ParamRef};
use crate::kgen::param::error::ParamError;
use crate::lit::application::application;
use crate::lit::types::TraitType;
use crate::types::PayloadTyArg;

/// One parameter as its declaration spells it.
#[derive(Clone, Debug)]
pub struct Parameter {
    pub input: TypeHandle,
    pub pog: PogMetadata,
    pub decl: DeclExtra,
}

impl Parameter {
    /// The type parameter `binder` of the traits `bounds`.
    pub fn of_type(ctx: &Context, binder: &ParamRef, bounds: Vec<String>) -> Self {
        let (owner, slot) = identity(&binder.id);
        Self {
            input: TraitType::get(ctx, bounds).into(),
            pog: spelled(&binder.name),
            decl: DeclExtra::Type {
                owner,
                slot,
                trait_param: OptionalBinder::Absent,
                callable_bound: OptionalType::Absent,
            },
        }
    }

    /// The value parameter `binder` of the type `ty`.
    pub fn of_value(binder: &ParamRef, ty: TypeHandle) -> Self {
        let (owner, slot) = identity(&binder.id);
        Self {
            input: ty,
            pog: spelled(&binder.name),
            decl: DeclExtra::Value { owner, slot },
        }
    }

    /// The origin parameter `binder` of the type `ty`, an `!lit.origin` or a
    /// `!lit.origin_set`, which a signature names by the number `origin`.
    pub fn of_origin(binder: &ParamRef, ty: TypeHandle, origin: u32) -> Self {
        let (owner, slot) = identity(&binder.id);
        Self {
            input: ty,
            pog: spelled(&binder.name),
            decl: DeclExtra::Origin {
                owner,
                slot,
                origin,
                lit: false,
                mlir_origin: OptionalNumber::Absent,
            },
        }
    }

    /// The parameter `param` is, to be declared in another list.
    pub fn of(param: &DeclaredParam<'_>) -> Self {
        Self {
            input: param.input,
            pog: param.pog.clone(),
            decl: param.decl.clone(),
        }
    }

    /// The same, passed as `passing`.
    #[must_use]
    pub const fn passed(mut self, passing: PassingKind) -> Self {
        self.pog.passing = passing;
        self
    }

    /// The parameter as a list holds it.
    pub const fn declared(&self) -> DeclaredParam<'_> {
        DeclaredParam {
            input: self.input,
            decl: &self.decl,
            pog: &self.pog,
            is_mutability: false,
            clauses: Clauses { list: &[], at: 0 },
        }
    }
}

/// A parameter list under construction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamList(GeneratorType);

impl ParamList {
    /// The list of no parameters.
    pub fn new(ctx: &Context) -> Self {
        Self(GeneratorType {
            inputs: Vec::new(),
            body: NoneType::get(ctx).into(),
            params: PogList {
                pogs: Vec::new(),
                body_constraints: Vec::new(),
            },
            decls: Vec::new(),
        })
    }

    /// The list `generator` declares, to be added to or edited.
    pub fn of(generator: &GeneratorType) -> Self {
        Self(generator.clone())
    }

    /// The list a declaration holds as `list` ([`Self::finish`]), to be added to
    /// or edited; the empty one for a type that is no generator's.
    pub fn held(ctx: &Context, list: TypeHandle) -> Self {
        signature_of(ctx, list).map_or_else(|| Self::new(ctx), Self)
    }

    pub const fn len(&self) -> usize {
        self.0.decls.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.0.decls.is_empty()
    }

    /// The parameters declared so far.
    pub fn params(&self, ctx: &Context) -> DeclaredParams<'_> {
        DeclaredParams::new(ctx, &self.0)
    }

    /// The generator the list is so far.
    pub const fn generator(&self) -> &GeneratorType {
        &self.0
    }

    /// The generator type over nothing that holds the list, as a declaration
    /// table does.
    pub fn finish(self, ctx: &Context) -> TypeHandle {
        declared_type(ctx, self.0)
    }

    /// The generator type of the list over `body`.
    pub fn over(self, ctx: &Context, body: TypeHandle) -> TypeHandle {
        declared_type(ctx, GeneratorType { body, ..self.0 })
    }

    /// The generator type a `def[...]` contract or a `__generator_type[...]`
    /// writes over `body`, which no declaration owns ([`closed`]).
    pub fn closed_over(self, ctx: &Context, body: TypeHandle) -> TypeHandle {
        declared_type(ctx, closed(ctx, GeneratorType { body, ..self.0 }))
    }

    /// Declare `parameter` after the others.
    pub fn declare(&mut self, parameter: Parameter) {
        self.insert(self.len(), parameter);
    }

    /// Declare `parameter` in place of the one at `at`.
    pub fn redeclare(&mut self, at: usize, parameter: Parameter) {
        self.remove(at);
        self.insert(at, parameter);
    }

    /// Declare the pack at `at` as upstream's `typeCheckVariadicParams` does.
    ///
    /// The list holds it as its declaration spells it: a value pack (`*vs: T`)
    /// a value of the type `T`, and a type pack (`*Ts: Tr`) a type of the
    /// bounds `Tr`. Two parameters take its place:
    ///
    /// - Its implicit infer-only list, `vs.values: KGENParamList[T]` or
    ///   `Ts.values: KGENParamList[Tr]`, inserted after the leading infer-only
    ///   parameters as `addImplicitTypeParams(append=false)` inserts one.
    /// - Its visible parameter, `vs: ParameterList[T, vs.values]` or `Ts:
    ///   TypeList[Tr, Ts.values]`, whose `Tr` is `trait_value`.
    ///
    /// Each parameter after the list moves up a slot, as does every reference
    /// to one. Returns each moved parameter's old identity with its new one.
    /// Any other parameter at `at` is kept.
    pub fn place_pack(
        &mut self,
        ctx: &Context,
        at: usize,
        trait_value: &PayloadTyArg,
    ) -> Result<Vec<(ParamId, ParamId)>, ParamError> {
        let list = &self.0;
        let type_pack = match &list.decls[at] {
            _ if list.params.pogs[at].variadic == VariadicKind::NotVararg => return Ok(Vec::new()),
            DeclExtra::Type { .. } => true,
            DeclExtra::Value { .. } => false,
            DeclExtra::Origin { .. } => return Ok(Vec::new()),
        };
        let owner = list.decls[at].id().0.to_string();
        let position = (list.params.pogs[..at].iter())
            .take_while(|pog| pog.passing == PassingKind::Inferred)
            .count();
        // A type pack is its list, and a value pack its visible parameter.
        let moved_slot = |slot: usize| {
            let slot = if slot < position {
                slot
            } else if type_pack && slot == at {
                position
            } else {
                slot + 1
            };
            (owner.clone(), slot as u64)
        };
        let moves: Vec<(Identity, Identity)> = (list.decls.iter().enumerate())
            .map(|(slot, decl)| {
                let (owner, own) = decl.id();
                ((owner.to_string(), own), moved_slot(slot))
            })
            .collect();
        let renaming = Renaming::new(
            (moves.iter()).map(|(old, new)| (old.clone(), Renamed::Declared(new.clone()))),
        );
        let trait_value = renaming.argument(ctx, trait_value)?;
        self.0 = renaming.signature(ctx, list)?;
        for (decl, (_, new)) in self.0.decls.iter_mut().zip(&moves) {
            decl.set_id(new.clone());
        }
        // A clause of the pack is its list's when it is a type pack's.
        self.move_clauses(|declaration| {
            if type_pack && declaration == at {
                position
            } else if declaration < position {
                declaration
            } else {
                declaration + 1
            }
        });
        let Parameter { input, pog, decl } = self.remove(at);
        let name = pog.name.trim_start_matches('*');
        let list_name = format!("{name}.values");
        let visible_id = ParamRef {
            id: ParamId::new(&owner, at + 1),
            name: pog.name.as_str().into(),
        };
        let (list, visible, symbol, first) = if type_pack {
            let list = Parameter {
                input,
                pog: PogMetadata {
                    name: list_name,
                    passing: PassingKind::Inferred,
                    ..pog
                },
                decl,
            };
            let mut visible = Parameter::of_value(&visible_id, input);
            visible.pog.variadic = VariadicKind::PosVararg;
            (list, visible, LangItem::TypeList, trait_value)
        } else {
            let list_id = ParamRef {
                id: ParamId::new(&owner, position),
                name: list_name.into(),
            };
            let list = Parameter::of_value(&list_id, ParamListType::get(ctx, input).into())
                .passed(PassingKind::Inferred);
            let visible = Parameter { input, pog, decl };
            let element = PayloadTyArg::Ty(input);
            (list, visible, LangItem::ParameterList, element)
        };
        let read = PayloadTyArg::Val(list.declared().read(ctx));
        let input = application(ctx, symbol.linked(), vec![first, read]);
        self.insert(at, Parameter { input, ..visible });
        self.insert(position, list);
        Ok((moves.into_iter())
            .filter(|(old, new)| old != new)
            .map(|(old, new)| (param_id(&old), param_id(&new)))
            .collect())
    }

    /// Add the trailing `where` clause `clause` to the last parameter a call
    /// binds by position ([`DeclaredParam::is_argument`]); whether there is one.
    pub fn declare_clause(&mut self, ctx: &Context, clause: ConstraintKey) -> bool {
        let last = (self.params(ctx).params().iter()).rposition(DeclaredParam::is_argument);
        last.map(|last| self.constrain(last, clause)).is_some()
    }

    /// Add the trailing `where` clause `clause` of a generator, evaluated with
    /// its whole list bound, to its last type or value parameter, an origin's
    /// `mut=` one included; whether there is one.
    pub fn declare_generator_clause(&mut self, clause: ConstraintKey) -> bool {
        let last =
            (self.0.decls.iter()).rposition(|decl| !matches!(decl, DeclExtra::Origin { .. }));
        last.map(|last| self.constrain(last, clause)).is_some()
    }

    /// Add the `where` clause `clause` to the parameter at `at`, after its own.
    pub fn constrain(&mut self, at: usize, clause: ConstraintKey) {
        let decl = ConstraintOwner::Decl(at as u64);
        let clauses = &mut self.0.params.body_constraints;
        let after = clauses
            .iter()
            .rposition(|held| clause_position(held) <= at)
            .map_or(0, |last| last + 1);
        clauses.insert(
            after,
            BodyConstraint {
                decl,
                constraint: clause,
            },
        );
    }

    /// Bind each reference that no declaration binds yet
    /// ([`ParamRef::unbound`]) to the parameter of its spelling.
    ///
    /// An origin's `mut=` names any parameter of the list. A `where` clause and
    /// a callable default name those a call binds by position alone.
    pub fn bind_names(&mut self, ctx: &Context) -> Result<(), ParamError> {
        let params = self.params(ctx);
        let scope = |every: bool| {
            let mut named: Vec<(Identity, Renamed)> = Vec::new();
            for param in params.params() {
                let spelling = param.pog.name.trim_start_matches('*');
                let unbound = identity(&ParamRef::unbound(spelling).id);
                if !(every || param.is_argument()) || named.iter().any(|(id, _)| *id == unbound) {
                    continue;
                }
                // A type pack's name reads its list.
                let id = param
                    .pack_list(ctx)
                    .filter(|_| param.is_visible_type_pack(ctx))
                    .map_or_else(
                        || (param.id().0.to_string(), param.id().1),
                        |list| (list.owner, list.slot),
                    );
                named.push((unbound, Renamed::Declared(id)));
            }
            Renaming::new(named)
        };
        let (every, arguments) = (scope(true), scope(false));
        let mut bound = self.0.clone();
        for body in &mut bound.params.body_constraints {
            body.constraint = arguments.constraint(ctx, body.constraint)?;
        }
        for (at, decl) in self.0.decls.iter().enumerate() {
            let default = &mut bound.params.pogs[at].default;
            match decl {
                DeclExtra::Origin { .. } => bound.inputs[at] = every.ty(ctx, bound.inputs[at])?,
                _ if let PogDefault::Callable(callable) = default => {
                    *callable = arguments.callable_default(ctx, *callable)?;
                }
                _ => {}
            }
        }
        self.0 = bound;
        Ok(())
    }

    /// Number each origin parameter past `count` of an enclosing list.
    pub fn number_origins_past(&mut self, count: usize) {
        let past = |id: u32| id.saturating_add(u32::try_from(count).unwrap_or(u32::MAX));
        for decl in &mut self.0.decls {
            if let DeclExtra::Origin {
                origin,
                mlir_origin,
                ..
            } = decl
            {
                *origin = past(*origin);
                if let OptionalNumber::Some(raw) = mlir_origin {
                    *raw = past(*raw);
                }
            }
        }
    }

    /// Declare every parameter of `list` after the others, as it stands there.
    pub fn extend(&mut self, list: &GeneratorType) {
        let count = self.len() as u64;
        self.0.inputs.extend(list.inputs.iter().copied());
        self.0.decls.extend(list.decls.iter().cloned());
        self.0.params.pogs.extend(list.params.pogs.iter().cloned());
        let clauses = list.params.body_constraints.iter().map(|held| {
            let mut held = held.clone();
            if let ConstraintOwner::Decl(at) = &mut held.decl {
                *at += count;
            }
            held
        });
        self.0.params.body_constraints.extend(clauses);
    }

    /// The parameters `keep` holds for alone.
    #[must_use]
    pub fn filtered<'l>(
        &'l self,
        ctx: &Context,
        mut keep: impl FnMut(&DeclaredParam<'l>) -> bool,
    ) -> Self {
        let kept: Vec<usize> = (self.params(ctx).params().iter().enumerate())
            .filter(|(_, param)| keep(param))
            .map(|(at, _)| at)
            .collect();
        Self(retaining(&self.0, &kept))
    }

    /// Each parameter owned by the declaration `owner` instead, in the slot it
    /// had, with the renaming that moves a reference to one.
    ///
    /// Upstream renames a trait function's parameters into the wrapper a
    /// conformer gets for its default this way
    /// (`replaceIndexRefsWithNamedRefs`).
    pub fn owned_by(&self, ctx: &Context, owner: &str) -> Result<(Self, Renaming), ParamError> {
        self.moved(ctx, |_, slot| (owner.to_string(), slot))
    }

    /// Each parameter owned by the declaration `owner` instead, in the slot of
    /// its position, as a function declares the parameters of the declarations
    /// it is moved out of. A reference to one is moved with it.
    pub fn owned_at(&self, ctx: &Context, owner: &str) -> Result<Self, ParamError> {
        self.moved(ctx, |position, _| (owner.to_string(), position))
            .map(|(owned, _)| owned)
    }

    /// Each parameter at the identity `moved` gives its position and its slot,
    /// with the renaming that moves a reference to one.
    fn moved(
        &self,
        ctx: &Context,
        moved: impl Fn(u64, u64) -> Identity,
    ) -> Result<(Self, Renaming), ParamError> {
        let moved: Vec<Identity> = (self.0.decls.iter().zip(0..))
            .map(|(decl, position)| moved(position, decl.id().1))
            .collect();
        let renaming = Renaming::new(self.0.decls.iter().zip(&moved).map(|(decl, moved)| {
            let (owner, slot) = decl.id();
            ((owner.to_string(), slot), Renamed::Declared(moved.clone()))
        }));
        let mut owned = renaming.signature(ctx, &self.0)?;
        for (decl, moved) in owned.decls.iter_mut().zip(moved) {
            decl.set_id(moved);
        }
        Ok((Self(owned), renaming))
    }

    fn insert(&mut self, at: usize, parameter: Parameter) {
        let Parameter { input, pog, decl } = parameter;
        self.0.inputs.insert(at, input);
        self.0.params.pogs.insert(at, pog);
        self.0.decls.insert(at, decl);
    }

    fn remove(&mut self, at: usize) -> Parameter {
        Parameter {
            input: self.0.inputs.remove(at),
            pog: self.0.params.pogs.remove(at),
            decl: self.0.decls.remove(at),
        }
    }

    /// Give each `where` clause of the parameter at a position to the one at
    /// `moved` of it, the clauses in the order of their parameters.
    fn move_clauses(&mut self, moved: impl Fn(usize) -> usize) {
        let clauses = &mut self.0.params.body_constraints;
        for held in clauses.iter_mut() {
            if let ConstraintOwner::Decl(at) = &mut held.decl {
                *at = moved(*at as usize) as u64;
            }
        }
        clauses.sort_by_key(clause_position);
    }
}

fn spelled(name: &str) -> PogMetadata {
    PogMetadata {
        name: name.to_string(),
        passing: PassingKind::PosOrKw,
        variadic: VariadicKind::NotVararg,
        default: PogDefault::Absent,
    }
}

fn identity(id: &ParamId) -> Identity {
    (id.owner.to_string(), id.slot as u64)
}

fn param_id((owner, slot): &Identity) -> ParamId {
    ParamId::new(owner, *slot as usize)
}

/// The position of the parameter `held` is a clause of, the function's own
/// after every one.
const fn clause_position(held: &BodyConstraint) -> usize {
    match held.decl {
        ConstraintOwner::Decl(at) => at as usize,
        ConstraintOwner::Function => usize::MAX,
    }
}

#[cfg(test)]
mod tests;
