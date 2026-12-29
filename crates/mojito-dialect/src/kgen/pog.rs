//! Upstream KGEN's argument and parameter lists (`KGENAttrs.td`):
//! `#kgen.pog_list`, its `#kgen.pog_metadata` entries, and the
//! `#kgen.constraint` body constraints a generator's list holds.
//!
//! A `!kgen.func`'s argument list and a `!kgen.generator`'s parameter list
//! are both a [`PogList`]: one [`PogMetadata`] per input, with its name,
//! [`PassingKind`], [`VariadicKind`], and default. A parameter declaration
//! keeps fields the list has no slot for; those are the generator's
//! [`DeclExtra`].
//!
//! Recursive payloads ([`ConstraintPayload`], [`CallableDefaultPayload`])
//! are uniqued, so equal subtrees share one payload, as a parameter
//! expression's do ([`super::param`]).

use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use crate::declaration::CheckedConst;
use mojito_types::types::{CallableDefault, ConstraintOperand, GenericConstraint};

use super::param::value::{PayloadValue, float_literal, import_value, int_literal};
use super::param::{ParamKey, PayloadBinder, PayloadLifecycle, PayloadPackPredicate, import_key};
use crate::types::{PayloadTyArg, import_ty_args, import_type};

/// One constraint's node in a Pliron context.
pub type ConstraintKey = Uniqued<ConstraintPayload>;

/// The clause that holds everywhere, `True`.
pub fn always(ctx: &Context) -> ConstraintKey {
    ConstraintKey::new(ctx, ConstraintPayload::Bool(true))
}

/// Whether `clause` is [`always`]'s.
pub fn is_always(ctx: &Context, clause: ConstraintKey) -> bool {
    matches!(clause.get(ctx), ConstraintPayload::Bool(true))
}

/// One callable default's node in a Pliron context.
pub type CallableDefaultKey = Uniqued<CallableDefaultPayload>;

/// One function argument default's node in a Pliron context.
pub type ArgDefaultKey = Uniqued<ArgDefaultPayload>;

/// `#kgen.pog_list<[pogs] {bodyConstraints}>`. A function's argument list
/// holds no constraints. `origVariadicConvention` has no field here: Mojito
/// keeps no collector's convention.
#[format("`<[` vec($pogs, CharSpace(`,`)) `] {` vec($body_constraints, CharSpace(`,`)) `}>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PogList {
    pub pogs: Vec<PogMetadata>,
    pub body_constraints: Vec<BodyConstraint>,
}

/// `#kgen.pog_metadata<name, passingKind, variadic, default?>`.
#[format("`<` $name `, ` $passing `, ` $variadic `, ` $default `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PogMetadata {
    pub name: String,
    pub passing: PassingKind,
    pub variadic: VariadicKind,
    pub default: PogDefault,
}

/// Upstream's `PassingKind`: how an argument or parameter may be passed.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PassingKind {
    /// `pos_or_kw`.
    PosOrKw,
    /// `pos`: declared before a `/`.
    Pos,
    /// `kw`: declared after a `*` or a collector.
    Kw,
    /// `implicit`: a `byref_error` or `byref_result` argument.
    Implicit,
    /// `inferred`: declared before a `//`.
    Inferred,
}

/// Upstream's `VariadicKind`.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum VariadicKind {
    /// `not_vararg`.
    NotVararg,
    /// `pos_vararg`: `*x: T`.
    PosVararg,
    /// `pack_vararg`: `*x: *Ts`.
    PackVararg,
    /// `kw_vararg`: `**x: T`.
    KwVararg,
}

/// A pog's optional `defaultValue`, one typed attribute upstream.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PogDefault {
    /// No default.
    Absent,
    /// A function argument's default, whose value a function type does not
    /// keep: only that it has one.
    Elided,
    /// A value parameter's default expression.
    Value(ParamKey),
    /// A type parameter's default (`#kgen.type`).
    Type(TypeHandle),
    /// A callable value parameter's default.
    Callable(CallableDefaultKey),
    /// A function argument's default, as its declaration keeps it.
    Argument(ArgDefaultKey),
    /// A function value type's default: the one the function `symbol`
    /// declares for the argument, applied to `arguments`.
    #[format("`<` $symbol ` [` vec($arguments, CharSpace(`,`)) `]>`")]
    Declared {
        symbol: String,
        arguments: Vec<PayloadTyArg>,
    },
}

