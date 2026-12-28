//! Symbol uses: which of a program's symbols a value names, after MLIR's
//! `SymbolTable::getSymbolUses`, which walks every attribute and type an
//! operation holds, nested, and visits its `SymbolRefAttr`s.
//!
//! Every field that refers to a function or a struct (a struct type, a
//! function constant, a compile-time application, a default's evaluator, a
//! witness's requirement) is one [`References`] visits as it walks a type, a
//! parameter, or a value, so a spelling that is a symbol of the table is a use
//! of it there alone. A local, a field, a keyword, or a literal that spells a
//! symbol is no reference, so it keeps nothing live. Neither is a parameter's
//! binder, which names the declaration that owns it, or the function a function
//! type's argument takes its default from ([`PogDefault::Declared`]), which
//! says whose default it is.

use std::cell::RefCell;
use std::collections::HashSet;

use pliron::context::Context;
use pliron::op::Op;
use pliron::r#type::TypeHandle;
use pliron::utils::table::HMap;

use mojito_types::param_expr::ParamError;

use crate::attr_type_walker::HeldPart;
use crate::kgen::module::Callee;
use crate::kgen::ops::Signature;
use crate::kgen::param::value::PayloadValue;
use crate::kgen::param::{ParamKey, PayloadNode};
use crate::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use crate::kgen::pog::{
    ArgDefaultKey, ArgDefaultPayload, CallableDefaultKey, CallableDefaultPayload, OptionalType,
    PogDefault,
};
use crate::kgen::types::GeneratorType;
use crate::kgen::utils::{function, mentions};
use crate::lit::structs::StructDeclOp;
use crate::lit::traits::TraitDeclOp;
use crate::lit::type_decl_info::instance_symbol;
use crate::lit::types::StructType;
use crate::types::{PayloadTyArg, dyn_cast};

/// A program's symbols, by name, and the uses a walk finds of them: MLIR's
/// `SymbolTable` over a program's ops.
pub struct SymbolTable<'t> {
    names: HashSet<&'t str>,
    /// Bit `n` is set when some name is `n` bytes long, bit 127 for every
    /// longer one, so most strings are rejected before they are hashed.
    lengths: u128,
    /// The uses each type walked so far holds, which many registers and
    /// slots share.
    types: HMap<TypeHandle, Vec<&'t str>>,
}

impl<'t> SymbolTable<'t> {
    pub fn new(names: impl IntoIterator<Item = &'t str>) -> Self {
        let names: HashSet<_> = names.into_iter().collect();
        let lengths = names
            .iter()
            .fold(0, |lengths, name| lengths | length_bit(name));
        Self {
            names,
            lengths,
            types: HMap::default(),
        }
    }

