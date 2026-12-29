//! The checked declaration metadata of a lowered program.
//!
//! Each struct and callable's resolved signature, which the ops' signatures
//! are built from, a backend consumes, and a package records once per
//! declaration, with the parts one is made of: a struct's conformances and
//! its explicit-destruction obligation, a parameter's constant default, and a
//! callable's loan-transfer effects.

use crate::kgen::param::PayloadBinder;
use crate::kgen::param_list::Parameter;
use crate::kgen::types::{ParamType, ParamTypeBody};
use mojito_ast::ast::{ArgConvention, CONTEXTUAL_SENTINEL, Decorator, Expr, ExprKind, PrefixOp};
use mojito_ast::call::{CallLayout, LayoutSlot};
use mojito_common::error::TypeError;
use mojito_symbol::symbol::{
    OverloadFamily, OverloadSets, SignatureKey, TRAIT_DISPATCH, method_symbol, overload_family,
    split_method_symbol,
};
use mojito_types::origin::{Mutability, Origin, OriginParamId, RefTy};
use mojito_types::param_expr::{ParamExpr, ParamRef};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    ApplicationArgument, GenericConstraint, ParamDecl, Ty, TyArg, TyKind, substitute_origin_params,
};
use pliron::context::Context;
use pliron::r#type::TypeHandle;
use std::collections::HashMap;
use std::sync::LazyLock;

/// A package stores each one as a bytecode record, its sets and maps
/// written sorted, so equal declarations encode equal bytes.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StructDeclaration {
    /// A package record leaves it to its declaration's directory row, so
    /// no other encoding may rely on it.
    #[serde(skip)]
    pub name: String,
    /// The dotted path of the module that declares the struct
    /// (`std.collections.list`, an entry module's file stem), which
    /// qualifies its name in `reflect[T].name()`.
    pub module: String,
    pub fields: Vec<(String, Ty)>,
    pub param_decls: Vec<ParamDecl>,
    /// The struct's named destructors (`deinit self` methods), beside
    /// whether each raises.
    #[serde(serialize_with = "sorted_map")]
    pub explicit_destructors: HashMap<String, bool>,
    /// The inherited trait defaults one of the struct's own members
    /// provides, each method name and declared arity, in the order they
    /// are reached: the stubs upstream's struct declares for its defaults
    /// and drops once its signatures resolve, which its methods' overload
    /// sets count ([`declared_overloads`]).
    #[serde(default)]
    pub provided_defaults: Vec<(String, usize)>,
    /// The struct's explicit-destruction obligation, when it is not
    /// `Deinitable`.
    pub explicit_destroy: Option<ExplicitDestroyObligation>,
    /// The struct's synthesized answer for each lifecycle trait and
    /// `IsTrivially*` spelling (`mojito_types::conformance::LIFECYCLE_TRAITS`),
    /// sorted by trait: an instance conforms when its arguments satisfy any
    /// of the row's conditions. A concrete instance's rows are decided, so
    /// each holds `Bool(true)` or nothing.
    pub conformances: Vec<StructConformance>,
    /// The struct's declared conformances, in declaration order, each with
    /// its condition (`Bool(true)` when it states none). A conformance to
    /// any other trait is decided from them when a clause asks it, by
    /// `mojito_types::conformance::struct_trait_rule`. A concrete
    /// instance's are decided, likewise.
    pub declared: Vec<StructConformance>,
    /// Whether the struct declares `RegisterPassable` or
    /// `TrivialRegisterPassable` with no condition, directly or through a
    /// refining trait: upstream's declaration-level register-passability,
    /// by which `LowerKGENToLLVM` holds a one-field struct as its field
    /// (`Declarations::register_field`). It is decided on the template,
    /// before the elaborator decides an instance's conditional
    /// [`Self::declared`] rows, and every instance keeps the template's
    /// answer.
    pub register_passable: bool,
    /// Whether the struct carries `@__transparent_wrapper`, which the
    /// check admits only on a struct of one field that declares
    /// `RegisterPassable` unconditionally: upstream's `LowerLIT` replaces
    /// such a struct by its field (`SingletonTypeHelper`), so creating one
    /// and reading its field are no operation in the body the inliner
    /// prices.
    #[serde(default)]
    pub transparent_wrapper: bool,
    /// The struct's unparameterized associated types (`Element` of `List`),
    /// sorted by member, each over the struct's own binders: the elaborator
    /// solves `C.Element` from them once `C` is bound to an instance, so
    /// elaborated ops carry none. Members with parameters of their own are
    /// [`Self::parameterized_associated_types`].
    pub associated_types: Vec<(String, Ty)>,
    /// The struct's parameterized associated types (`IteratorType[o]` of
    /// `List`), sorted by member: the elaborator answers
    /// `C.IteratorType[origin_of(xs)]` from them once `C` is bound to an
    /// instance, so elaborated ops carry none.
    pub parameterized_associated_types: Vec<ParameterizedAssociatedType>,
    /// The struct's compile-time value members (`K` of `comptime K = 7`),
    /// sorted by member, each a parameter expression over the struct's own
    /// binders: the elaborator answers `T.K` from them once `T` is bound to an
    /// instance, so elaborated ops carry none.
    pub associated_values: Vec<(String, ParamExpr)>,
    /// The struct's parameterized compile-time value members (`get` of
    /// `comptime get[idx: Int]: Int = Self.values[idx]`), sorted by member:
    /// the elaborator answers `T.get[0]` from them once `T` is bound to an
    /// instance, so elaborated ops carry none.
    pub parameterized_associated_values: Vec<ParameterizedAssociatedValue>,
    /// The symbols of the members the struct owns that a backend finds
    /// from a value's type, sorted by key, as upstream's struct nests its
    /// member functions: in a template, the lifecycle members it declares
    /// (its destructor, copy, and move constructors); in a concrete struct,
    /// every full instance of a lifecycle member, other special method, or
    /// trait requirement (`KgenModule::reached_from_type`) the
    /// elaborator made for it, as upstream's witness tables name a
    /// conformance's members. The generator a call names without its unused
    /// arguments (`_REMOVED_ARG`) is no entry: no backend reaches it from
    /// the type. A drop, copy, move, display, hash, or other
    /// type-reached dispatch of a value finds the member it runs here,
    /// never by composing a name from the value's type, and
    /// `eliminate-duplicate-functions` points an entry at the instance a
    /// merged member became.
    pub members: Vec<StructMember>,
    /// The witness table of each conformance the struct declares to a
    /// trait with method requirements, sorted by trait. `Copyable`'s
    /// records its `copy` default alone: `__copyinit__` stays lifecycle
    /// synthesis.
    ///
    /// Upstream's struct conformance carries its witness table: a call
    /// through a bound whose receiver a substitution or the elaborator made
    /// this struct names the member the table records for its requirement.
    /// A template carries
    /// them; an elaborated instance carries none, its [`Self::members`]
    /// naming the instances.
    pub witness_tables: Vec<WitnessTable>,
}

/// An associated type with parameters of its own (`comptime
/// IteratorType[mut: Bool, //, o: Origin[mut=mut]] = _ListIter[Self.T, o]`):
/// its template over the struct's binders and its own.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ParameterizedAssociatedType {
    pub name: String,
    /// Every parameter the member declares, its infer-only `mut=` binders
    /// included, in declaration order, as upstream's application carries
    /// its whole list.
    pub params: Vec<AssociatedParameter>,
    pub template: Ty,
}

/// What [`StructDeclaration::associated_member`] finds.
///
/// It is the member's template with every origin it binds substituted,
/// and its type and value parameters beside the application's arguments,
/// which the caller binds with the struct's own parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssociatedMember {
    pub template: Ty,
    pub types: Vec<(ParamRef, Ty)>,
    pub values: Vec<(ParamRef, ParamExpr)>,
}

