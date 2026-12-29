//! The parameters a call binds its arguments to, and which of them take
//! ownership.
//!
//! Upstream's `lit.call` carries its callee's `!lit.fn` signature; the ops
//! name a callee instead, a declared function, a trait requirement, or a
//! `def(...)` bound's signature, and a [`CalleeSignature`] is what any of
//! them says of the call's operands. It binds each argument
//! ([`ArgumentBinding`]), and an argument a `var` or `deinit` parameter takes
//! ([`owned_convention`]) ends an owned register ([`owned_register`]).

use std::borrow::Cow;

use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::context::Context;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use crate::declaration::SlotParameter;
use std::collections::HashMap;

use mojito_ast::ast::ArgConvention;
use mojito_ast::call::{
    CallLayout, CallSlots, CallVariadics, LayoutSlot, MatchError, match_call_slots,
};
use mojito_symbol::symbol::{
    is_callable_contract_dispatch, is_inflated_function_name, is_trait_dispatch_symbol,
};

use crate::kgen::func::PayloadConvention;
use crate::kgen::module::KgenModule;
use crate::kgen::param::value::PayloadValue;
use crate::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use crate::kgen::pog::{
    ArgDefaultKey, ConstraintOwner, PassingKind, PogDefault, PogList, PogMetadata, VariadicKind,
};
use crate::kgen::types::{
    FuncType, GeneratorType, NeverType, NoneType, ParamListType, ParamType, ParamTypeBody, TypeType,
};
use crate::kgen::utils::{function, signature_types};
use crate::lit::origin::{OriginKey, OriginPayload, root_and_path};
use crate::lit::type_decl_info::{TypeDeclInfo, is_parametric_function, parameter_bounds};
use crate::lit::types::{MetaType, OriginMutSlot, RefType, StructType, TraitType};
use crate::mangling::requirement_target;
use crate::mojito::slot::{peeled, referent};
use crate::types::{PayloadTyArg, dyn_cast, isa};

/// What a callee's signature says of the operands a call passes it, read
/// from the inputs of its `!kgen.func`.
///
/// The default takes no operand and returns no result in memory, as an
/// undeclared body does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalleeSignature {
    /// A method's or a requirement's `self`.
    pub receiver: Option<Input>,
    /// The regular parameters, in declaration order.
    pub parameters: Vec<Input>,
    /// Whether each regular parameter has no default.
    pub required: Vec<bool>,
    /// The positional collector, `*args`.
    pub collector: Option<Input>,
    /// The keyword collector, `**kwargs`, which Mojo spells `var`.
    pub keyword_collector: Option<Input>,
    /// The `byref_result` input the result initializes, of the result's type.
    pub result: Option<Input>,
    /// The operand layout a call passes, its receiver aside.
    pub layout: CallLayout,
    /// Whether it is a trait requirement's, which spells its parameters over
    /// `Self`, so an operand's type is its parameter's at the call.
    pub requirement: bool,
}

impl Default for CalleeSignature {
    fn default() -> Self {
        Self {
            receiver: None,
            parameters: Vec::new(),
            required: Vec::new(),
            collector: None,
            keyword_collector: None,
            result: None,
            layout: CallLayout::new(0, None, false),
            requirement: false,
        }
    }
}

impl CalleeSignature {
    /// The signature of the declared function whose generator is `generator`,
    /// its first input its receiver when it is a `method`. `None` for a type
    /// that is no function's.
    pub fn of_declaration(ctx: &Context, generator: TypeHandle, method: bool) -> Option<Self> {
        Self::read(ctx, &function(ctx, generator)?, method, InputAddress::Value)
    }

    /// The signature of a trait requirement whose generator is `generator`.
    pub fn of_requirement(ctx: &Context, generator: TypeHandle) -> Option<Self> {
        let mut signature = Self::of_declaration(ctx, generator, true)?;
        signature.requirement = true;
        Some(signature)
    }

    /// The signature a call through a value of the function type `func` binds,
    /// which is no receiver of it.
    pub fn of_value(ctx: &Context, func: &FuncType) -> Option<Self> {
        Self::read(ctx, func, false, InputAddress::Unstated)
    }

