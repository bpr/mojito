//! What a call binds its written arguments against, and where each one
//! goes.
//!
//! Upstream's call emission evaluates a call's written arguments in source
//! order and passes one operand per declared parameter, in parameter order: a
//! keyword argument goes to the parameter it names. The callee a call binds
//! against is its declaration, a trait member's when the requirement a call
//! through a bound selects has a body, or the requirement itself
//! ([`ShapedCallee`], [`resolve_callee`]); its parameters, collectors, and
//! operand layout are its [`CallShape`]. [`place_operands`] places a call's
//! operands in that layout, which the emitter reads.

use pliron::context::Context;
use pliron::input_err_noloc;
use pliron::result::Result as BuildResult;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::ArgConvention;
use mojito_ast::call::{ArgSlot, CallSlots, CallVariadics, match_call_slots};
use mojito_checked::checked::{CheckedCallArgument, CheckedCallArgumentSource};
use mojito_dialect::call_contract::CalleeSignature;
use mojito_dialect::declaration::{FunctionDeclaration, TraitRequirement};
use mojito_dialect::declarations::Declarations;
use mojito_dialect::kgen::decl::import_declaration;
use mojito_dialect::kgen::pog::{
    ArgDefaultKey, PassingKind, PogDefault, PogMetadata, VariadicKind,
};
use mojito_dialect::kgen::types::{FuncType, GeneratorType};
use mojito_dialect::lit::traits::requirement_declaration;
use mojito_dialect::lit::type_decl_info::parameter_bounds;
use mojito_dialect::mojito::slot::referent;
use mojito_dialect::types::dyn_cast;
use mojito_symbol::symbol::is_trait_dispatch_symbol;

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
    /// bound already (a function value's captures). An error says why the
    /// arguments do not bind.
    pub fn match_slots(
        &self,
        leading: usize,
        positional: usize,
        keywords: &[&str],
    ) -> Result<CallSlots, String> {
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
        .map_err(|error| format!("{error:?}"))
    }

    /// The shape `func` spells, `operands` what it says of a call's operands.
    fn read(func: &FuncType, params: Option<GeneratorType>, operands: CalleeSignature) -> Self {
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

/// The declaration a call binds its arguments against and takes each
/// omitted one's default from.
///
/// It is the callee's, or, for a call through a bound whose requirement has
/// no body, the requirement's, as upstream's requirement function type
/// declares its parameters and their default attributes.
#[derive(Clone, Copy)]
pub enum ShapedCallee<'a> {
    Declared(&'a FunctionDeclaration),
    Required(&'a TraitRequirement),
}

impl ShapedCallee<'_> {
    /// The parameters, collectors, and operand layout the callee declares.
    ///
    /// # Errors
    ///
    /// A declaration that has no signature in the dialects.
    pub fn shape(self, ctx: &Context) -> BuildResult<CallShape> {
        let (signature, method) = match self {
            Self::Declared(declaration) => (
                import_declaration(ctx, declaration)?.0,
                declaration.has_receiver,
            ),
            Self::Required(requirement) => (
                import_declaration(ctx, &requirement_declaration(requirement))?.0,
                true,
            ),
        };
        let generator = signature.func_type_generator;
        let operands = match self {
            Self::Declared(_) => CalleeSignature::of_declaration(ctx, generator, method),
            Self::Required(_) => CalleeSignature::of_requirement(ctx, generator),
        };
        let params = dyn_cast::<GeneratorType>(ctx, generator).map(|params| params.clone());
        let func = params
            .as_ref()
            .and_then(|params| dyn_cast::<FuncType>(ctx, params.body));
        let (Some(func), Some(operands)) = (func, operands) else {
            return input_err_noloc!("`{}` is declared as no function", signature.symbol);
        };
        Ok(CallShape::read(&func, params.clone(), operands))
    }
}

/// The callee a call of `name` over a receiver of type `receiver` binds
/// its arguments against, and the name it fills them as.
///
/// It is `name`'s declaration; for a call through a trait bound
/// (`__trait_dispatch.…`), its trait's member when the requirement has a
/// body ([`requirement_member`]), else the requirement the bound declares
/// ([`bound_requirement`]), whose defaults run whatever the witness declares.
pub fn resolve_callee<'a>(
    ctx: &Context,
    name: &str,
    receiver: Option<TypeHandle>,
    refined_bound: Option<&[String]>,
    declarations: &'a Declarations,
) -> Option<(String, ShapedCallee<'a>)> {
    if let Some(declaration) = declarations.function(name) {
        return Some((name.to_string(), ShapedCallee::Declared(declaration)));
    }
    if let Some(member) = requirement_member(name, declarations) {
        let declaration = declarations.function(&member)?;
        return Some((member, ShapedCallee::Declared(declaration)));
    }
    bound_requirement(ctx, name, receiver, refined_bound, declarations)
        .map(|requirement| (name.to_string(), ShapedCallee::Required(requirement)))
}