/// Why [`StructDeclaration::associated_member`] cannot apply a member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssociatedLookupError {
    /// An argument whose kind is not its parameter's.
    Mismatch,
}

/// A compile-time value member with parameters of its own, upstream's
/// generator.
///
/// `comptime get[idx: Int]: Int = Self.values[idx]` is its body over the
/// struct's binders and its own `params`, every one of them in declaration
/// order, which an application binds by position.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ParameterizedAssociatedValue {
    pub name: String,
    pub params: Vec<ParamDecl>,
    pub body: ParamExpr,
}

/// One parameter of a [`ParameterizedAssociatedType`], keyed as its
/// template names it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AssociatedParameter {
    /// A type parameter, by its binder.
    Type(ParamRef),
    /// A value parameter, an origin's `mut=` binder included, by its
    /// binder.
    Value(ParamRef),
    /// An origin parameter, by the id its template's `Origin::Param` holds.
    Origin(OriginParamId),
}

/// One entry of [`StructDeclaration::members`]: a member's key and the
/// symbol of the function that is it.
///
/// The key is the template's method spelling with any overload qualifier
/// (`__deinit__`, `write_to`, `__eq__$ov$Self`); a generic member has one
/// entry per instance under one key. The symbol is a definition the struct
/// owns, not a use of one.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StructMember {
    pub member: String,
    pub symbol: String,
}

impl StructDeclaration {
    /// The type of `self` in a member of struct `name` declaring
    /// `parameters`, upstream's `Self`: the struct applied to every
    /// declared parameter ([`ParamDecl::self_arguments`]), which each
    /// instance substitutes as any other type.
    pub fn self_type(name: &str, parameters: &[ParamDecl]) -> Ty {
        TyKind::Struct(
            mojito_types::symbol_ref::SymbolRef::new(name),
            ParamDecl::self_arguments(parameters),
        )
        .into()
    }

    /// The binders an instance binds by position, in declared order
    /// ([`ParamDecl::argument_binders`]): an instance carries its origins
    /// as a tail after them.
    pub fn argument_binders(&self) -> impl Iterator<Item = &ParamDecl> {
        ParamDecl::argument_binders(&self.param_decls)
    }

    /// [`Self::argument_binders`] as a list.
    pub fn argument_view(&self) -> std::borrow::Cow<'_, [ParamDecl]> {
        ParamDecl::argument_view(&self.param_decls)
    }

    /// The binders an elaborated instance holds by position besides its
    /// origins ([`ParamDecl::instance_view`]): the argument binders and each
    /// origin's `mut=` binder, in declared order.
    pub fn instance_view(&self) -> std::borrow::Cow<'_, [ParamDecl]> {
        ParamDecl::instance_view(&self.param_decls)
    }

    /// The arguments `arguments`, an instance of the struct, give its
    /// argument binders ([`Self::argument_view`]), position by position
    /// ([`ParamDecl::instance_argument_view`]).
    pub fn view_arguments<'a, A: ApplicationArgument>(
        &self,
        arguments: &'a [A],
    ) -> std::borrow::Cow<'a, [A]> {
        ParamDecl::instance_argument_view(&self.param_decls, arguments)
    }

    /// The symbol of the struct's member keyed `member`, when it owns one:
    /// the first, for a generic member with several instances.
    pub fn member(&self, member: &str) -> Option<&str> {
        self.members
            .iter()
            .find(|entry| entry.member == member)
            .map(|entry| entry.symbol.as_str())
    }

    /// The entries of the member `base` (`__eq__`), each overload and
    /// instance of it: those whose key's spelling before any `$` qualifier
    /// is `base`.
    pub fn members_of<'s>(&'s self, base: &str) -> impl Iterator<Item = &'s StructMember> {
        self.members
            .iter()
            .filter(move |entry| entry.member.split('$').next().unwrap_or(&entry.member) == base)
    }

    /// Record `symbol` under the key `member`, keeping the table sorted by
    /// key, then symbol; an entry already there stays.
    pub fn record_member(&mut self, member: &str, symbol: &str) {
        if let Err(position) = self.members.binary_search_by(|entry| {
            (entry.member.as_str(), entry.symbol.as_str()).cmp(&(member, symbol))
        }) {
            self.members.insert(
                position,
                StructMember {
                    member: member.to_string(),
                    symbol: symbol.to_string(),
                },
            );
        }
    }

    /// The struct's explicit-destruction obligation, its destructors
    /// joined, as the check analyzes one.
    pub fn explicit_destroy_info(&self) -> Option<ExplicitDestroyInfo> {
        self.explicit_destroy
            .as_ref()
            .map(|obligation| ExplicitDestroyInfo {
                message: obligation.message.clone(),
                declared: obligation.declared,
                destructors: self.explicit_destructors.clone(),
                fields: obligation.fields.clone(),
            })
    }

    /// The member witnessing the requirement whose dispatch symbol is
    /// `requirement` (`__trait_dispatch.__len__$ov$SelfRead`).
    ///
    /// `None` when no declared conformance's table records it. Every table
    /// that records the requirement names the same member, the dispatch
    /// symbol spelling its signature.
    pub fn witness(&self, requirement: &str) -> Option<&str> {
        self.witness_tables
            .iter()
            .flat_map(|table| &table.witnesses)
            .find(|witness| witness.requirement == requirement)
            .map(|witness| witness.member.as_str())
    }

    /// The `__call__` witnessing the struct's `def(...)` conformance, the
    /// one requirement of that function-type trait; `None` for a struct
    /// declaring none.
    ///
    /// A call through a `def(...)` bound names the requirement under the
    /// bound's own spelling of its signature, which a generic struct's
    /// conformance spells over its parameters, so the conformance is found
    /// by its trait, of which a struct declares at most one.
    pub fn callable_witness(&self) -> Option<&str> {
        self.witness_tables
            .iter()
            .find(|table| table.is_function_type())
            .and_then(|table| table.witnesses.first())
            .map(|witness| witness.member.as_str())
    }

    /// The associated member `name` of the struct at `arguments`, applied
    /// to `args`: the conformance's witness for the alias, as upstream's
    /// substitution finds it before it applies the struct's parameters.
    ///
    /// `None` when the struct declares no member `name` taking `args.len()`
    /// arguments, one per declared parameter. The member's own origin
    /// parameters and the struct's own origins (each origin binder's, from
    /// the instance's argument at its position) are substituted into the
    /// template; a struct origin the arguments leave unbound stays an
    /// `Origin::Param`. The member's type and value parameters come back
    /// paired with their arguments, for the caller's substituter to bind
    /// beside the struct's parameters.
    ///
    /// # Errors
    ///
    /// An argument whose kind is not its parameter's.
    pub fn associated_member(
        &self,
        arguments: &[TyArg],
        name: &str,
        args: &[TyArg],
    ) -> Option<Result<AssociatedMember, AssociatedLookupError>> {
        let mut origins: HashMap<u32, Origin> =
            ParamDecl::instance_origins(&self.param_decls, arguments)
                .map(|(id, origin)| (id.0, origin.clone()))
                .collect();
        let mut types = Vec::new();
        let mut values = Vec::new();
        let template = if args.is_empty()
            && let Some((_, member)) = self
                .associated_types
                .iter()
                .find(|(member, _)| member == name)
        {
            member
        } else {
            let member = self
                .parameterized_associated_types
                .iter()
                .find(|member| member.name == name)
                .filter(|member| member.params.len() == args.len())?;
            for (param, arg) in member.params.iter().zip(args) {
                match (param, arg) {
                    (AssociatedParameter::Origin(id), TyArg::Origin(origin, ..)) => {
                        origins.insert(id.0, origin.clone());
                    }
                    (AssociatedParameter::Type(binder), TyArg::Ty(ty)) => {
                        types.push((binder.clone(), ty.clone()));
                    }
                    (AssociatedParameter::Value(binder), TyArg::Val(argument)) => {
                        values.push((binder.clone(), argument.clone()));
                    }
                    _ => return Some(Err(AssociatedLookupError::Mismatch)),
                }
            }
            &member.template
        };
        Some(Ok(AssociatedMember {
            template: substitute_origin_params(template, &origins),
            types,
            values,
        }))
    }
}