    /// The signature a method, operator, or subscript call of `target` binds
    /// over a receiver of type `receiver`.
    ///
    /// It is its declaration's, or for a call through a bound, that of the
    /// requirement the bound trait or a parent declares. The bound is the one
    /// the call records it was selected through (`refined_bound`, upstream's
    /// downcast receiver), else the receiver type parameter's own, or its
    /// `def(...)` bound.
    ///
    /// # Errors
    ///
    /// As [`KgenModule::callee`] and [`KgenModule::call_requirement`].
    pub fn resolve<'m>(
        ctx: &Context,
        module: &'m KgenModule,
        target: &str,
        receiver: Option<TypeHandle>,
        refined_bound: Option<&[String]>,
    ) -> Result<Option<Cow<'m, Self>>> {
        if let Some(callee) = module.callee(ctx, target)? {
            return Ok(Some(Cow::Borrowed(&callee.operands)));
        }
        if let Some(generator) = module.call_requirement(ctx, target, receiver, refined_bound)? {
            return Ok(Self::of_requirement(ctx, generator).map(Cow::Owned));
        }
        Ok(receiver
            .and_then(|receiver| callable_bound_requirement(ctx, receiver, target))
            .and_then(|bound| Self::of_value(ctx, &function(ctx, bound)?))
            .map(Cow::Owned))
    }

    /// The signature of the requirement a `kgen.call_param` of `trait_name`'s
    /// `requirement` binds.
    ///
    /// # Errors
    ///
    /// As [`KgenModule::witness_signature`].
    pub fn witness(
        ctx: &Context,
        module: &KgenModule,
        trait_name: &str,
        requirement: &str,
    ) -> Result<Option<Self>> {
        Ok(module
            .witness_signature(ctx, trait_name, requirement)?
            .and_then(|generator| Self::of_requirement(ctx, generator)))
    }

    /// The parameter slots a body binds: its receiver, its regular
    /// parameters, its collectors, and its `byref_result`.
    pub const fn slot_count(&self) -> usize {
        self.receiver.is_some() as usize + self.layout.len() + self.result.is_some() as usize
    }

    /// The parameter slot `slot` of a body binds, and what kind it is; `None`
    /// past the last.
    pub fn slot(&self, slot: usize) -> Option<(SlotParameter, Input)> {
        let Some(index) = slot.checked_sub(usize::from(self.receiver.is_some())) else {
            return Some((SlotParameter::Receiver, self.receiver?));
        };
        match self.layout.slot(index) {
            Some(LayoutSlot::Regular(position)) => Some((
                SlotParameter::Position(position),
                *self.parameters.get(position)?,
            )),
            Some(LayoutSlot::Variadic) => Some((SlotParameter::Variadic, self.collector?)),
            Some(LayoutSlot::KwVariadic) => {
                Some((SlotParameter::KwVariadic, self.keyword_collector?))
            }
            None if index == self.layout.len() => Some((SlotParameter::Result, self.result?)),
            None => None,
        }
    }

    /// The convention slot `slot` of a body binds by.
    pub fn convention(&self, slot: usize) -> Option<ArgConvention> {
        self.slot(slot)?.1.convention
    }

    /// Whether slot `slot` of a body is consuming (`var`): the callee owns,
    /// and drops, the value.
    pub fn is_owned(&self, slot: usize) -> bool {
        self.convention(slot) == Some(ArgConvention::Var)
    }

    /// Whether slot `slot` of a body is a `deinit` parameter, consumed at
    /// its drop point without its whole-value `__deinit__`.
    pub fn is_deinit(&self, slot: usize) -> bool {
        self.convention(slot) == Some(ArgConvention::Deinit)
    }

    /// Whether slot `slot` of a body is a written-back reference
    /// (`mut`/`ref`).
    pub fn is_ref(&self, slot: usize) -> bool {
        ArgConvention::is_reference(self.convention(slot))
    }

    /// The type slot `slot` of a body binds: a regular parameter's or the
    /// result's as declared, and the receiver's or a collector's as `entry`,
    /// the body's own entry register, types it.
    pub fn slot_ty(&self, slot: usize, entry: Option<TypeHandle>) -> Option<TypeHandle> {
        let (parameter, input) = self.slot(slot)?;
        match parameter {
            SlotParameter::Position(_) | SlotParameter::Result => Some(input.ty),
            SlotParameter::Receiver | SlotParameter::Variadic | SlotParameter::KwVariadic => entry,
        }
    }

    /// Whether parameter `slot` takes ownership of its argument: a `var` or
    /// `deinit` convention, upstream's owned argument conventions.
    pub fn consumes(&self, slot: usize) -> bool {
        self.parameters
            .get(slot)
            .is_some_and(|input| owned_convention(input.convention))
    }

    /// Whether the receiver takes ownership of its argument.
    pub fn consumes_receiver(&self) -> bool {
        self.receiver
            .is_some_and(|input| owned_convention(input.convention))
    }

    /// Whether the argument `binding` binds is one its parameter takes
    /// ownership of.
    pub fn consumes_binding(&self, binding: ArgumentBinding) -> bool {
        let collector = match binding {
            ArgumentBinding::Slot(slot) => return self.consumes(slot),
            ArgumentBinding::Collector => self.collector,
            ArgumentBinding::Unbound => self.keyword_collector,
        };
        collector.is_some_and(|input| owned_convention(input.convention))
    }

    /// The parameter each of `count` arguments binds: the slot of its
    /// position in the callee's layout, the spread pack at `spread` the
    /// positional collector, and the keyword collector's operand that
    /// collector. An operand past the layout, of a call whose overflow is
    /// not yet collected, binds the positional collector from its first
    /// slot on.
    pub fn bind_arguments(&self, count: usize, spread: Option<usize>) -> Vec<ArgumentBinding> {
        (0..count)
            .map(|index| match self.layout.slot(index) {
                _ if spread == Some(index) => ArgumentBinding::Collector,
                Some(LayoutSlot::Regular(slot)) => ArgumentBinding::Slot(slot),
                Some(LayoutSlot::Variadic) => ArgumentBinding::Collector,
                Some(LayoutSlot::KwVariadic) => ArgumentBinding::Unbound,
                None if self
                    .layout
                    .variadic
                    .is_some_and(|collector| index >= collector) =>
                {
                    ArgumentBinding::Collector
                }
                None => ArgumentBinding::Slot(index),
            })
            .collect()
    }

    /// Whether the call takes ownership of an argument bound by `binding`,
    /// passed by address when `placed`: one bound by value to an owned
    /// parameter, or with `collectors` to an owned collector.
    pub fn takes(&self, binding: ArgumentBinding, placed: bool, collectors: bool) -> bool {
        !placed
            && (collectors || matches!(binding, ArgumentBinding::Slot(_)))
            && self.consumes_binding(binding)
    }

    /// The signature `func` spells, its first input a receiver when it is a
    /// `method` and an input typed by its value passed as `bare` says. Its implicit error argument, which no operand binds, is left
    /// out.
    fn read(ctx: &Context, func: &FuncType, method: bool, bare: InputAddress) -> Option<Self> {
        let inputs = dyn_cast::<FunctionType>(ctx, func.values)?.arg_types();
        let mut read = Self::default();
        let mut variadic = None;
        for ((ty, pog), convention) in inputs
            .into_iter()
            .zip(&func.args.pogs)
            .zip(&func.metadata.conventions)
        {
            let convention = convention.export().ok().flatten();
            let input = Input::new(ctx, ty, convention, bare);
            match pog.variadic {
                VariadicKind::NotVararg if pog.passing == PassingKind::Implicit => {
                    if convention == Some(ArgConvention::Out) {
                        read.result = Some(input);
                    }
                }
                VariadicKind::NotVararg => {
                    if method && read.receiver.is_none() {
                        read.receiver = Some(input);
                    } else {
                        read.parameters.push(input);
                        read.required.push(pog.default == PogDefault::Absent);
                    }
                }
                VariadicKind::PosVararg | VariadicKind::PackVararg => {
                    variadic = Some(Some(read.parameters.len()));
                    read.collector = Some(input);
                }
                VariadicKind::KwVararg => {
                    read.keyword_collector =
                        Some(Input::new(ctx, ty, Some(ArgConvention::Var), bare));
                }
            }
        }
        read.layout = CallLayout::new(
            read.parameters.len(),
            variadic,
            read.keyword_collector.is_some(),
        );
        Some(read)
    }
}

