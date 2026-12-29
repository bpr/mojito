//! The checked declaration metadata of a lowered program.
//!
//! Each struct and callable's resolved signature, which the ops' signatures
//! are built from, a backend consumes, and a package records once per
//! declaration, with the parts one is made of: a struct's conformances and
//! its explicit-destruction obligation, a parameter's constant default, and a
//! callable's loan-transfer effects.
//!
//! What a declaration says of its names, conventions, markers, and rows needs
//! no context ([`FunctionDeclaration`], [`StructDeclaration`],
//! [`TraitDeclaration`]). Its types are nodes of one, so a program holds them
//! beside it ([`DeclaredFunction`], [`DeclaredStruct`], [`DeclaredTrait`]),
//! and a package's are read from its declaration's form
//! ([`crate::package_declarations::DeclarationForms`]).

use crate::kgen::param::PayloadBinder;
use crate::kgen::param_list::Parameter;
use crate::kgen::pog::ArgDefaultKey;
use crate::kgen::types::{NoneType, ParamType, ParamTypeBody};
use crate::lit::types::RefType;
use crate::mojito::PayloadAssociatedType;
use mojito_ast::ast::{ArgConvention, CONTEXTUAL_SENTINEL, Decorator, Expr, ExprKind, PrefixOp};
use mojito_ast::call::{CallLayout, LayoutSlot};
use mojito_common::error::TypeError;
use mojito_symbol::symbol::{
    OverloadFamily, OverloadSets, SignatureKey, TRAIT_DISPATCH, method_symbol, overload_family,
    split_method_symbol,
};
use mojito_types::origin::{Mutability, RefTy};
use mojito_types::param_expr::ParamExpr;
use mojito_types::types::{GenericConstraint, ParamDecl, Ty};
use pliron::context::Context;
use pliron::r#type::TypeHandle;
use std::collections::HashMap;
use std::sync::LazyLock;

/// The types of a function's or a trait requirement's signature, as its op's
/// `!kgen.func` holds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionTypes {
    /// Each runtime parameter's declared type, as upstream's function type
    /// types its input. A `ref` argument's is its `!lit.ref<T, o>`, its
    /// origin the binder or origin its clause names and its mutability the
    /// clause's; a `mut` one's, and a memory-only one's of any other
    /// convention but `out`, is a `!lit.ref<T, *[0,k]>` over its implicit
    /// origin.
    pub parameters: Vec<TypeHandle>,
    /// The positional collector's element type.
    pub variadic: Option<TypeHandle>,
    /// The keyword collector's element type.
    pub kw_variadic: Option<TypeHandle>,
    /// The declared result type: a `ref` result's is its `!lit.ref<T, o>`,
    /// its origin the binder, argument, or origin its clause names and its
    /// mutability the clause's.
    pub result: TypeHandle,
    /// What a typed `raises` names.
    pub error: Option<TypeHandle>,
    /// The type a method's `self` is declared with (`self: Span[U, _]`), as
    /// upstream types argument 0, inside the `!lit.ref` of a by-address one,
    /// and `Self` when it declares none. Present exactly when the declaration
    /// has a receiver.
    pub receiver: Option<TypeHandle>,
    /// Each parameter's default attribute: what a call leaving its slot out
    /// materializes. A trait requirement with a body holds none here; its
    /// member function declares them.
    pub defaults: Vec<Option<ArgDefaultKey>>,
}

impl FunctionTypes {
    /// The types of a signature taking `parameters`, none defaulted, and
    /// returning `result`, with no receiver, collector, or error.
    pub fn positional(parameters: Vec<TypeHandle>, result: TypeHandle) -> Self {
        Self {
            defaults: vec![None; parameters.len()],
            parameters,
            variadic: None,
            kw_variadic: None,
            result,
            error: None,
            receiver: None,
        }
    }
}

/// A function a program declares.
#[derive(Debug, Clone)]
pub struct DeclaredFunction {
    pub declaration: FunctionDeclaration,
    pub types: FunctionTypes,
}