/// The requirement a call of the trait-dispatch symbol `dispatch` binds on
/// a receiver of type `receiver`.
///
/// It is the one the bound it was selected through (`refined_bound`)
/// declares, else the one the type parameter's own bounds do, through any
/// reference to it.
pub fn bound_requirement<'a>(
    ctx: &Context,
    dispatch: &str,
    receiver: Option<TypeHandle>,
    refined_bound: Option<&[String]>,
    declarations: &'a Declarations,
) -> Option<&'a TraitRequirement> {
    if !is_trait_dispatch_symbol(dispatch) {
        return None;
    }
    let own = receiver.and_then(|ty| parameter_bounds(ctx, referent(ctx, ty).unwrap_or(ty)));
    declarations.bound_requirement(refined_bound.or(own.as_deref())?, dispatch)
}

/// The lowered body of the trait member whose requirement dispatches as
/// `dispatch` (`__trait_dispatch.f$…`), when the member has one: the
/// trait's method `Trait.member`.
pub fn requirement_member(dispatch: &str, declarations: &Declarations) -> Option<String> {
    declarations.trait_declarations().find_map(|declaration| {
        declaration
            .requirements
            .iter()
            .find(|requirement| requirement.dispatch == dispatch)
            .map(|requirement| format!("{}.{}", declaration.name, requirement.name))
            .filter(|member| {
                declarations
                    .function(member)
                    .is_some_and(|declaration| declaration.has_receiver)
            })
    })
}

/// Why a call's operands do not bind its callee's layout
/// ([`place_operands`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unplaced {
    /// The call leaves a parameter to its default.
    LeftOut,
    /// The arguments do not bind, or a collector is not passed whole.
    Unbound(String),
}

impl std::fmt::Display for Unplaced {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LeftOut => formatter.write_str("a slot is left out"),
            Self::Unbound(error) => formatter.write_str(error),
        }
    }
}

/// The operands of a call of `shape` passing `positional` and the keyword
/// operands `keywords` names, in the callee's layout.
///
/// The layout is the one after the callee's first `leading` parameters, and
/// upstream's call passes one operand per declared parameter in it, in
/// order: each keyword operand at the parameter it names. An error says why
/// the operands do not bind every slot so, a slot the call leaves to its
/// default among them.
pub fn place_operands<T: Copy>(
    shape: &CallShape,
    leading: usize,
    positional: &[T],
    keywords: &[(&str, T)],
) -> Result<Vec<T>, Unplaced> {
    let names: Vec<&str> = keywords.iter().map(|(name, _)| *name).collect();
    let matched = shape
        .match_slots(leading, positional.len(), &names)
        .map_err(Unplaced::Unbound)?;
    if matched
        .slots
        .iter()
        .any(|slot| matches!(slot, ArgSlot::Default))
    {
        return Err(Unplaced::LeftOut);
    }
    let operands: Vec<T> = keywords.iter().map(|(_, operand)| *operand).collect();
    shape
        .operands
        .layout
        .after(leading)
        .place(&matched, positional, &operands)
        .ok_or_else(|| Unplaced::Unbound("a collector is not passed whole".to_string()))
}