/// What a call binds its arguments by: its callee's declared parameters
/// and collectors, or, for a call through a bound whose requirement has no
/// body, the requirement's.
///
/// The parameters are the regular ones, a receiver aside, as the callee's
/// `!kgen.func` lists them.
#[derive(Debug, Clone)]
pub struct CallShape {
    pub names: Vec<String>,
    /// The default of each parameter whose value its signature holds.
    pub defaults: Vec<Option<ArgDefaultKey>>,
    pub positional_only: Option<usize>,
    pub keyword_only: Option<usize>,
    /// The callee's own compile-time parameters; `None` for a function value,
    /// whose type names none of them.
    pub params: Option<GeneratorType>,
    /// What the callee says of each parameter and collector, and the operand
    /// layout the placed call passes.
    pub operands: CalleeSignature,
}

impl CallShape {
    /// The shape of a call through a value of the function type `func`, which
    /// names its parameters and collectors but none of its callee's
    /// compile-time parameters. `None` for a type of no argument list.
    pub fn of_value(ctx: &Context, func: &FuncType) -> Option<Self> {
        Some(Self::read(
            func,
            None,
            CalleeSignature::of_value(ctx, func)?,
        ))
    }

    /// The type of the elements the callee's `*args` collects.
    pub fn variadic(&self) -> Option<TypeHandle> {
        self.operands.collector.map(|input| input.ty)
    }

    /// The convention of the callee's `*args`.
    pub fn variadic_convention(&self) -> Option<ArgConvention> {
        self.operands.collector?.convention
    }

    /// The type of the elements the callee's `**kwargs` collects.
    pub fn kw_variadic(&self) -> Option<TypeHandle> {
        self.operands.keyword_collector.map(|input| input.ty)
    }

    /// The slots a call passing `positional` arguments and the keyword
    /// arguments `keywords` names binds, its first `leading` parameters
    /// bound already (a function value's captures).
    ///
    /// # Errors
    ///
    /// Why the arguments do not bind.
    pub fn match_slots(
        &self,
        leading: usize,
        positional: usize,
        keywords: &[&str],
    ) -> std::result::Result<CallSlots, MatchError> {
        match_call_slots(
            self.names.get(leading..).unwrap_or_default(),
            self.operands.required.get(leading..).unwrap_or_default(),
            self.positional_only
                .and_then(|limit| limit.checked_sub(leading)),
            self.keyword_only
                .and_then(|limit| limit.checked_sub(leading)),
            positional,
            keywords,
            CallVariadics {
                positional: self.operands.collector.is_some(),
                keyword: self.operands.keyword_collector.is_some(),
            },
        )
    }