/// One struct's conformance to one trait: it holds for the instances whose
/// arguments satisfy any of `conditions`, each over the struct's own binders.
/// No condition means no instance conforms.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StructConformance {
    pub trait_name: String,
    pub conditions: Vec<mojito_types::types::GenericConstraint>,
}

/// How an op that produces a fresh value returns it: in registers, or
/// through a slot its caller provides.
///
/// Upstream's signature synthesizes
/// a `ByRefResult` argument for a memory-only result and a raising
/// callee's non-`None` one, and its `hlcf.if` stores a result not proven
/// register-passable into a slot each arm moves its value into.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ResultConvention {
    #[default]
    Direct,
    /// Through a hidden slot at the op, upstream's `__call_result_tmp__`.
    Slot,
}

impl ResultConvention {
    /// [`Self::Slot`] for a result passed in memory, else [`Self::Direct`].
    pub const fn slot_if(in_memory: bool) -> Self {
        if in_memory { Self::Slot } else { Self::Direct }
    }
}

/// A struct's explicit-destruction obligation, which its declaration carries
/// for each struct that has one.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ExplicitDestroyInfo {
    /// The `@explicit_destroy` message, or the reason a `not Deinitable
    /// else "reason"` opt-out gives, or [`Self::default_message`].
    pub message: String,
    /// Whether `@explicit_destroy` or the opt-out declared `message`.
    pub declared: bool,
    #[serde(serialize_with = "sorted_map")]
    pub destructors: HashMap<String, bool>,
    /// Direct fields whose types carry their own explicit-destroy obligation.
    #[serde(serialize_with = "sorted_map")]
    pub fields: HashMap<String, String>,
}

impl ExplicitDestroyInfo {
    /// The message of a struct `name` that is not `Deinitable` without
    /// declaring `@explicit_destroy`.
    pub fn default_message(name: &str) -> String {
        let shown = mojito_types::types::unqualified_type_name(&Ty::new(
            mojito_types::types::TyKind::Struct(SymbolRef::new(name), Vec::new()),
        ));
        format!("type '{shown}' does not conform to 'Deinitable' and must be explicitly destroyed")
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
/// Literal value retained after semantic checking for declaration metadata.
pub enum CheckedConst {
    Int(mojito_common::literal::IntLiteral),
    Float(mojito_common::literal::FloatLiteral),
    Bool(bool),
    String(String),
    None,
    /// A default that is an `@implicit` conversion of `arg`: the omitted-arg
    /// slot materializes by running the converting constructor `target` on the
    /// folded literal (e.g. a `None` default for an `Optional[T]` parameter runs
    /// the empty-Optional constructor). Produced only when the checker recorded
    /// an implicit conversion at the default expression's span.
    Construct {
        target: SymbolRef,
        arg: Box<Self>,
        /// The constructor parameter a numeric-literal `arg` materializes
        /// at before the call, as a written conversion's literal source
        /// does.
        parameter: Option<Ty>,
        /// The compile-time application the checker recorded for the
        /// default's conversion call, over the binders of the declaration holding the default, which each
        /// call that takes the slot substitutes, as upstream's default is an
        /// expression whose call carries its own parameter attributes. Empty
        /// for a constructor that declares no binders.
        #[serde(default)]
        instantiated_args: Vec<mojito_types::types::TyArg>,
    },
    /// A default that is neither a folded literal nor a conversion of one
    /// (`String("a")`, `TWO + 1`): the emitter lowers the expression as the
    /// zero-parameter function `function`, and each call that takes the slot
    /// materializes its compile-time application, which the elaborator
    /// evaluates once per instance, as upstream's call binding writes the
    /// default's parameter expression into the call.
    ///
    /// `arguments` applies the function's own compile-time parameters, in
    /// the order of its declaration, over the binders of the declaration
    /// holding the default: a conformer's wrapper reaches its trait member's
    /// default at the wrapper's instantiation of the member. Empty when the
    /// default's owner declares the function, whose binders it binds by
    /// identity.
    Evaluate {
        function: SymbolRef,
        arguments: Vec<mojito_types::types::TyArg>,
    },
}

impl CheckedConst {
    /// Convert an expression that is already a literal constant.
    pub fn from_expr(expr: &Expr) -> Option<Self> {
        match &expr.kind {
            ExprKind::Int(value) => Some(Self::Int(value.clone())),
            ExprKind::Float(value) => Some(Self::Float(value.clone())),
            ExprKind::Bool(value) => Some(Self::Bool(*value)),
            ExprKind::Str(value) => Some(Self::String(value.clone())),
            ExprKind::None => Some(Self::None),
            ExprKind::Prefix(PrefixOp::Neg, inner) => match Self::from_expr(inner)? {
                Self::Int(value) => Some(Self::Int(value.neg())),
                Self::Float(value) => Some(Self::Float(value.neg())),
                _ => None,
            },
            ExprKind::Prefix(PrefixOp::Pos, inner) => match Self::from_expr(inner)? {
                value @ (Self::Int(_) | Self::Float(_)) => Some(value),
                _ => None,
            },
            _ => None,
        }
    }

    /// The literal a conversion default converts, or the default itself.
    pub fn unconverted(&self) -> &Self {
        match self {
            Self::Construct { arg, .. } => arg.unconverted(),
            _ => self,
        }
    }
}

/// A loan-transfer effect inferred from a callable's body: an accepted store
/// into an outliving destination (`self` or a parameter) whose loan roots at
/// another parameter or `self`.
///
/// Call sites replay the effect against their actuals, installing the
/// caller-side loan the callee's store implies.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct TransferEffect {
    pub dest: mojito_types::origin::SigOrigin,
    pub src: mojito_types::origin::SigOrigin,
    /// Whether the loan roots at the source parameter's own (borrowed)
    /// storage — a `mut`/`ref` actual's place is loaned at the call — as
    /// opposed to loans merely carried by an owned value moving through.
    pub src_is_place: bool,
    pub mutable: bool,
}

/// A higher-order transfer residue.
///
/// The callable's body calls through one of its own callable parameters, whose
/// transfer effects are unknowable in the body (a `def(...)` annotation cannot
/// spell effects).
///
/// Each call site — which knows the concrete callable — translates that
/// callable's effects through the recorded argument mapping into effects of
/// THIS callable and replays them against its own actuals.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CallThroughEffect {
    pub callee: CallThroughCallee,
    /// Signature abstraction of each inner-call argument slot.
    pub args: Vec<CallThroughArg>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CallThroughCallee {
    /// An ordinary runtime parameter with a function type (its slot index).
    RuntimeParam(usize),
    /// A compile-time callable value parameter (its declaration name).
    ValueParam(String),
}

/// How one inner-call actual maps to the enclosing signature.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct CallThroughArg {
    /// The actual's own place, when rooted at the enclosing signature.
    pub place: Option<mojito_types::origin::SigOrigin>,
    /// Origins carried by the actual that abstract to the signature.
    pub carried: Vec<mojito_types::origin::SigOrigin>,
    /// Whether the actual's place or carried loans root at frame-local
    /// storage — an escape if the inner callee stores them outward.
    pub local: bool,
}