impl DeclaredFunction {
    /// A free function `lowered_name` of required positional parameters
    /// `params` under the default convention, returning `result` without
    /// raising.
    pub fn positional(
        lowered_name: &str,
        params: impl IntoIterator<Item = (String, TypeHandle)>,
        result: TypeHandle,
    ) -> Self {
        let (names, parameters): (Vec<_>, Vec<_>) = params.into_iter().unzip();
        Self {
            declaration: FunctionDeclaration::positional(lowered_name, names),
            types: FunctionTypes::positional(parameters, result),
        }
    }
}

/// The types of a struct's declaration, as its op's body and its
/// `mojito.struct_decl` hold them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StructTypes {
    pub fields: Vec<(String, TypeHandle)>,
    /// The struct's unparameterized associated types (`Element` of `List`),
    /// sorted by member, each over the struct's own binders: the elaborator
    /// solves `C.Element` from them once `C` is bound to an instance, so
    /// elaborated ops carry none.
    pub associated: Vec<(String, TypeHandle)>,
    /// The struct's parameterized associated types (`IteratorType[o]` of
    /// `List`), sorted by member: the elaborator answers
    /// `C.IteratorType[origin_of(xs)]` from them once `C` is bound to an
    /// instance, so elaborated ops carry none.
    pub parameterized: Vec<PayloadAssociatedType>,
}

/// A struct a program declares.
#[derive(Debug, Clone)]
pub struct DeclaredStruct {
    pub declaration: StructDeclaration,
    pub types: StructTypes,
}

/// A trait a program declares.
#[derive(Debug, Clone)]
pub struct DeclaredTrait {
    pub declaration: TraitDeclaration,
    /// The types of each requirement's signature, aligned with
    /// [`TraitDeclaration::requirements`], `Self` spelled `kgen.param<Self>`.
    pub requirements: Vec<FunctionTypes>,
}

/// What a struct's declaration says beside its types ([`StructTypes`]).
///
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
    /// (`TypeDeclInfo::register_field`). It is decided on the template,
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

    /// The symbol of the struct's member keyed `member`, when it owns one:
    /// the first, for a generic member with several instances.
    pub fn member(&self, member: &str) -> Option<&str> {
        self.members
            .iter()
            .find(|entry| entry.member == member)
            .map(|entry| entry.symbol.as_str())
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
        let shown = mojito_types::types::unqualified_struct_name(name);
        format!("type '{shown}' does not conform to 'Deinitable' and must be explicitly destroyed")
    }
}

/// The literal a declaration's default folds to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CheckedConst {
    Int(mojito_common::literal::IntLiteral),
    Float(mojito_common::literal::FloatLiteral),
    Bool(bool),
    String(String),
    None,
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
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
                    requirements: match name {
                        "Copyable" => vec![
                            TraitDeclaration::copy_initializer().clone(),
                            copy_requirement(),
                        ],
                        "Deinitable" => vec![TraitDeclaration::deinitializer().clone()],
                        _ => Vec::new(),
                    },
                })
                .collect()
        });
        DECLARATIONS
            .iter()
            .find(|declaration| declaration.name == name)
    }

    /// The types of each requirement [`Self::lifecycle`]'s declaration of
    /// `name` lists, in its order.
    pub fn lifecycle_types(ctx: &Context, name: &str) -> Option<Vec<FunctionTypes>> {
        let own = ParamType::get(ctx, ParamTypeBody::SelfType).into();
        let requirement = |parameters, result| FunctionTypes {
            receiver: Some(own),
            ..FunctionTypes::positional(parameters, result)
        };
        let none = NoneType::get(ctx).into();
        Self::lifecycle(name).map(|_| match name {
            "Copyable" => vec![
                requirement(vec![RefType::implicit(ctx, own, 0, false)], none),
                requirement(Vec::new(), own),
            ],
            "Deinitable" => vec![requirement(Vec::new(), none)],
            _ => Vec::new(),
        })
    }
}