    /// The shape `func` spells, `operands` what it says of a call's operands.
    pub fn read(func: &FuncType, params: Option<GeneratorType>, operands: CalleeSignature) -> Self {
        let regular: Vec<&PogMetadata> = func
            .args
            .pogs
            .iter()
            .filter(|pog| {
                pog.variadic == VariadicKind::NotVararg && pog.passing != PassingKind::Implicit
            })
            .skip(usize::from(operands.receiver.is_some()))
            .collect();
        let positional_only = regular
            .iter()
            .filter(|pog| pog.passing == PassingKind::Pos)
            .count();
        Self {
            names: regular.iter().map(|pog| pog.name.clone()).collect(),
            defaults: regular
                .iter()
                .map(|pog| match pog.default {
                    PogDefault::Argument(default) => Some(default),
                    _ => None,
                })
                .collect(),
            positional_only: (positional_only > 0).then_some(positional_only),
            keyword_only: regular
                .iter()
                .position(|pog| pog.passing == PassingKind::Kw),
            params,
            operands,
        }
    }
}

/// What a call of a function gives back, as its `!kgen.func` spells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalleeResults {
    /// The type of the value a call returns, the referent of the `!lit.ref`
    /// a declared `ref` result is typed by: `None` for a function passing
    /// its result in memory, as upstream's full result type is beside a
    /// `byref_result`.
    pub returned: TypeHandle,
    /// The error type of a typed `raises`.
    pub error: Option<TypeHandle>,
    pub raises: bool,
    /// Whether a call returns a reference to that value, the `refresult`
    /// effect.
    pub returns_reference: bool,
}

impl CalleeResults {
    /// What the function whose generator is `generator` gives back; `None`
    /// for a type that is no function's.
    pub fn of(ctx: &Context, generator: TypeHandle) -> Option<Self> {
        Self::of_value(ctx, &function(ctx, generator)?)
    }

    /// What a call through a value of the function type `func` gives back.
    pub fn of_value(ctx: &Context, func: &FuncType) -> Option<Self> {
        let values = dyn_cast::<FunctionType>(ctx, func.values)?;
        let error = func
            .metadata
            .conventions
            .iter()
            .position(|convention| *convention == PayloadConvention::ByrefError)
            .and_then(|at| values.arg_types().get(at).copied());
        let returned = values.res_types().first().copied()?;
        let returns_reference = func.metadata.effects.refresult;
        Some(Self {
            returned: referent(ctx, returned)
                .filter(|_| returns_reference)
                .unwrap_or(returned),
            error,
            raises: func.metadata.effects.throws,
            returns_reference,
        })
    }

    /// Whether a call can leave by a raise: the function raises, and its
    /// error type is not `Never`, which elaborating a `raises E` at `E =
    /// Never` leaves and which no raise produces.
    pub fn can_raise(&self, ctx: &Context) -> bool {
        self.raises && self.error.is_none_or(|error| !isa::<NeverType>(ctx, error))
    }

    /// Whether a call returns a value, a reference to a `None` among them,
    /// rather than `None` by value.
    pub fn returns_value(&self, ctx: &Context) -> bool {
        self.returns_reference || !isa::<NoneType>(ctx, self.returned)
    }
}

/// One input of a [`CalleeSignature`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Input {
    /// The type of the value the input takes: the referent of the `!lit.ref`
    /// a by-address parameter is typed by.
    pub ty: TypeHandle,
    pub convention: Option<ArgConvention>,
    /// Whether it binds its operand as a reference: a `mut` or `ref` one.
    pub reference: bool,
    /// Whether the callee writes through the caller's place it retains: a
    /// `mut`, `var`, or `deinit` one, or a `ref` one whose type is statically
    /// mutable. A `ref` of an immutable or parametric mutability only reads,
    /// since its body cannot prove more.
    pub writes: bool,
    /// Whether its type is an address, upstream's `!lit.ref`.
    pub address: InputAddress,
}

/// What the type of an [`Input`] says of how its value is passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputAddress {
    /// The input is a `!lit.ref`: the value's address, which an instance
    /// whose type is register-passable passes as the value when the callee
    /// only reads it, as upstream's `LowerArgConventions` promotes it.
    Typed,
    /// A declaration types the input by its value, which is what it takes.
    Value,
    /// A function type types the input by its value, which a function it
    /// stands for may take by address: a generic one's instance types an
    /// argument of its parameter's type as an address whatever the instance
    /// is. The convention and whether the type is register-passable decide.
    Unstated,
}