/// One entry of [`StructDeclaration::witness_tables`].
///
/// It is the struct's conformance to `trait_name` and the member satisfying
/// each of its method requirements, its parents' included, sorted by
/// requirement.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WitnessTable {
    pub trait_name: String,
    pub witnesses: Vec<Witness>,
}

impl WitnessTable {
    /// Whether the conformance is to a function type
    /// ([`spells_function_type`]) rather than to a declared trait.
    pub fn is_function_type(&self) -> bool {
        spells_function_type(&self.trait_name)
    }
}

/// Whether the `trait_name` of a conformance spells a function type
/// (`def(Int) -> Int`), which no declared trait's name does.
pub fn spells_function_type(trait_name: &str) -> bool {
    trait_name
        .strip_prefix("def")
        .is_some_and(|rest| rest.starts_with(['(', '[']))
}

/// One requirement of a [`WitnessTable`] and the member satisfying it.
///
/// The requirement is the dispatch symbol a call through a bound selects it
/// by ([`TraitRequirement::dispatch`]); the member is the symbol of the
/// struct's written method or synthesized trait default.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Witness {
    pub requirement: String,
    pub member: String,
}

/// A trait declaration as a conformance decision and an overload lookup
/// read it: its name, its compile-time parameters, the traits it refines,
/// and its own requirements.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TraitDeclaration {
    /// A package record leaves it to its declaration's directory row, so
    /// no other encoding may rely on it.
    #[serde(skip)]
    pub name: String,
    /// Its compile-time parameters: upstream's trait declares one,
    /// `_Self: Trait` ([`Self::self_binder`]), the binder its members'
    /// receivers bind, as a struct's binders reach its methods.
    pub param_decls: Vec<ParamDecl>,
    /// Its parents, in declaration order.
    pub refines: Vec<String>,
    /// Its own requirements, defaulted or not, in declaration order, one
    /// per overload: a lookup of `Trait.method` finds every one, as
    /// upstream's trait declares each, and a defaulted one's member
    /// function is its body, not another declaration of the name.
    pub requirements: Vec<TraitRequirement>,
}

impl TraitDeclaration {
    /// The name of a trait's `Self` binder, as upstream's diagnostics
    /// name it.
    pub const SELF_BINDER: &'static str = "_Self";

    /// Trait `name`'s one compile-time parameter, `_Self: name`: its slot
    /// 0, owned by the trait, which its members' `Self` names.
    pub fn self_binder(name: &str) -> ParamDecl {
        ParamDecl::Type {
            id: mojito_types::param_expr::ParamId::new(name, 0),
            name: Self::SELF_BINDER.to_string(),
            bounds: vec![name.to_string()],
            trait_param: None,
            callable_bound: None,
            default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        }
    }

    /// [`Self::self_binder`] as a parameter list declares it.
    pub fn self_parameter(ctx: &Context, name: &str) -> Parameter {
        let binder = Self::self_binder(name).binder();
        Parameter::of_type(ctx, &binder, vec![name.to_string()])
    }

    /// The type trait `name`'s members name `Self` by: its
    /// [`Self::self_binder`]'s parameter type.
    pub fn self_type(name: &str) -> Ty {
        mojito_types::types::TyKind::Param {
            binder: Self::self_binder(name).binder(),
            bounds: vec![name.to_string()],
            callable_bound: None,
            trait_param: None,
        }
        .into()
    }

    /// [`Self::self_type`] as the dialects hold it.
    pub fn self_handle(ctx: &Context, name: &str) -> TypeHandle {
        let own = ParamTypeBody::Binder {
            binder: PayloadBinder::from_ref(&Self::self_binder(name).binder()),
            bounds: vec![name.to_string()],
            callable_bound: None,
            trait_param: None,
        };
        ParamType::get(ctx, own).into()
    }

    /// `Copyable`'s initializer requirement, `__init__(out self, *, copy:
    /// Self)`, which `T(copy=x)` calls the witness of.
    pub fn copy_initializer() -> &'static TraitRequirement {
        static REQUIREMENT: LazyLock<TraitRequirement> =
            LazyLock::new(copy_initializer_requirement);
        &REQUIREMENT
    }

    /// `Deinitable`'s destructor requirement, `__deinit__(deinit self, /)`,
    /// which the death of a value whose type only an instance decides calls
    /// the witness of, as upstream's destructor insertion does.
    pub fn deinitializer() -> &'static TraitRequirement {
        static REQUIREMENT: LazyLock<TraitRequirement> = LazyLock::new(deinitializer_requirement);
        &REQUIREMENT
    }

    /// The declaration upstream's `std.builtin` gives the compiler-known
    /// lifecycle trait `name` (`Copyable`, `ImplicitlyCopyable`, `Movable`,
    /// `Deinitable`), which no program or package declares here: its
    /// parents (`mojito_types::conformance::compiler_trait_parents`) and
    /// the requirements a call through a bound on it selects, `Copyable`'s
    /// `__init__(out self, *, copy: Self)` and `copy(self) -> Self` with a
    /// `read` receiver, and `Deinitable`'s `__deinit__(deinit self, /)`.
    pub fn lifecycle(name: &str) -> Option<&'static Self> {
        static DECLARATIONS: LazyLock<Vec<TraitDeclaration>> = LazyLock::new(|| {
            ["Copyable", "ImplicitlyCopyable", "Movable", "Deinitable"]
                .into_iter()
                .map(|name| TraitDeclaration {
                    name: name.to_string(),
                    param_decls: vec![TraitDeclaration::self_binder(name)],
                    refines: mojito_types::conformance::compiler_trait_parents(name)
                        .iter()
                        .map(ToString::to_string)
                        .collect(),
                    requirements: (name == "Copyable")
                        .then(|| {
                            [
                                TraitDeclaration::copy_initializer().clone(),
                                TraitRequirement {
                                    name: "copy".to_string(),
                                    arity: 0,
                                    dispatch: method_symbol(
                                        TRAIT_DISPATCH,
                                        "copy",
                                        &SignatureKey::from_tys([]),
                                    ),
                                    param_names: Vec::new(),
                                    param_types: Vec::new(),
                                    defaults: Vec::new(),
                                    param_conventions: Vec::new(),
                                    variadic_index: None,
                                    required: Vec::new(),
                                    positional_only: None,
                                    keyword_only: None,
                                    variadic: None,
                                    kw_variadic: None,
                                    variadic_convention: None,
                                    receiver_convention: None,
                                    receiver_ref: Some(read_self()),
                                    implicit_origins: 1,
                                    param_decls: Vec::new(),
                                    return_type: Ty::self_type(),
                                },
                            ]
                        })
                        .into_iter()
                        .flatten()
                        .chain(
                            (name == "Deinitable")
                                .then(|| TraitDeclaration::deinitializer().clone()),
                        )
                        .collect(),
                })
                .collect()
        });
        DECLARATIONS
            .iter()
            .find(|declaration| declaration.name == name)
    }
}