/// One `where` constraint of a generator's body, with its declaration.
///
/// Upstream's list holds the constraints alone; the declaration holds each on
/// the parameter that states it, or on the function for its own `where`
/// clauses.
#[format("`<` $decl `, ` $constraint `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct BodyConstraint {
    pub decl: ConstraintOwner,
    pub constraint: ConstraintKey,
}

/// Whose `where` clause a [`BodyConstraint`] is.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum ConstraintOwner {
    /// The parameter declaration at this index's.
    Decl(u64),
    /// The function's own, a struct member's availability
    /// ([`crate::declaration::FunctionTypes::availability`]).
    Function,
}

/// A structured `where` constraint ([`GenericConstraint`]).
///
/// Upstream's `#kgen.constraint` holds an `i1` parameter expression, a location, and an
/// optional message; Mojito keeps the proposition's structure, and a location
/// where a function type states the clause.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum ConstraintPayload {
    /// `#kgen.constraint`'s optional message over its proposition.
    #[format("`<` $condition `, ` $message `>`")]
    WithMessage {
        condition: ConstraintKey,
        message: String,
    },
    /// `#kgen.constraint`'s location: the file and byte range a function
    /// type's clause is written at.
    #[format("`<` $clause `, ` $file `, ` $start `, ` $end `>`")]
    Located {
        clause: ConstraintKey,
        file: String,
        start: u64,
        end: u64,
    },
    /// `#kgen.type_conforms_to_trait`.
    #[format("`<` $operand `, ` $trait_name `>`")]
    Conforms {
        operand: PayloadOperand,
        trait_name: String,
    },
    /// A type list's `any`/`all` over a predicate.
    #[format("`<` $operand `, ` $predicate `, ` $all `>`")]
    PackPredicate {
        operand: PayloadOperand,
        predicate: PayloadPackPredicate,
        all: bool,
    },
    /// A type list's `contains`.
    #[format("`<` $operand `, ` $element `>`")]
    PackContains {
        operand: PayloadOperand,
        element: PayloadOperand,
    },
    #[format("`<` $lifecycle `, ` $operand `>`")]
    Trivial {
        lifecycle: PayloadLifecycle,
        operand: PayloadOperand,
    },
    #[format("`<` $0 `, ` $1 `>`")]
    Eq(PayloadOperand, PayloadOperand),
    #[format("`<` $0 `, ` $1 `>`")]
    Ne(PayloadOperand, PayloadOperand),
    #[format("`<` $0 `, ` $1 `>`")]
    Lt(PayloadOperand, PayloadOperand),
    #[format("`<` $0 `, ` $1 `>`")]
    Le(PayloadOperand, PayloadOperand),
    #[format("`<` $0 `, ` $1 `>`")]
    Gt(PayloadOperand, PayloadOperand),
    #[format("`<` $0 `, ` $1 `>`")]
    Ge(PayloadOperand, PayloadOperand),
    #[format("`<` $0 `, ` $1 `>`")]
    And(ConstraintKey, ConstraintKey),
    #[format("`<` $0 `, ` $1 `>`")]
    Or(ConstraintKey, ConstraintKey),
    Not(ConstraintKey),
    Bool(bool),
}

/// A constraint's operand ([`ConstraintOperand`]). A boxed operand is a
/// one-element list, as Pliron prints no `Box`.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadOperand {
    /// `#kgen.param.decl.ref`.
    Param(PayloadBinder),
    Value(PayloadValue),
    /// `#kgen.type`.
    Type(TypeHandle),
    /// `#kgen.param_list.size` over a type list.
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    PackLength(Vec<Self>),
    /// A pack binder's type list.
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    Values(Vec<Self>),
    Expr(ParamKey),
}

/// A callable parameter's default ([`CallableDefault`]).
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum CallableDefaultPayload {
    /// `#kgen.func.symbol`, with the arguments its bracket bound.
    #[format("`<` $symbol ` [` vec($arguments, CharSpace(`,`)) `]>`")]
    Symbol {
        symbol: String,
        arguments: Vec<PayloadTyArg>,
    },
    /// `#kgen.param.decl.ref` to an earlier callable parameter.
    Parameter(PayloadBinder),
    /// A selection between two defaults on a `Bool` expression.
    #[format("`<` $condition `, ` $then_value `, ` $else_value `>`")]
    If {
        condition: ParamKey,
        then_value: CallableDefaultKey,
        else_value: CallableDefaultKey,
    },
}