impl Input {
    fn new(
        ctx: &Context,
        ty: TypeHandle,
        convention: Option<ArgConvention>,
        bare: InputAddress,
    ) -> Self {
        let reference = declared_reference(ctx, ty, convention);
        let referent = reference.as_ref().map(|reference| reference.referent);
        let mutable = reference.is_some_and(|reference| {
            reference.origin.mutability(ctx) == Some(OriginMutSlot::Known(true))
        });
        Self {
            writes: mutable
                || matches!(
                    convention,
                    Some(ArgConvention::Mut | ArgConvention::Var | ArgConvention::Deinit)
                ),
            ty: referent.unwrap_or(ty),
            convention,
            reference: ArgConvention::is_reference(convention),
            address: referent.map_or(bare, |_| InputAddress::Typed),
        }
    }
}

/// The type of the value each input of `func` takes, collectors and error
/// included, then of the value it returns: the referent of the `!lit.ref` a
/// by-address argument or a `ref` result is typed by.
pub fn value_types(ctx: &Context, func: &FuncType) -> Vec<TypeHandle> {
    passed_types(ctx, func)
        .map(|(ty, reference)| reference.map_or(ty, |reference| reference.referent))
        .collect()
}

/// The `!lit.ref` of each `ref` argument of `func`, by the position of its
/// input, then of its `ref` result, as two function types compare them.
///
/// The error a raising one returns by address is no argument, and is left
/// out. An implicit origin `*[0,k]` is named by the position of the input typed over
/// it, since how many precede it differs with what else the two take by
/// address: the one that is no `ref`, whose own it is, and a bare `ref` one
/// where no other is. Any other argument's origin is its own, and says no
/// more than its convention.
pub fn reference_contracts(ctx: &Context, func: &FuncType) -> Vec<Option<RefType>> {
    let conventions = func.metadata.conventions.iter().map(Some);
    let typed: Vec<_> = passed_types(ctx, func)
        .zip(conventions.chain(std::iter::once(None)))
        .filter(|(_, convention)| *convention != Some(&PayloadConvention::ByrefError))
        .collect();
    let owners = Owners {
        inputs: typed.len() as u32,
        positions: implicit_owners(
            ctx,
            typed.iter().filter_map(|((_, reference), convention)| {
                Some((reference.as_ref(), **(convention.as_ref()?)))
            }),
        ),
    };
    typed
        .into_iter()
        .map(|((_, reference), convention)| {
            let mut reference = reference
                .filter(|_| convention.is_none_or(|held| *held == PayloadConvention::Ref))?;
            let origin = reference.origin.origin;
            reference.origin.origin = Replacing::new(ctx, &owners)
                .origin(origin)
                .unwrap_or(origin);
            Some(reference)
        })
        .collect()
}

/// The `!lit.ref` a signature types its by-address input by.
///
/// It is a `ref` argument's, or any other one's over the implicit origin its
/// signature gives it ([`OriginPayload::Implicit`]), an `out` one's aside.
/// `None` for an input typed by its value, a `read` one of a reference type
/// among them.
pub fn declared_reference(
    ctx: &Context,
    ty: TypeHandle,
    convention: Option<ArgConvention>,
) -> Option<RefType> {
    let reference = dyn_cast::<RefType>(ctx, ty)?;
    let implicit = matches!(
        *reference.origin.origin.get(ctx),
        OriginPayload::Implicit { .. }
    );
    let declared = match convention {
        Some(ArgConvention::Ref) => true,
        Some(ArgConvention::Out) => false,
        _ => implicit,
    };
    declared.then(|| reference.clone())
}

/// The parameter an argument binds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArgumentBinding {
    /// The parameter at this slot.
    Slot(usize),
    /// The variadic collector.
    Collector,
    /// A keyword naming no declared parameter (a keyword collector's).
    Unbound,
}

/// Whether a register of type `ty` holds an owned value whose end matters.
///
/// It is no reference, no compile-time-only value (a parameter list, a
/// trait, a type), no function value, which owns nothing (upstream passes
/// a thin one as a register-passable trivial value and a closure is a
/// struct of pointers), and a type whose drop runs code.
///
/// # Errors
///
/// As [`TypeDeclInfo::drop_runs_no_code`].
pub fn owned_register(ctx: &Context, ty: TypeHandle, info: &TypeDeclInfo) -> Result<bool> {
    let runtime_function = function(ctx, ty).is_some() && !is_parametric_function(ctx, ty);
    let untracked = isa::<RefType>(ctx, ty)
        || isa::<ParamListType>(ctx, ty)
        || isa::<MetaType>(ctx, ty)
        || isa::<TraitType>(ctx, ty)
        || isa::<TypeType>(ctx, ty)
        || runtime_function;
    Ok(!untracked && !info.drop_runs_no_code(ctx, ty)?)
}

/// Whether `convention` takes ownership of its argument.
pub const fn owned_convention(convention: Option<ArgConvention>) -> bool {
    matches!(convention, Some(ArgConvention::Var | ArgConvention::Deinit))
}