/// One requirement of a trait declaration, a bodyless method declaration.
///
/// Upstream's trait declares each, so a call through a bound passes its
/// arguments by the requirement's conventions as a concrete call does by
/// its callee's.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TraitRequirement {
    pub name: String,
    /// How many parameters it spells, its receiver aside, as the overload
    /// scan counts them.
    pub arity: usize,
    /// The symbol a call through a bound selects it by
    /// (`__trait_dispatch.sh$ov$Int`).
    pub dispatch: String,
    pub param_names: Vec<String>,
    /// Its parameter types, `Self` spelled `TyKind::SelfType`.
    pub param_types: Vec<Ty>,
    /// Each parameter's default attribute, as a function declaration's
    /// ([`FunctionDeclaration::defaults`]): what a call through a bound
    /// leaving the slot out materializes, whatever the witness declares.
    /// A requirement with a body holds none here; its member function
    /// declares them.
    pub defaults: Vec<Option<CheckedConst>>,
    pub param_conventions: Vec<Option<ArgConvention>>,
    pub variadic_index: Option<usize>,
    /// Its call shape beside the parameters: which of them a call must
    /// pass, where positional and keyword-only ones start, and its
    /// positional and keyword collectors' element types, by which a call
    /// through a bound binds its arguments and builds its collector.
    pub required: Vec<bool>,
    pub positional_only: Option<usize>,
    pub keyword_only: Option<usize>,
    pub variadic: Option<Ty>,
    pub kw_variadic: Option<Ty>,
    /// The positional collector's convention, which makes it an owned
    /// `VariadicList` when `var`.
    pub variadic_convention: Option<ArgConvention>,
    /// Its receiver's declared convention (`var self`, `mut self`), `None`
    /// for a `read` one, by which a call through a bound passes, borrows,
    /// or consumes its receiver as a concrete call does by its callee's.
    pub receiver_convention: Option<ArgConvention>,
    /// The `!lit.ref<Self, o>` type of its receiver, when it takes it by
    /// address ([`FunctionDeclaration::receiver_ref`]).
    pub receiver_ref: Option<RefTy>,
    /// How many implicit origins its signature declares
    /// ([`FunctionDeclaration::implicit_origins`]).
    pub implicit_origins: u32,
    /// Its own compile-time parameters, the whole declared list.
    pub param_decls: Vec<ParamDecl>,
    /// Its result type, `Self` spelled `TyKind::SelfType`.
    pub return_type: Ty,
}

impl TraitRequirement {
    /// The operand layout a call through a bound passes, its receiver
    /// aside, as [`FunctionDeclaration::call_layout`].
    pub fn call_layout(&self) -> CallLayout {
        CallLayout::new(
            self.param_names.len(),
            self.variadic.as_ref().map(|_| self.variadic_index),
            self.kw_variadic.is_some(),
        )
    }
}

/// A struct's explicit-destruction obligation, apart from its destructors,
/// which every struct may declare.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ExplicitDestroyObligation {
    /// The `@explicit_destroy` message, or
    /// [`ExplicitDestroyInfo::default_message`].
    pub message: String,
    /// Whether `@explicit_destroy` declared `message`.
    pub declared: bool,
    /// Each direct field whose type carries its own obligation, beside that
    /// type's struct.
    #[serde(serialize_with = "sorted_map")]
    pub fields: HashMap<String, String>,
}