    /// The symbols the part `part` of an op's attributes names: the one a
    /// symbol or a witness's requirement is, and those its types,
    /// parameters, and values refer to.
    pub fn part_uses(&self, ctx: &Context, part: &HeldPart) -> Result<Vec<&'t str>, ParamError> {
        let uses = RefCell::new(Vec::new());
        part.walk(&mut Replacing::new(ctx, &self.references(&uses)))?;
        let mut uses = uses.into_inner();
        uses.extend(match part {
            HeldPart::Symbol(symbol) => self.lookup(symbol),
            HeldPart::Witness(witness) => self.lookup(&witness.witness_name),
            _ => None,
        });
        Ok(uses)
    }

    /// The symbols the declaration of `callee` names: those its signature and
    /// the `comptime for` indices it is declared under refer to, and those
    /// its arguments' defaults run.
    pub fn callee_uses(&self, ctx: &Context, callee: &Callee) -> Result<Vec<&'t str>, ParamError> {
        let mut uses = self.signature_uses(ctx, callee.signature)?;
        uses.extend(self.argument_uses(ctx, &PayloadTyArg::Ty(callee.region_binders))?);
        Ok(uses)
    }

    /// The symbols the struct declaration `op` names: in its parameters, its
    /// members of its own, and the conditions of its conformances, and in the
    /// types of its fields, as a body's register types name theirs, so a
    /// field's closed `SIMD` keeps its member table.
    ///
    /// Its member table and its witnesses name the functions it defines, which
    /// are no uses.
    pub fn struct_uses(
        &mut self,
        ctx: &Context,
        op: StructDeclOp,
    ) -> Result<Vec<&'t str>, ParamError> {
        let uses = RefCell::new(Vec::new());
        {
            let references = self.references(&uses);
            let mut walk = Replacing::new(ctx, &references);
            if let Some(params) = op.params(ctx) {
                walk.ty(params)?;
            }
            for alias in op.aliases(ctx) {
                if let Some(ty) = alias.type_value(ctx) {
                    walk.ty(ty)?;
                } else if let Some(value) = alias.param_value(ctx) {
                    walk.param(value.0)?;
                }
            }
            let (types, values) = op.parameterized_members(ctx);
            for member in types {
                walk.ty(member.template)?;
            }
            for member in values {
                walk.ty(member.params)?;
                walk.param(member.body)?;
            }
            let declared = op.declared_conformances(ctx).into_iter();
            let synthesized = op.conformances(ctx).into_iter();
            let conditions = declared
                .map(|(_, conditions)| conditions)
                .chain(synthesized.filter_map(|table| Some(table.conditions(ctx)?.0)));
            for condition in conditions.flatten() {
                walk.constraint(condition)?;
            }
        }
        let mut uses = uses.into_inner();
        for (_, ty) in op.fields(ctx) {
            uses.extend(self.type_uses(ctx, ty)?);
        }
        Ok(uses)
    }

    /// The symbols the trait declaration `op` names: in its parameters, and in
    /// each requirement's signature and defaults.
    ///
    /// Its parents and its requirements' dispatch symbols name no function or
    /// struct.
    pub fn trait_uses(&self, ctx: &Context, op: TraitDeclOp) -> Result<Vec<&'t str>, ParamError> {
        let mut uses = Vec::new();
        if let Some(params) = op.params(ctx) {
            uses.extend(self.argument_uses(ctx, &PayloadTyArg::Ty(params))?);
        }
        for requirement in op.requirements(ctx) {
            let signature = Signature::of(ctx, requirement.get_operation())
                .map_err(|error| ParamError::Unsupported(error.to_string()))?;
            uses.extend(self.signature_uses(ctx, signature.func_type_generator)?);
        }
        Ok(uses)
    }

    /// The symbols the type `ty` of a value names, walked once per table: its
    /// references, and the member tables its closed instances declare.
    pub fn type_uses(&mut self, ctx: &Context, ty: TypeHandle) -> Result<&[&'t str], ParamError> {
        if !self.types.contains_key(&ty) {
            let mut uses = self.argument_uses(ctx, &PayloadTyArg::Ty(ty))?;
            uses.extend(self.member_table_uses(ctx, ty));
            self.types.insert(ty, uses);
        }
        Ok(&self.types[&ty])
    }

    /// The symbols the type, value, or origin `argument` of an attribute
    /// refers to.
    pub fn argument_uses(
        &self,
        ctx: &Context,
        argument: &PayloadTyArg,
    ) -> Result<Vec<&'t str>, ParamError> {
        let uses = RefCell::new(Vec::new());
        Replacing::new(ctx, &self.references(&uses)).ty_arg(argument)?;
        Ok(uses.into_inner())
    }

    /// The table's symbol `name`, when it holds one.
    pub fn lookup(&self, name: &str) -> Option<&'t str> {
        if self.lengths & length_bit(name) == 0 {
            return None;
        }
        self.names.get(name).copied()
    }

    /// The symbols the function signature `signature` refers to, and those its
    /// arguments' defaults run.
    fn signature_uses(
        &self,
        ctx: &Context,
        signature: TypeHandle,
    ) -> Result<Vec<&'t str>, ParamError> {
        let uses = RefCell::new(Vec::new());
        {
            let references = self.references(&uses);
            let mut walk = Replacing::new(ctx, &references);
            walk.ty(signature)?;
            for pog in function(ctx, signature).map_or_default(|func| func.args.pogs) {
                if let PogDefault::Argument(default) = pog.default {
                    references.argument_default(&mut walk, default)?;
                }
            }
        }
        Ok(uses.into_inner())
    }

    /// The visitor that adds to `uses` each symbol of the table it meets.
    fn references<'v>(&'v self, uses: &'v RefCell<Vec<&'t str>>) -> References<impl Fn(&str) + 'v> {
        References(|symbol: &str| uses.borrow_mut().extend(self.lookup(symbol)))
    }

    /// The declarations the closed `SIMD` types and the string literals of
    /// known text in `ty` have of their own ([`instance_symbol`]), which no
    /// reference in it spells.
    fn member_table_uses(&self, ctx: &Context, ty: TypeHandle) -> Vec<&'t str> {
        let tables = RefCell::new(Vec::new());
        mentions(ctx, ty, &|nested| {
            let name = instance_symbol(ctx, nested);
            tables
                .borrow_mut()
                .extend(name.and_then(|name| self.lookup(&name)));
            false
        });
        tables.into_inner()
    }
}