/// The signature a call through a value of type `ty` binds: a function
/// type, generic or not, or a type parameter's callable bound.
pub fn callable_contract(ctx: &Context, ty: TypeHandle) -> Option<FuncType> {
    match callable_bound(ctx, ty) {
        Some(bound) => callable_contract(ctx, bound),
        None => function(ctx, ty),
    }
}

/// The `def(...)` bound of the type parameter `ty`, through any references.
pub fn bound_callee(ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
    callable_bound(ctx, peeled(ctx, ty))
}

/// The `__call__` requirement a call through a value of type `ty` calls: that
/// of the `def(...)` bound of the type parameter `ty` is, through any
/// references, as the witness tables of a conforming struct name it.
pub fn bound_requirement(ctx: &Context, ty: TypeHandle) -> Option<String> {
    bound_callee(ctx, ty).and_then(|bound| requirement_target(ctx, bound))
}

/// The declared list of the generic callable `ty`, a reference to one, or a
/// type parameter bounded by one, as a generator of nothing; the empty list
/// for any other type.
pub fn callable_binders(ctx: &Context, ty: TypeHandle) -> TypeHandle {
    let ty = peeled(ctx, ty);
    if let Some(bound) = callable_bound(ctx, ty) {
        return callable_binders(ctx, bound);
    }
    match dyn_cast::<GeneratorType>(ctx, ty).filter(|generic| isa::<FuncType>(ctx, generic.body)) {
        Some(generic) => declared_binders(ctx, &generic),
        None => no_binders(ctx),
    }
}

/// The empty parameter list, as a generator of nothing.
pub fn no_binders(ctx: &Context) -> TypeHandle {
    let params = PogList {
        pogs: Vec::new(),
        body_constraints: Vec::new(),
    };
    let none = NoneType::get(ctx).into();
    GeneratorType::get(ctx, Vec::new(), none, params, Vec::new()).into()
}

/// The parameters `generator` declares, as a generator of nothing: a
/// constraint its whole signature states is no parameter's, so it is left
/// out.
pub fn declared_binders(ctx: &Context, generator: &GeneratorType) -> TypeHandle {
    let mut params = generator.params.clone();
    params
        .body_constraints
        .retain(|constraint| constraint.decl != ConstraintOwner::Function);
    let none = NoneType::get(ctx).into();
    let (inputs, decls) = (generator.inputs.clone(), generator.decls.clone());
    GeneratorType::get(ctx, inputs, none, params, decls).into()
}

/// The `def(...)` bound whose `__call__` requirement a call of `target` on a
/// receiver of type `receiver` calls, over a generic bound's own binders;
/// `None` for any other call.
pub fn callable_bound_requirement(
    ctx: &Context,
    receiver: TypeHandle,
    target: &str,
) -> Option<TypeHandle> {
    if !is_callable_contract_dispatch(target) {
        return None;
    }
    bound_callee(ctx, receiver).filter(|bound| function(ctx, *bound).is_some())
}

/// Whether the reference `returned` by a call through a function type has the
/// permission its `ref` result `contract` has; a symbolic one is the call's
/// to bind.
pub fn contract_permits_mutability(ctx: &Context, contract: &RefType, returned: &RefType) -> bool {
    let known = |reference: &RefType| {
        reference
            .origin
            .mutability(ctx)
            .and_then(|slot| slot.known())
    };
    known(contract).is_none_or(|mutable| known(returned) == Some(mutable))
}

/// Whether the reference `returned` by a call through a function type has the
/// origin of its `ref` result `contract`.
///
/// An origin over the function type's own binders or implicit origins is the
/// call's to bind, so any origin meets it, as any meets `UnsafeAnyOrigin`.
pub fn contract_permits_origin(ctx: &Context, contract: &RefType, returned: &RefType) -> bool {
    fn binds(ctx: &Context, origin: OriginKey) -> bool {
        match root_and_path(ctx, origin).0.get(ctx) {
            OriginPayload::Binder(_)
            | OriginPayload::Implicit { .. }
            | OriginPayload::Unbound
            | OriginPayload::Any(_) => true,
            OriginPayload::MutCast { operand, .. } => binds(ctx, *operand),
            OriginPayload::Union(members) => members.iter().any(|member| binds(ctx, *member)),
            _ => false,
        }
    }
    let origin = contract.origin.origin;
    binds(ctx, origin) || returned.origin.origin == origin
}

/// The function an inflated function type `ty` calls, through any references
/// (upstream's `#__CALL__#`).
///
/// It is the function's symbol, and the arguments it leads with. `None` for
/// any other type, or one whose callee is not closed.
pub fn inflated_callee(ctx: &Context, ty: TypeHandle) -> Option<(String, Vec<PayloadTyArg>)> {
    let applied = dyn_cast::<StructType>(ctx, peeled(ctx, ty))?;
    if !is_inflated_function_name(&applied.symbol) {
        return None;
    }
    let Some(PayloadTyArg::Val(callee)) = applied.args.first() else {
        return None;
    };
    match callee.get(ctx).node.as_constant()? {
        PayloadValue::FuncSymbol { symbol, arguments } => Some((symbol.clone(), arguments.clone())),
        _ => None,
    }
}