impl ExplicitDestroyObligation {
    /// `info` without its destructors.
    pub fn of(info: &ExplicitDestroyInfo) -> Self {
        Self {
            message: info.message.clone(),
            declared: info.declared,
            fields: info.fields.clone(),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FunctionDeclaration {
    /// A package record leaves it to the function's directory row, so no
    /// other encoding may rely on it.
    #[serde(skip)]
    pub lowered_name: String,
    pub param_names: Vec<String>,
    /// Each runtime parameter's declared type, as upstream's function type
    /// types its input. A `ref` argument's is its `!lit.ref<T, o>`, its
    /// origin the binder or origin its clause names and its mutability the
    /// clause's; a `mut` one's, and a memory-only one's of any other
    /// convention but `out`, is a `!lit.ref<T, *[0,k]>` over its implicit
    /// origin ([`Origin::Implicit`]). [`Self::value_ty`] reads `T`.
    pub param_types: Vec<Ty>,
    pub defaults: Vec<Option<CheckedConst>>,
    pub required: Vec<bool>,
    pub variadic: Option<Ty>,
    /// Declared convention of the positional variadic collector. Kept
    /// independently because it is not represented in `param_conventions`.
    pub variadic_convention: Option<ArgConvention>,
    pub variadic_index: Option<usize>,
    pub kw_variadic: Option<Ty>,
    /// Declared convention of the keyword variadic collector. Kept
    /// independently because it is not represented in `param_conventions`.
    pub kw_variadic_convention: Option<ArgConvention>,
    pub positional_only: Option<usize>,
    pub keyword_only: Option<usize>,
    pub param_decls: Vec<ParamDecl>,
    /// Whether this declaration has an implicit method receiver. This keeps a
    /// plain `self` (whose convention is `None`) distinct from a static/free
    /// callable with no receiver.
    pub has_receiver: bool,
    /// Declared convention of that implicit method receiver.
    pub receiver_convention: Option<ArgConvention>,
    /// Declared conventions of the explicit runtime parameters, aligned with
    /// `param_types`. Effective per-call `ref` access may narrow to `Read`.
    pub param_conventions: Vec<Option<ArgConvention>>,
    /// The declared result type, as upstream's function type types its
    /// result: a `ref` result's is its `!lit.ref<T, o>`, its origin the
    /// binder, argument, or origin its clause names and its mutability the
    /// clause's. [`Self::result_ty`] reads `T`.
    pub ret_ty: Ty,
    /// How many implicit origins the signature declares, its receiver's
    /// first and its collectors' among them, upstream's
    /// `numImplicitOriginDecls`: `*[0,k]` names the `k`-th.
    pub implicit_origins: u32,
    /// Upstream's `refresult` effect: whether a `ref` clause makes `ret_ty` a
    /// `!lit.ref`. A function may return a `!lit.ref` as its value, so the
    /// type alone does not say it.
    pub returns_reference: bool,
    /// How the result is passed: [`ResultConvention::Slot`] when it is in
    /// memory, upstream's `hasMemoryOnlyResult`, a trailing `byref_result`
    /// input after every argument, the body's last parameter slot
    /// ([`SlotParameter::Result`]), which the result initializes and a
    /// lowered call passes the address of. Otherwise the function returns
    /// `ret_ty` as its value. An initializer's `out self` is its result,
    /// `ret_ty` its struct: in memory when the struct is not
    /// register-passable or the initializer raises.
    #[serde(default)]
    pub result_convention: ResultConvention,
    /// Checked raising contract and its declared error type.
    pub raises: bool,
    pub error_ty: Option<Ty>,
    /// The type a method's `self` is declared with (`self: Span[U, _]`), as
    /// upstream types argument 0, inside the `!lit.ref` of a by-address one.
    /// `None` when it is the method's struct applied to its own parameters,
    /// or its trait's `Self`.
    pub receiver_ty: Option<Ty>,
    /// The `!lit.ref<Self, o>` type of a receiver taken by address, as
    /// upstream types argument 0: a `ref` one's over the binder or origin
    /// its clause names, at the clause's mutability, a `mut` one's and a
    /// memory-only `read` one's over its implicit origin. `None` for a
    /// receiver typed by its value.
    pub receiver_ref: Option<RefTy>,
    /// A struct member's `where` clauses, one entry per clause, over the
    /// owner's and the member's binders. An instance whose arguments
    /// disprove one does not have the member. Empty on a concrete instance,
    /// whose clauses the elaborator decided.
    pub availability: Vec<GenericConstraint>,
    /// The lowered name of the function or method a nested function is
    /// declared in, whose binders (and its own enclosing declaration's) the
    /// nested body may name. `None` at top level and on a concrete instance.
    pub enclosing: Option<String>,
    /// The binders of the compile-time regions of the enclosing body that a
    /// nested function is declared in — the indices of its enclosing
    /// `comptime for` loops, outermost first — which its body and signature
    /// may name. The elaborator instantiates such a body once per unrolled
    /// copy of the region. Empty at top level and on a concrete instance.
    pub region_binders: Vec<ParamDecl>,
    /// The level its inline decorator names.
    pub inline: InlineLevel,
    /// Whether the source declares the function or the compiler
    /// synthesized it.
    pub provenance: FunctionProvenance,
}

impl FunctionDeclaration {
    /// A free function `lowered_name` of required positional parameters
    /// `params` under the default convention, returning `ret_ty` without
    /// raising.
    pub fn positional(
        lowered_name: &str,
        params: impl IntoIterator<Item = (String, Ty)>,
        ret_ty: Ty,
    ) -> Self {
        let (param_names, param_types): (Vec<_>, Vec<_>) = params.into_iter().unzip();
        let count = param_types.len();
        Self {
            lowered_name: lowered_name.to_string(),
            param_names,
            param_types,
            defaults: vec![None; count],
            required: vec![true; count],
            variadic: None,
            variadic_convention: None,
            variadic_index: None,
            kw_variadic: None,
            kw_variadic_convention: None,
            positional_only: None,
            keyword_only: None,
            param_decls: Vec::new(),
            has_receiver: false,
            receiver_convention: None,
            param_conventions: vec![None; count],
            ret_ty,
            implicit_origins: 0,
            returns_reference: false,
            result_convention: ResultConvention::Direct,
            raises: false,
            error_ty: None,
            receiver_ty: None,
            receiver_ref: None,
            availability: Vec::new(),
            enclosing: None,
            region_binders: Vec::new(),
            inline: InlineLevel::default(),
            provenance: FunctionProvenance::default(),
        }
    }

    /// The binders a call binds by position, in declared order
    /// ([`ParamDecl::argument_binders`]): a call infers the origins from
    /// places.
    pub fn argument_binders(&self) -> impl Iterator<Item = &ParamDecl> {
        ParamDecl::argument_binders(&self.param_decls)
    }

    /// [`Self::argument_binders`] as a list.
    pub fn argument_view(&self) -> std::borrow::Cow<'_, [ParamDecl]> {
        ParamDecl::argument_view(&self.param_decls)
    }

    /// The binders a compile-time application of the function binds by
    /// position ([`ParamDecl::instance_view`]): every binder but an origin,
    /// in declared order, an origin's `mut=` binder included, as upstream's
    /// application binds the whole list and origins are erased.
    pub fn application_view(&self) -> std::borrow::Cow<'_, [ParamDecl]> {
        ParamDecl::instance_view(&self.param_decls)
    }

    /// The `mut=` binders of the function's origin binders
    /// ([`ParamDecl::mutability_binders`]), in declared order.
    pub fn mutability_binders(&self) -> impl Iterator<Item = &ParamDecl> {
        ParamDecl::mutability_binders(&self.param_decls)
    }

    /// The value type of the runtime parameter at `index`: a by-address
    /// argument's referent, every other one's declared type.
    pub fn value_ty(&self, index: usize) -> Option<&Ty> {
        self.param_types.get(index).map(|ty| {
            self.ref_argument(index)
                .map_or(ty, |reference| &reference.referent)
        })
    }

    /// [`Self::value_ty`] of every runtime parameter, in order.
    pub fn value_types(&self) -> Vec<Ty> {
        (0..self.param_types.len())
            .filter_map(|index| self.value_ty(index).cloned())
            .collect()
    }

    /// The type of the value the function returns: a `ref` result's
    /// referent, every other one's declared type.
    pub fn result_ty(&self) -> &Ty {
        match self.ret_ty.kind() {
            TyKind::Ref(reference) if self.returns_reference => &reference.referent,
            _ => &self.ret_ty,
        }
    }

    /// The `!lit.ref` type of the runtime parameter at `index` when it is
    /// typed as an address: a `ref` argument, or a `mut` or `read` one over
    /// its implicit origin. A `read` parameter of a reference type is typed
    /// by its value.
    pub fn ref_argument(&self, index: usize) -> Option<&RefTy> {
        let convention = self.param_conventions.get(index).copied().flatten();
        self.param_types.get(index)?.argument_reference(convention)
    }

    /// Whether the runtime parameter at `index` writes through its retained
    /// caller place: a `mut`, `var`, or `deinit` argument, or a `ref` one
    /// whose type is statically mutable. A `ref` under an immutable or
    /// parametric mutability only reads (its body cannot prove more), so a
    /// place lent to it stays a shared access for loan checking.
    pub fn writes(&self, index: usize) -> bool {
        match self.param_conventions.get(index).copied().flatten() {
            Some(ArgConvention::Mut | ArgConvention::Var | ArgConvention::Deinit) => true,
            Some(ArgConvention::Ref) => self.ref_argument(index).is_some_and(|reference| {
                reference.mutability == mojito_types::origin::Mutability::Mutable
            }),
            _ => false,
        }
    }

    /// Whether the compiler synthesized the function for a struct that
    /// declares none ([`FunctionProvenance::Synthesized`]).
    pub fn is_synthesized(&self) -> bool {
        self.provenance == FunctionProvenance::Synthesized
    }

    /// Whether the function is a closure's body, the method of its
    /// storage struct ([`mojito_symbol::symbol::closure_method_name`]).
    pub fn is_closure_method(&self) -> bool {
        self.has_receiver
            && mojito_symbol::symbol::split_method_symbol(&self.lowered_name)
                .is_some_and(|(owner, _)| mojito_symbol::symbol::is_closure_storage_name(owner))
    }

    /// How many parameters the function's source spells, its receiver
    /// aside: the runtime ones and each variadic collector.
    pub fn source_arity(&self) -> usize {
        self.param_types.len()
            + usize::from(self.variadic.is_some())
            + usize::from(self.kw_variadic.is_some())
    }

    /// Whether the result is passed in memory, through a trailing
    /// `byref_result` input ([`Self::result_convention`]).
    pub const fn byref_result(&self) -> bool {
        matches!(self.result_convention, ResultConvention::Slot)
    }

    /// The parameter a body slot of the function binds, in the layout the
    /// call binding builds: the receiver first, then the regular
    /// parameters with the positional collector at `variadic_index` among
    /// them and the keyword collector after both, then a `byref_result`
    /// ([`Self::byref_result`]).
    pub fn slot_parameter(&self, slot: usize) -> SlotParameter {
        let Some(index) = slot.checked_sub(usize::from(self.has_receiver)) else {
            return SlotParameter::Receiver;
        };
        let layout = self.call_layout();
        if self.byref_result() && index == layout.len() {
            return SlotParameter::Result;
        }
        match layout.slot(index) {
            Some(LayoutSlot::KwVariadic) => SlotParameter::KwVariadic,
            Some(LayoutSlot::Variadic) => SlotParameter::Variadic,
            Some(LayoutSlot::Regular(index)) => SlotParameter::Position(index),
            None => SlotParameter::Position(index - (layout.len() - layout.regular)),
        }
    }

    /// The operand layout a call of the function passes, its receiver
    /// aside: one operand per regular parameter, with each collector at
    /// its declared position.
    pub fn call_layout(&self) -> CallLayout {
        CallLayout::new(
            self.param_names.len(),
            self.variadic.as_ref().map(|_| self.variadic_index),
            self.kw_variadic.is_some(),
        )
    }

    /// The overload set the function belongs to, beside its source arity;
    /// `None` for a nested or lifted function, which no lookup by name
    /// finds, and for a synthesized one, which the check declared in none.
    pub fn overload_member(&self) -> Option<(OverloadFamily<'_>, usize)> {
        if self.enclosing.is_some() || self.is_synthesized() {
            return None;
        }
        overload_family(&self.lowered_name).map(|family| (family, self.source_arity()))
    }
}

/// Where a function declaration comes from.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum FunctionProvenance {
    /// Written in source.
    #[default]
    Source,
    /// Synthesized by the compiler for a struct that declares none, as
    /// upstream synthesizes a `__del__` destroying the fields of a struct
    /// without one: it has no source body, no overload set holds it, and a
    /// backend traces no lifecycle event of it.
    Synthesized,
}