/// The walk of a type or parameter's symbol references, after
/// `AttrTypeWalker` visiting `SymbolRefAttr`s, each given to its visitor.
///
/// They are a struct type's and value's declaration, a function constant's
/// and an application's function, and a callable parameter's default. It
/// replaces nothing.
pub struct References<F>(pub F);

impl<F: Fn(&str)> References<F> {
    fn refer(&self, symbol: &str) {
        (self.0)(symbol);
    }

    fn callable_default(&self, ctx: &Context, default: CallableDefaultKey) {
        match default.get(ctx) {
            CallableDefaultPayload::Symbol { symbol, .. } => self.refer(symbol),
            CallableDefaultPayload::Parameter(_) => {}
            CallableDefaultPayload::If {
                then_value,
                else_value,
                ..
            } => {
                self.callable_default(ctx, *then_value);
                self.callable_default(ctx, *else_value);
            }
        }
    }

    /// Visit the functions `default`, an argument's in a declaration, runs,
    /// and what it runs them at.
    fn argument_default(
        &self,
        walk: &mut Replacing<'_, Self>,
        default: ArgDefaultKey,
    ) -> Result<(), ParamError> {
        let arguments = match default.get(walk.context()) {
            ArgDefaultPayload::Construct {
                target,
                arg,
                parameter,
                arguments,
            } => {
                self.refer(target);
                if let OptionalType::Some(parameter) = parameter {
                    walk.ty(*parameter)?;
                }
                self.argument_default(walk, *arg)?;
                arguments
            }
            ArgDefaultPayload::Evaluate {
                function,
                arguments,
            } => {
                self.refer(function);
                arguments
            }
            ArgDefaultPayload::Int(_)
            | ArgDefaultPayload::Float(_)
            | ArgDefaultPayload::Bool(_)
            | ArgDefaultPayload::String(_)
            | ArgDefaultPayload::None => return Ok(()),
        };
        arguments
            .iter()
            .try_for_each(|argument| walk.ty_arg(argument).map(|_| ()))
    }
}

impl<F: Fn(&str)> ParameterReplacer for References<F> {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        if let Some(applied) = dyn_cast::<StructType>(ctx, ty) {
            self.refer(&applied.symbol);
        } else if let Some(generator) = dyn_cast::<GeneratorType>(ctx, ty) {
            for pog in &generator.params.pogs {
                if let PogDefault::Callable(default) = &pog.default {
                    self.callable_default(ctx, *default);
                }
            }
        }
        Ok(None)
    }

    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        if let PayloadNode::Apply { function, .. } = &key.get(walk.context()).node {
            self.refer(function);
        }
        Ok(None)
    }

    fn try_replace_value(
        &self,
        _: &mut Replacing<'_, Self>,
        value: &PayloadValue,
    ) -> Replaced<PayloadValue> {
        match value {
            PayloadValue::FuncSymbol { symbol, .. } => self.refer(symbol),
            PayloadValue::Struct { name, .. } => self.refer(name),
            _ => {}
        }
        Ok(None)
    }
}

/// The bit of [`SymbolTable::lengths`] a name of `name`'s length sets.
const fn length_bit(name: &str) -> u128 {
    let length = if name.len() < 127 { name.len() } else { 127 };
    1 << length
}