/// Whether a call of `method`, resolved to `target`, on a receiver of
/// type `receiver` calls a `def(...)` bound's `__call__` requirement,
/// which its bound's signature binds rather than a trait's witness.
pub fn calls_bound_callee(ctx: &Context, receiver: TypeHandle, method: &str, target: &str) -> bool {
    method == "__call__" && callable_bound_requirement(ctx, receiver, target).is_some()
}

/// The witness a method call through a trait bound calls: the receiver's
/// type and the trait declaring the requirement.
///
/// The call is of `method`, resolved to the requirement dispatch symbol
/// `dispatch`, on a receiver of type `receiver`, as upstream's call
/// through a bound is a `kgen.call_param` of `#kgen.get_witness`. The
/// receiver's type is read through its reference, and the trait is the one
/// `declaring` finds among the bound the call was selected through
/// (`refined_bound`, upstream's downcast receiver) or the receiver type
/// parameter's own bounds. `None` for a target that is no dispatch symbol, a
/// `def(...)` bound's `__call__` ([`calls_bound_callee`]), and a requirement
/// no bound declares.
///
/// # Errors
///
/// As `declaring`.
pub fn method_witness(
    ctx: &Context,
    receiver: TypeHandle,
    (method, dispatch): (&str, &str),
    refined_bound: Option<&[String]>,
    declaring: impl FnOnce(&[String], &str) -> Result<Option<String>>,
) -> Result<Option<(TypeHandle, String)>> {
    if !is_trait_dispatch_symbol(dispatch) || calls_bound_callee(ctx, receiver, method, dispatch) {
        return Ok(None);
    }
    let ty = referent(ctx, receiver).unwrap_or(receiver);
    let own = refined_bound.map_or_else(|| parameter_bounds(ctx, ty), |_| None);
    let Some(bounds) = refined_bound.or(own.as_deref()) else {
        return Ok(None);
    };
    Ok(declaring(bounds, dispatch)?.map(|trait_name| (ty, trait_name)))
}

/// The declared type of each input of `func`, then of its result, beside the
/// `!lit.ref` it is as an address or a `ref` result.
fn passed_types<'a>(
    ctx: &'a Context,
    func: &'a FuncType,
) -> impl Iterator<Item = (TypeHandle, Option<RefType>)> + 'a {
    let conventions = func.metadata.conventions.iter().map(Some);
    signature_types(ctx, func)
        .into_iter()
        .zip(conventions.chain(std::iter::once(None)))
        .map(move |(ty, convention)| {
            let reference = match convention {
                Some(convention) => convention
                    .export()
                    .ok()
                    .and_then(|convention| declared_reference(ctx, ty, convention)),
                None => dyn_cast::<RefType>(ctx, ty)
                    .filter(|_| func.metadata.effects.refresult)
                    .map(|reference| reference.clone()),
            };
            (ty, reference)
        })
}

/// The position of the argument each implicit origin of a signature is the
/// one of, by its index: of `arguments`, each its `!lit.ref` and convention.
///
/// It is the argument typed over it that is no `ref`, or the first `ref` one
/// where none is.
fn implicit_owners<'a>(
    ctx: &Context,
    arguments: impl Iterator<Item = (Option<&'a RefType>, PayloadConvention)>,
) -> HashMap<u32, u32> {
    let mut owners = HashMap::new();
    let mut clauses = Vec::new();
    for (at, (reference, convention)) in arguments.enumerate() {
        let Some(OriginPayload::Implicit { depth: 0, index }) =
            reference.map(|reference| reference.origin.origin.get(ctx).clone())
        else {
            continue;
        };
        if convention == PayloadConvention::Ref {
            clauses.push((index, at as u32));
        } else {
            owners.insert(index, at as u32);
        }
    }
    for (index, at) in clauses {
        owners.entry(index).or_insert(at);
    }
    owners
}

/// The input each implicit origin of a signature is, by its index.
struct Owners {
    inputs: u32,
    positions: HashMap<u32, u32>,
}

impl ParameterReplacer for Owners {
    /// An origin no input is typed over keeps its index past every position.
    fn try_replace_origin(
        &self,
        walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        let OriginPayload::Implicit { depth: 0, index } = *origin.get(walk.context()) else {
            return Ok(None);
        };
        let index = (self.positions.get(&index).copied()).unwrap_or(self.inputs + index);
        let named = OriginPayload::Implicit { depth: 0, index };
        Ok(Some(Uniqued::new(walk.context(), named)))
    }
}