/// The parameter a body slot binds ([`FunctionDeclaration::slot_parameter`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotParameter {
    /// A method's receiver.
    Receiver,
    /// The regular parameter at this declaration position.
    Position(usize),
    /// The positional collector, `*args`.
    Variadic,
    /// The keyword collector, `**kwargs`.
    KwVariadic,
    /// The `byref_result` input the result initializes
    /// ([`FunctionDeclaration::byref_result`]).
    Result,
}

/// How a callable asks to be inlined, as upstream's function op records the
/// level its inline decorator names.
///
/// `@always_inline` is [`Self::Always`], `@always_inline("nodebug")`
/// [`Self::NoDebug`], `@always_inline("builtin")` [`Self::Builtin`], and
/// `@no_inline` [`Self::Never`]; `@inline(level)` names one of the
/// prelude `InlineLevel`'s members, spelled `.member` or
/// `InlineLevel.member`. A callable with none is [`Self::Automatic`].
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum InlineLevel {
    #[default]
    Automatic,
    Always,
    NoDebug,
    Builtin,
    Never,
}

impl InlineLevel {
    /// Whether the level asks for inlining at every call whatever the
    /// optimization level, upstream's `isAlwaysInlineFunction`: `Always`,
    /// `AlwaysNoDebug`, and `AlwaysBuiltin`.
    pub const fn is_always_inline(self) -> bool {
        matches!(self, Self::Always | Self::NoDebug | Self::Builtin)
    }

    /// Whether `decorator` is one that names an inline level.
    pub fn names(decorator: &Decorator) -> bool {
        matches!(decorator.path.as_slice(),
            [name] if matches!(name.as_str(), "always_inline" | "inline" | "no_inline"))
    }

    /// The level `decorators` name, or the pin's diagnostic for an operand
    /// it rejects or for two decorators that name different levels.
    /// Decorators apply innermost first, so the later of two conflicting
    /// ones is reported against the earlier. An `@inline` operand other
    /// than a spelled member is a compile-time expression this level
    /// cannot hold, and is unsupported.
    pub fn of(decorators: &[Decorator]) -> Result<Self, TypeError> {
        let mut declared: Option<(Self, &str)> = None;
        for decorator in decorators.iter().rev() {
            let [name] = decorator.path.as_slice() else {
                continue;
            };
            let level = match name.as_str() {
                "always_inline" => {
                    Self::always_inline(decorator).map_err(TypeError::InvalidDecorator)?
                }
                "inline" => Self::inline(decorator)?,
                "no_inline" if decorator.args.is_empty() && decorator.kwargs.is_empty() => {
                    Self::Never
                }
                "no_inline" => {
                    return Err(TypeError::InvalidDecorator(
                        "'@no_inline' cannot have arguments".to_string(),
                    ));
                }
                _ => continue,
            };
            match declared {
                Some((previous, spelled)) if previous != level => {
                    return Err(TypeError::InvalidDecorator(format!(
                        "function has conflicting inline level from a previous '@{spelled}' \
                         decorator"
                    )));
                }
                Some(_) => {}
                None => declared = Some((level, name)),
            }
        }
        Ok(declared.map_or(Self::Automatic, |(level, _)| level))
    }

    /// The spelling an op gives it.
    pub const fn spelling(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Always => "always",
            Self::NoDebug => "nodebug",
            Self::Builtin => "builtin",
            Self::Never => "never",
        }
    }

    /// The level `spelling` spells.
    pub fn from_spelling(spelling: &str) -> Option<Self> {
        [
            Self::Automatic,
            Self::Always,
            Self::NoDebug,
            Self::Builtin,
            Self::Never,
        ]
        .into_iter()
        .find(|level| level.spelling() == spelling)
    }

    /// The level `@inline(level)` names: one positional operand, a member
    /// of `InlineLevel` spelled `.member` or `InlineLevel.member`.
    fn inline(decorator: &Decorator) -> Result<Self, TypeError> {
        let operands = decorator.args.len() + decorator.kwargs.len();
        if operands != 1 {
            return Err(TypeError::InvalidDecorator(format!(
                "'@inline' decorator takes exactly 1 argument, found {operands}"
            )));
        }
        let [operand] = decorator.args.as_slice() else {
            return Err(TypeError::InvalidDecorator(
                "'@inline' argument must be positional".to_string(),
            ));
        };
        let ExprKind::Member { object, field } = &operand.kind else {
            return Err(Self::unsupported_inline_operand());
        };
        if !matches!(&object.kind, ExprKind::Identifier(name)
            if name == CONTEXTUAL_SENTINEL || name == "InlineLevel")
        {
            return Err(Self::unsupported_inline_operand());
        }
        [Self::Automatic, Self::Always, Self::NoDebug, Self::Never]
            .into_iter()
            .find(|level| level.spelling() == field)
            .ok_or_else(|| {
                TypeError::InvalidDecorator(format!(
                    "'InlineLevel' value has no attribute '{field}'"
                ))
            })
    }

    fn unsupported_inline_operand() -> TypeError {
        TypeError::Unsupported(
            "an '@inline' level other than a spelled 'InlineLevel' member".to_string(),
        )
    }

    fn always_inline(decorator: &Decorator) -> Result<Self, String> {
        const OPERAND: &str = "'@always_inline' operand must be \"nodebug\" or \"builtin\"";
        if !decorator.kwargs.is_empty() {
            return Err(OPERAND.to_string());
        }
        match decorator.args.as_slice() {
            [] => Ok(Self::Always),
            [operand] => match &operand.kind {
                ExprKind::Str(level) if level == "nodebug" => Ok(Self::NoDebug),
                ExprKind::Str(level) if level == "builtin" => Ok(Self::Builtin),
                _ => Err(OPERAND.to_string()),
            },
            operands => Err(format!(
                "'@always_inline' decorator takes 0 or 1 arguments, found {}",
                operands.len()
            )),
        }
    }
}

/// The overload sets the declarations `functions`, `structs`, and
/// `traits` imply, as a lookup by name finds them.
///
/// A trait's requirement set is its declaration's, which its member
/// functions do not restate ([`OverloadSets::declared`]).
pub fn declared_overloads(
    functions: &[FunctionDeclaration],
    structs: &[StructDeclaration],
    traits: &[TraitDeclaration],
) -> OverloadSets {
    let requirements: Vec<(String, usize)> = traits
        .iter()
        .flat_map(|declaration| {
            declaration.requirements.iter().map(|requirement| {
                (
                    format!("{}.{}", declaration.name, requirement.name),
                    requirement.arity,
                )
            })
        })
        .collect();
    let provided: Vec<(String, usize)> = structs
        .iter()
        .flat_map(|declaration| {
            declaration
                .provided_defaults
                .iter()
                .map(|(method, arity)| (format!("{}.{method}", declaration.name), *arity))
        })
        .collect();
    let is_trait = |owner: &str| traits.iter().any(|declaration| declaration.name == owner);
    OverloadSets::declared(
        functions
            .iter()
            .filter_map(FunctionDeclaration::overload_member)
            .filter(|(family, _)| match family {
                OverloadFamily::Method(name) => {
                    split_method_symbol(name).is_none_or(|(owner, _)| {
                        !is_trait(owner) && !mojito_symbol::symbol::is_closure_storage_name(owner)
                    })
                }
                OverloadFamily::Free(_) => true,
            })
            .chain(
                requirements
                    .iter()
                    .chain(&provided)
                    .map(|(name, arity)| (OverloadFamily::Method(name), *arity)),
            ),
    )
}