/// One requirement of a trait declaration, a bodyless method declaration,
/// beside its types ([`FunctionTypes`]).
///
/// Upstream's trait declares each, so a call through a bound passes its
/// arguments by the requirement's conventions as a concrete call does by
/// its callee's.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TraitRequirement {
    pub name: String,
    /// How many parameters it spells, its receiver aside, as the overload
    /// scan counts them.
    pub arity: usize,
    /// The symbol a call through a bound selects it by
    /// (`__trait_dispatch.sh$ov$Int`).
    pub dispatch: String,
    pub param_names: Vec<String>,
    pub param_conventions: Vec<Option<ArgConvention>>,
    pub variadic_index: Option<usize>,
    /// Its call shape beside the parameters: which of them a call must
    /// pass, where positional and keyword-only ones start, its positional
    /// collector, and whether it declares a keyword one, by which a call
    /// through a bound binds its arguments and builds its collector.
    pub required: Vec<bool>,
    pub positional_only: Option<usize>,
    pub keyword_only: Option<usize>,
    pub variadic: Option<DeclaredCollector>,
    pub has_kw_variadic: bool,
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
}

impl TraitRequirement {
    /// The operand layout a call through a bound passes, its receiver
    /// aside, as [`FunctionDeclaration::call_layout`].
    pub fn call_layout(&self) -> CallLayout {
        CallLayout::new(
            self.param_names.len(),
            self.variadic.map(|_| self.variadic_index),
            self.has_kw_variadic,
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

/// A collector a signature declares, which `param_names` and
/// `param_conventions` leave out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DeclaredCollector {
    /// A `var` one owns what it collects.
    pub convention: Option<ArgConvention>,
}

/// What a function's declaration says beside its types ([`FunctionTypes`]).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FunctionDeclaration {
    /// A package record leaves it to the function's directory row, so no
    /// other encoding may rely on it.
    #[serde(skip)]
    pub lowered_name: String,
    pub param_names: Vec<String>,
    pub required: Vec<bool>,
    /// Its positional collector, `*args` ([`FunctionTypes::variadic`]).
    pub variadic: Option<DeclaredCollector>,
    pub variadic_index: Option<usize>,
    /// Its keyword collector, `**kwargs` ([`FunctionTypes::kw_variadic`]).
    pub kw_variadic: Option<DeclaredCollector>,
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
    /// `param_names`. Effective per-call `ref` access may narrow to `Read`.
    pub param_conventions: Vec<Option<ArgConvention>>,
    /// How many implicit origins the signature declares, its receiver's
    /// first and its collectors' among them, upstream's
    /// `numImplicitOriginDecls`: `*[0,k]` names the `k`-th.
    pub implicit_origins: u32,
    /// Upstream's `refresult` effect: whether a `ref` clause makes
    /// [`FunctionTypes::result`] a `!lit.ref`. A function may return a `!lit.ref` as its value, so the
    /// type alone does not say it.
    pub returns_reference: bool,
    /// How the result is passed: [`ResultConvention::Slot`] when it is in
    /// memory, upstream's `hasMemoryOnlyResult`, a trailing `byref_result`
    /// input after every argument, the body's last parameter slot
    /// ([`SlotParameter::Result`]), which the result initializes and a
    /// lowered call passes the address of. Otherwise the function returns
    /// its result as its value. An initializer's `out self` is its result,
    /// typed its struct: in memory when the struct is not
    /// register-passable or the initializer raises.
    #[serde(default)]
    pub result_convention: ResultConvention,
    /// Checked raising contract, whose declared error type is
    /// [`FunctionTypes::error`].
    pub raises: bool,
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
    /// A free function `lowered_name` of the required positional parameters
    /// `param_names` under the default convention, which does not raise.
    pub fn positional(lowered_name: &str, param_names: Vec<String>) -> Self {
        let count = param_names.len();
        Self {
            lowered_name: lowered_name.to_string(),
            param_names,
            required: vec![true; count],
            variadic: None,
            variadic_index: None,
            kw_variadic: None,
            positional_only: None,
            keyword_only: None,
            param_decls: Vec::new(),
            has_receiver: false,
            receiver_convention: None,
            param_conventions: vec![None; count],
            implicit_origins: 0,
            returns_reference: false,
            result_convention: ResultConvention::Direct,
            raises: false,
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
        self.param_names.len()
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
            self.variadic.map(|_| self.variadic_index),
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
    functions: &[DeclaredFunction],
    structs: &[DeclaredStruct],
    traits: &[DeclaredTrait],
) -> OverloadSets {
    let traits = || traits.iter().map(|declared| &declared.declaration);
    let requirements: Vec<(String, usize)> = traits()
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
        .flat_map(|DeclaredStruct { declaration, .. }| {
            declaration
                .provided_defaults
                .iter()
                .map(|(method, arity)| (format!("{}.{method}", declaration.name), *arity))
        })
        .collect();
    let is_trait = |owner: &str| traits().any(|declaration| declaration.name == owner);
    OverloadSets::declared(
        functions
            .iter()
            .filter_map(|declared| declared.declaration.overload_member())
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
        param_conventions: vec![None],
        variadic_index: None,
        required: vec![true],
        positional_only: None,
        keyword_only: Some(0),
        variadic: None,
        has_kw_variadic: false,
        receiver_convention: Some(ArgConvention::Out),
        receiver_ref: None,
        implicit_origins: 1,
        param_decls: Vec::new(),
    }
}

/// `Copyable`'s `copy(self) -> Self`, with a `read` receiver.
fn copy_requirement() -> TraitRequirement {
    TraitRequirement {
        name: "copy".to_string(),
        arity: 0,
        dispatch: method_symbol(TRAIT_DISPATCH, "copy", &SignatureKey::from_tys([])),
        param_names: Vec::new(),
        param_conventions: Vec::new(),
        variadic_index: None,
        required: Vec::new(),
        positional_only: None,
        keyword_only: None,
        variadic: None,
        has_kw_variadic: false,
        receiver_convention: None,
        receiver_ref: Some(read_self()),
        implicit_origins: 1,
        param_decls: Vec::new(),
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
        param_conventions: Vec::new(),
        variadic_index: None,
        required: Vec::new(),
        positional_only: None,
        keyword_only: None,
        variadic: None,
        has_kw_variadic: false,
        receiver_convention: Some(ArgConvention::Deinit),
        receiver_ref: Some(RefTy::implicit(Ty::self_type(), 0, Mutability::Mutable)),
        implicit_origins: 1,
        param_decls: Vec::new(),
    }
}

#[cfg(test)]
pub mod tests {
    //! A struct's declaration as a test writes it.

    use super::*;
    use crate::mojito::PayloadAssociatedParameter;
    use crate::types::import_type;

    /// A struct's declaration, its types spelled in no context.
    #[derive(Clone)]
    pub struct WrittenStruct {
        pub declaration: StructDeclaration,
        pub fields: Vec<(String, Ty)>,
        pub associated: Vec<(String, Ty)>,
        pub parameterized: Vec<(String, Vec<PayloadAssociatedParameter>, Ty)>,
    }

    impl WrittenStruct {
        /// A struct `name` of `param_decls` that declares its `fields` alone.
        pub fn new(name: &str, param_decls: Vec<ParamDecl>, fields: Vec<(String, Ty)>) -> Self {
            Self {
                declaration: StructDeclaration {
                    name: name.to_string(),
                    module: String::new(),
                    param_decls,
                    explicit_destructors: HashMap::new(),
                    provided_defaults: Vec::new(),
                    explicit_destroy: None,
                    conformances: Vec::new(),
                    declared: Vec::new(),
                    register_passable: false,
                    transparent_wrapper: false,
                    associated_values: Vec::new(),
                    parameterized_associated_values: Vec::new(),
                    members: Vec::new(),
                    witness_tables: Vec::new(),
                },
                fields,
                associated: Vec::new(),
                parameterized: Vec::new(),
            }
        }

        /// The declaration, its types nodes of `ctx`.
        pub fn declared(&self, ctx: &Context) -> DeclaredStruct {
            let held = |ty: &Ty| import_type(ctx, ty).expect("imports");
            let members = |members: &[(String, Ty)]| {
                (members.iter().map(|(name, ty)| (name.clone(), held(ty)))).collect()
            };
            DeclaredStruct {
                declaration: self.declaration.clone(),
                types: StructTypes {
                    fields: members(&self.fields),
                    associated: members(&self.associated),
                    parameterized: (self.parameterized.iter())
                        .map(|(name, params, template)| PayloadAssociatedType {
                            name: name.clone(),
                            params: params.clone(),
                            template: held(template),
                        })
                        .collect(),
                },
            }
        }
    }
}