/// The `def(...)` bound of the type parameter `ty`.
fn callable_bound(ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
    match &dyn_cast::<ParamType>(ctx, ty)?.0 {
        ParamTypeBody::Binder { callable_bound, .. } => *callable_bound,
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_symbol::symbol::{SignatureKey, TRAIT_DISPATCH, method_symbol};
    use mojito_types::origin::CallableEnvironment;
    use mojito_types::param_expr::ParamRef;
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::{FuncTy, Ty, TyKind};

    use crate::types::import_type;

    /// The thin function type taking one `Int` by `convention`.
    fn thin(convention: Option<ArgConvention>) -> Ty {
        TyKind::Func(Box::new(FuncTy {
            environment: CallableEnvironment::Thin,
            params: vec![Ty::int()],
            names: vec!["x".to_string()],
            ret: Ty::none(),
            required: vec![true],
            variadic: None,
            variadic_convention: None,
            kw_variadic: None,
            positional_only: None,
            keyword_only: None,
            raises: false,
            error: None,
            conventions: vec![convention],
            returns_reference: false,
            implicit_origins: 0,
            defaults: None,
        }))
        .into()
    }

    fn param(bounds: &[&str], callable_bound: Option<Ty>) -> Ty {
        Ty::new(TyKind::Param {
            binder: ParamRef::unbound("T"),
            bounds: bounds.iter().map(ToString::to_string).collect(),
            callable_bound,
            trait_param: None,
        })
    }

    fn structure() -> Ty {
        Ty::new(TyKind::Struct(SymbolRef::new("S"), Vec::new()))
    }

    fn dispatch(method: &str) -> String {
        method_symbol(TRAIT_DISPATCH, method, &SignatureKey::from_tys([]))
    }

    fn handle(ctx: &Context, ty: &Ty) -> TypeHandle {
        import_type(ctx, ty).expect("imports")
    }

    /// The witness of a call of `method` on `receiver`, found among the
    /// compiler-known traits.
    fn witness(
        ctx: &Context,
        receiver: &Ty,
        (method, dispatch): (&str, &str),
        refined: Option<&[String]>,
    ) -> Option<(TypeHandle, String)> {
        let module = KgenModule::default();
        method_witness(
            ctx,
            handle(ctx, receiver),
            (method, dispatch),
            refined,
            |bounds, dispatch| {
                let declaring = module.declaring_trait(ctx, bounds, dispatch)?;
                Ok(declaring.map(|(trait_name, _)| trait_name))
            },
        )
        .expect("reads")
    }

    #[test]
    fn compile_time_values_and_thin_functions_are_not_owned() {
        let ctx = &Context::new();
        let info = TypeDeclInfo::default();
        let owned = |ty: &Ty| owned_register(ctx, handle(ctx, ty), &info).expect("judges");
        assert!(!owned(&thin(None)));
        assert!(!owned(&Ty::new(TyKind::TypeType)));
        assert!(!owned(&Ty::new(TyKind::ParamList(structure()))));
        assert!(owned(&structure()));
    }

    #[test]
    fn a_call_through_a_bound_calls_its_declaring_traits_witness() {
        let ctx = &Context::new();
        let copy = dispatch("copy");
        let copyable = "Copyable".to_string();
        let refined = vec!["ImplicitlyCopyable".to_string()];
        assert_eq!(
            witness(ctx, &structure(), ("copy", &copy), Some(&refined)),
            Some((handle(ctx, &structure()), copyable.clone())),
            "the refined bound's parent declares `copy`"
        );
        let own = param(&["Copyable"], None);
        assert_eq!(
            witness(ctx, &own, ("copy", &copy), None),
            Some((handle(ctx, &own), copyable)),
            "the parameter's own bound declares `copy`"
        );
        assert_eq!(
            witness(ctx, &structure(), ("copy", &copy), None),
            None,
            "a concrete receiver selected through no bound has no witness"
        );
    }

    #[test]
    fn a_direct_target_and_a_callable_bounds_call_have_no_witness() {
        let ctx = &Context::new();
        let receiver = param(&["Copyable"], None);
        assert_eq!(witness(ctx, &receiver, ("copy", "S.copy"), None), None);
        let callable = param(&[], Some(thin(None)));
        let call = dispatch("__call__");
        let calls = |method: &str| calls_bound_callee(ctx, handle(ctx, &callable), method, &call);
        assert!(calls("__call__"));
        assert!(!calls("copy"));
        assert_eq!(witness(ctx, &callable, ("__call__", &call), None), None);
    }

    #[test]
    fn a_callable_bounds_call_binds_the_bounds_signature() {
        let ctx = &Context::new();
        let module = KgenModule::default();
        let callable = param(&[], Some(thin(Some(ArgConvention::Var))));
        let signature = CalleeSignature::resolve(
            ctx,
            &module,
            &dispatch("__call__"),
            Some(handle(ctx, &callable)),
            None,
        )
        .expect("reads")
        .expect("the bound's requirement");
        assert_eq!(signature.receiver, None);
        assert!(signature.consumes(0));
        assert_eq!(signature.parameters[0].ty, handle(ctx, &Ty::int()));
    }
}