fn sorted_map<K: Ord + serde::Serialize, V: serde::Serialize, S: serde::Serializer>(
    map: &HashMap<K, V>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serde::Serialize::serialize(
        &map.iter().collect::<std::collections::BTreeMap<_, _>>(),
        serializer,
    )
}

/// `Copyable`'s `__init__(out self, *, copy: Self)`, its dispatch symbol
/// the one a declared requirement of that signature takes: its one
/// keyword-only parameter `copy`, read, and its `out` receiver.
fn copy_initializer_requirement() -> TraitRequirement {
    TraitRequirement {
        name: "__init__".to_string(),
        arity: 1,
        dispatch: method_symbol(
            TRAIT_DISPATCH,
            "__init__",
            &SignatureKey::from_tys([&Ty::self_type()])
                .with_keyword_names(vec!["copy".to_string()]),
        ),
        param_names: vec!["copy".to_string()],
        param_types: vec![Ty::lit_ref(read_self())],
        defaults: vec![None],
        param_conventions: vec![None],
        variadic_index: None,
        required: vec![true],
        positional_only: None,
        keyword_only: Some(0),
        variadic: None,
        kw_variadic: None,
        variadic_convention: None,
        receiver_convention: Some(ArgConvention::Out),
        receiver_ref: None,
        implicit_origins: 1,
        param_decls: Vec::new(),
        return_type: Ty::none(),
    }
}

/// The `!lit.ref<Self, *[0,0]>` type of a requirement's first argument, a
/// memory-only `read` one.
fn read_self() -> RefTy {
    RefTy::implicit(Ty::self_type(), 0, Mutability::Immutable)
}

/// `Deinitable`'s `__deinit__(deinit self, /)`: no parameter beside its
/// `deinit` receiver, and no result.
fn deinitializer_requirement() -> TraitRequirement {
    TraitRequirement {
        name: "__deinit__".to_string(),
        arity: 0,
        dispatch: method_symbol(TRAIT_DISPATCH, "__deinit__", &SignatureKey::from_tys([])),
        param_names: Vec::new(),
        param_types: Vec::new(),
        defaults: Vec::new(),
        param_conventions: Vec::new(),
        variadic_index: None,
        required: Vec::new(),
        positional_only: None,
        keyword_only: None,
        variadic: None,
        kw_variadic: None,
        variadic_convention: None,
        receiver_convention: Some(ArgConvention::Deinit),
        receiver_ref: Some(RefTy::implicit(Ty::self_type(), 0, Mutability::Mutable)),
        implicit_origins: 1,
        param_decls: Vec::new(),
        return_type: Ty::none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_types::ct::CtValue;
    use mojito_types::param_expr::ParamContext;
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::TyKind;

    fn over(name: &str, origin: Origin) -> Ty {
        TyKind::Struct(SymbolRef::new(name), vec![TyArg::origin(origin)]).into()
    }

    fn declaration(
        origin_params: Vec<OriginParamId>,
        associated_types: Vec<(String, Ty)>,
        parameterized_associated_types: Vec<ParameterizedAssociatedType>,
    ) -> StructDeclaration {
        StructDeclaration {
            name: "Bag".into(),
            module: String::new(),
            fields: Vec::new(),
            param_decls: origin_params
                .into_iter()
                .map(|origin| ParamDecl::Origin {
                    id: mojito_types::param_expr::ParamId::new("Bag", origin.0 as usize),
                    name: format!("o{}", origin.0),
                    origin,
                    mutability: mojito_types::types::OriginMutability::Fixed(false),
                    infer_only: false,
                    keyword_only: false,
                    lit: false,
                    mlir_origin: None,
                })
                .collect(),
            explicit_destructors: HashMap::new(),
            provided_defaults: Vec::new(),
            explicit_destroy: None,
            conformances: Vec::new(),
            declared: Vec::new(),
            register_passable: false,
            transparent_wrapper: false,
            associated_types,
            parameterized_associated_types,
            associated_values: Vec::new(),
            parameterized_associated_values: Vec::new(),
            members: Vec::new(),
            witness_tables: Vec::new(),
        }
    }

    /// `Bag[mut: Bool, //, o: Origin[mut=mut]]` whose
    /// `IteratorType[iterable_mut: Bool, //, iterable_origin:
    /// Origin[mut=iterable_mut]]` is `template`, `o` and the member's
    /// origin numbered as the check numbers them.
    fn bag(origin_params: Vec<OriginParamId>, template: Ty) -> StructDeclaration {
        declaration(
            origin_params,
            Vec::new(),
            vec![ParameterizedAssociatedType {
                name: "IteratorType".into(),
                params: vec![
                    AssociatedParameter::Value(member_mut()),
                    AssociatedParameter::Origin(OriginParamId(2)),
                ],
                template,
            }],
        )
    }

    /// The `iterable_mut` binder of [`bag`]'s member.
    fn member_mut() -> ParamRef {
        param("Bag.IteratorType", "iterable_mut")
    }

    /// The whole application `IteratorType[mutable, origin]` of [`bag`]'s
    /// member.
    fn applied(mutable: bool, origin: Origin) -> [TyArg; 2] {
        [TyArg::value(CtValue::Bool(mutable)), TyArg::origin(origin)]
    }

    fn param(owner: &str, name: &str) -> ParamRef {
        ParamRef {
            id: mojito_types::param_expr::ParamId::new(owner, 0),
            name: name.into(),
        }
    }

    /// `Box[T]`'s `Wrap[n: Int]`, applied to a type.
    #[test]
    fn associated_member_refuses_an_argument_of_another_kind() {
        let n = param("Box.Wrap", "n");
        let read = ParamContext::shared().decl_ref(
            n.id.clone(),
            "n",
            mojito_types::param_expr::MetaTy::Value(Ty::int()),
        );
        let boxed = declaration(
            Vec::new(),
            Vec::new(),
            vec![ParameterizedAssociatedType {
                name: "Wrap".into(),
                params: vec![AssociatedParameter::Value(n)],
                template: TyKind::Struct(SymbolRef::new("Pair"), vec![TyArg::expr(read)]).into(),
            }],
        );
        assert_eq!(
            boxed.associated_member(&[TyArg::Ty(Ty::bool())], "Wrap", &[TyArg::Ty(Ty::int())]),
            Some(Err(AssociatedLookupError::Mismatch)),
        );
        assert_eq!(boxed.associated_member(&[], "Absent", &[]), None);
    }

    #[test]
    fn associated_member_keeps_an_unbound_struct_origin() {
        let bag = bag(
            vec![OriginParamId(1)],
            over("BagIter", Origin::Param(OriginParamId(1))),
        );
        let member = applied(false, Origin::Static);
        assert_eq!(
            bag.associated_member(&[], "IteratorType", &member),
            Some(Ok(AssociatedMember {
                template: over("BagIter", Origin::Param(OriginParamId(1))),
                types: Vec::new(),
                values: vec![(
                    member_mut(),
                    ParamContext::shared()
                        .constant(CtValue::Bool(false))
                        .unwrap()
                )],
            })),
        );
    }
}