/// A function argument's default.
///
/// It is a folded literal ([`CheckedConst`]), an `@implicit` conversion of one, or the
/// compile-time application of the function the emitter lowers the default
/// expression as. Upstream's pog holds the folded default's typed attribute,
/// or the expression's.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum ArgDefaultPayload {
    /// An integer literal's decimal digits.
    Int(String),
    /// A float literal's exact text.
    Float(String),
    Bool(bool),
    String(String),
    None,
    /// The converting constructor `target` run on `arg`.
    #[format("`<` $target `, ` $arg `, ` $parameter ` [` vec($arguments, CharSpace(`,`)) `]>`")]
    Construct {
        target: String,
        arg: ArgDefaultKey,
        parameter: OptionalType,
        arguments: Vec<PayloadTyArg>,
    },
    /// The zero-parameter function `function` at `arguments`.
    #[format("`<` $function ` [` vec($arguments, CharSpace(`,`)) `]>`")]
    Evaluate {
        function: String,
        arguments: Vec<PayloadTyArg>,
    },
}

impl ArgDefaultPayload {
    /// The literal a conversion default converts, or the default itself.
    pub fn unconverted<'c>(&'c self, ctx: &'c Context) -> &'c Self {
        match self {
            Self::Construct { arg, .. } => arg.get(ctx).unconverted(ctx),
            _ => self,
        }
    }

    /// The literal the default is; `None` for one that runs code, or a number
    /// whose text is no literal.
    pub fn literal(&self) -> Option<CheckedConst> {
        Some(match self {
            Self::Int(digits) => CheckedConst::Int(int_literal(digits).ok()?),
            Self::Float(text) => CheckedConst::Float(float_literal(text).ok()?),
            Self::Bool(value) => CheckedConst::Bool(*value),
            Self::String(value) => CheckedConst::String(value.clone()),
            Self::None => CheckedConst::None,
            Self::Construct { .. } | Self::Evaluate { .. } => return None,
        })
    }
}

impl From<&CheckedConst> for ArgDefaultPayload {
    fn from(literal: &CheckedConst) -> Self {
        match literal {
            CheckedConst::Int(literal) => Self::Int(literal.to_string()),
            CheckedConst::Float(literal) => Self::Float(literal.to_string()),
            CheckedConst::Bool(value) => Self::Bool(*value),
            CheckedConst::String(value) => Self::String(value.clone()),
            CheckedConst::None => Self::None,
        }
    }
}

/// What a generator's parameter declaration keeps beyond its input type and
/// its pog: the binder's identity, which upstream gives by position, and
/// the fields upstream's input type would carry instead.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum DeclExtra {
    /// A type binder, with the trait-valued binder bounding it and its
    /// callable contract, which upstream gives as the input type
    /// (`!kgen.param<…>`, a function type).
    #[format("`<` $owner `, ` $slot `, ` $trait_param `, ` $callable_bound `>`")]
    Type {
        owner: String,
        slot: u64,
        trait_param: OptionalBinder,
        callable_bound: OptionalType,
    },
    #[format("`<` $owner `, ` $slot `>`")]
    Value { owner: String, slot: u64 },
    /// An origin binder, with the number a signature names it by, whether
    /// it holds the raw `!lit.origin<m>`, and its raw `_mlir_origin`
    /// binder's number.
    #[format("`<` $owner `, ` $slot `, ` $origin `, ` $lit `, ` $mlir_origin `>`")]
    Origin {
        owner: String,
        slot: u64,
        origin: u32,
        lit: bool,
        mlir_origin: OptionalNumber,
    },
}

impl DeclExtra {
    /// The declared binder's identity: its owner, and its slot there.
    pub fn id(&self) -> (&str, u64) {
        let (Self::Type { owner, slot, .. }
        | Self::Value { owner, slot }
        | Self::Origin { owner, slot, .. }) = self;
        (owner, *slot)
    }

    /// Declare the parameter as `id` instead ([`Self::id`]).
    pub fn set_id(&mut self, id: (String, u64)) {
        let (Self::Type { owner, slot, .. }
        | Self::Value { owner, slot }
        | Self::Origin { owner, slot, .. }) = self;
        (*owner, *slot) = id;
    }
}

/// An optional binder.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum OptionalBinder {
    Absent,
    Some(PayloadBinder),
}

/// An optional type.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum OptionalType {
    Absent,
    Some(TypeHandle),
}

/// An optional origin number.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum OptionalNumber {
    Absent,
    Some(u32),
}