/// The parameter each of a subscript's `keywords` keyword arguments
/// binds, by the names of its callee's `shape`, in keyword order.
///
/// Each is the parameter whose contract argument among `arguments`, one per
/// parameter, reads that keyword source; `None` when one names none.
pub fn subscript_keyword_names(
    arguments: &[CheckedCallArgument],
    shape: &CallShape,
    keywords: usize,
) -> Option<Vec<String>> {
    let mut names = vec![None; keywords];
    for (slot, argument) in arguments.iter().enumerate() {
        if let CheckedCallArgumentSource::Keyword(index) = argument.source
            && let Some(name) = names.get_mut(index)
        {
            *name = shape.names.get(slot).cloned();
        }
    }
    names.into_iter().collect()
}

#[cfg(test)]
pub mod tests {
    use super::{CallShape, ShapedCallee, Unplaced, place_operands};

    use mojito_common::literal::IntLiteral;
    use mojito_dialect::declaration::CheckedConst;
    use mojito_dialect::declaration::FunctionDeclaration;
    use mojito_types::types::Ty;
    use pliron::context::Context;

    /// A context with the dialects registered.
    pub fn context() -> Context {
        let mut ctx = Context::new();
        mojito_dialect::register(&mut ctx).expect("registers");
        ctx
    }

    /// `def f(names: Int…) -> Int`, a parameter not `required` with the
    /// default `2`, those from `keyword_only` on keyword-only, collecting
    /// `*args: Int` before them when it is `variadic`.
    pub fn declaration(
        names: &[&str],
        required: &[bool],
        keyword_only: Option<usize>,
        variadic: bool,
    ) -> FunctionDeclaration {
        let two = CheckedConst::Int(IntLiteral::from(2));
        let params = names.iter().map(|name| ((*name).to_string(), Ty::int()));
        FunctionDeclaration {
            defaults: required
                .iter()
                .map(|required| (!required).then(|| two.clone()))
                .collect(),
            required: required.to_vec(),
            variadic: variadic.then(Ty::int),
            variadic_index: keyword_only.filter(|_| variadic),
            keyword_only,
            ..FunctionDeclaration::positional("f", params, Ty::int())
        }
    }

    /// The shape of a call of `declaration`.
    pub fn shape(ctx: &Context, declaration: &FunctionDeclaration) -> CallShape {
        ShapedCallee::Declared(declaration)
            .shape(ctx)
            .expect("the declaration has a signature")
    }

    #[test]
    fn keywords_out_of_order_are_placed_by_parameter() {
        let shape = shape(
            &context(),
            &declaration(&["a", "b", "c"], &[true; 3], None, false),
        );
        let placed = place_operands(&shape, 0, &[1], &[("c", 3), ("b", 2)]);
        assert_eq!(placed, Ok(vec![1, 2, 3]));
    }

    #[test]
    fn a_keyword_only_parameter_follows_the_positional_ones() {
        let shape = shape(
            &context(),
            &declaration(&["a", "k"], &[true; 2], Some(1), false),
        );
        assert_eq!(place_operands(&shape, 0, &[1], &[("k", 2)]), Ok(vec![1, 2]));
        assert!(place_operands(&shape, 0, &[1, 2], &[]).is_err());
    }

    #[test]
    fn an_omitted_default_is_left_out() {
        let shape = shape(
            &context(),
            &declaration(&["a", "b"], &[true, false], None, false),
        );
        assert_eq!(place_operands(&shape, 0, &[1], &[]), Err(Unplaced::LeftOut));
    }

    #[test]
    fn leading_parameters_are_bound_already() {
        let shape = shape(
            &context(),
            &declaration(&["capture", "a", "b"], &[true; 3], None, false),
        );
        assert_eq!(
            place_operands(&shape, 1, &[], &[("b", 2), ("a", 1)]),
            Ok(vec![1, 2])
        );
    }
}