/// Save `constraint` in `ctx`, children first, as it is.
pub fn import_constraint(ctx: &Context, constraint: &GenericConstraint) -> Result<ConstraintKey> {
    let operand = |operand: &ConstraintOperand| import_operand(ctx, operand);
    let child = |constraint: &GenericConstraint| import_constraint(ctx, constraint);
    let node = match constraint {
        GenericConstraint::WithMessage(condition, message) => ConstraintPayload::WithMessage {
            condition: child(condition)?,
            message: message.clone(),
        },
        GenericConstraint::Located(clause, location) => ConstraintPayload::Located {
            clause: child(clause)?,
            file: location.source.clone().unwrap_or_default(),
            start: location.span.0 as u64,
            end: location.span.1 as u64,
        },
        GenericConstraint::Conforms {
            operand: subject,
            trait_name,
        } => ConstraintPayload::Conforms {
            operand: operand(subject)?,
            trait_name: trait_name.clone(),
        },
        GenericConstraint::PackPredicate {
            operand: subject,
            predicate,
            all,
        } => ConstraintPayload::PackPredicate {
            operand: operand(subject)?,
            predicate: PayloadPackPredicate::import(predicate),
            all: *all,
        },
        GenericConstraint::PackContains {
            operand: subject,
            element,
        } => ConstraintPayload::PackContains {
            operand: operand(subject)?,
            element: operand(element)?,
        },
        GenericConstraint::Trivial(lifecycle, subject) => ConstraintPayload::Trivial {
            lifecycle: PayloadLifecycle::from_lifecycle(*lifecycle),
            operand: operand(subject)?,
        },
        GenericConstraint::Eq(left, right) => {
            ConstraintPayload::Eq(operand(left)?, operand(right)?)
        }
        GenericConstraint::Ne(left, right) => {
            ConstraintPayload::Ne(operand(left)?, operand(right)?)
        }
        GenericConstraint::Lt(left, right) => {
            ConstraintPayload::Lt(operand(left)?, operand(right)?)
        }
        GenericConstraint::Le(left, right) => {
            ConstraintPayload::Le(operand(left)?, operand(right)?)
        }
        GenericConstraint::Gt(left, right) => {
            ConstraintPayload::Gt(operand(left)?, operand(right)?)
        }
        GenericConstraint::Ge(left, right) => {
            ConstraintPayload::Ge(operand(left)?, operand(right)?)
        }
        GenericConstraint::And(left, right) => ConstraintPayload::And(child(left)?, child(right)?),
        GenericConstraint::Or(left, right) => ConstraintPayload::Or(child(left)?, child(right)?),
        GenericConstraint::Not(inner) => ConstraintPayload::Not(child(inner)?),
        GenericConstraint::Bool(value) => ConstraintPayload::Bool(*value),
    };
    Ok(Uniqued::new(ctx, node))
}

/// Save `default` in `ctx`, children first.
pub fn import_callable_default(
    ctx: &Context,
    default: &CallableDefault,
) -> Result<CallableDefaultKey> {
    let node = match default {
        CallableDefault::Symbol(reference) => CallableDefaultPayload::Symbol {
            symbol: reference.symbol.as_str().to_string(),
            arguments: import_ty_args(ctx, &reference.arguments)?,
        },
        CallableDefault::Parameter(reference) => {
            CallableDefaultPayload::Parameter(PayloadBinder::from_ref(reference))
        }
        CallableDefault::If {
            condition,
            then_value,
            else_value,
        } => CallableDefaultPayload::If {
            condition: import_key(ctx, condition)?,
            then_value: import_callable_default(ctx, then_value)?,
            else_value: import_callable_default(ctx, else_value)?,
        },
    };
    Ok(Uniqued::new(ctx, node))
}

fn import_operand(ctx: &Context, operand: &ConstraintOperand) -> Result<PayloadOperand> {
    Ok(match operand {
        ConstraintOperand::Param(reference) => {
            PayloadOperand::Param(PayloadBinder::from_ref(reference))
        }
        ConstraintOperand::Value(value) => PayloadOperand::Value(import_value(ctx, value)?),
        ConstraintOperand::Type(ty) => PayloadOperand::Type(import_type(ctx, ty)?),
        ConstraintOperand::PackLength(inner) => {
            PayloadOperand::PackLength(vec![import_operand(ctx, inner)?])
        }
        ConstraintOperand::Values(inner) => {
            PayloadOperand::Values(vec![import_operand(ctx, inner)?])
        }
        ConstraintOperand::Expr(expr) => PayloadOperand::Expr(import_key(ctx, expr)?),
    })
}
