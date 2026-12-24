//! What a call binds its written arguments against, and where each one
//! goes.
//!
//! Upstream's call emission evaluates a call's written arguments in source
//! order and passes one operand per declared parameter, in parameter
//! order: a keyword argument goes to the parameter it names. The callee a
//! call binds against is its declaration, a trait member's when the
//! requirement a call through a bound selects has a body, or the
//! requirement itself ([`ShapedCallee`], [`resolve_callee`]); its
//! parameters, collectors, and operand layout are its [`CallShape`].
//! [`place_operands`] places a call's operands in that layout, which both
//! MIR's argument fill and the emitter read.

use crate::call_bindings::{by_address_parameter, requirement_by_address_parameter};
use mojito_ast::ast::ArgConvention;
use mojito_ast::call::{ArgSlot, CallLayout, CallSlots, CallVariadics, match_call_slots};
use mojito_checked::checked::{CheckedCallArgument, CheckedCallArgumentSource, CheckedConst};
use mojito_checked::declaration::{FunctionDeclaration, TraitRequirement};
use mojito_checked::declarations::Declarations;
use mojito_types::types::{FuncTy, ParamDecl, Ty};
use std::borrow::Cow;

/// What a call binds its arguments by: its callee's declared parameters
/// and collectors, or, for a call through a bound whose requirement has no
/// body, the requirement's.
pub struct CallShape<'a> {
    pub param_names: &'a [String],
    pub required: &'a [bool],
    pub positional_only: Option<usize>,
    pub keyword_only: Option<usize>,
    pub variadic: Option<&'a Ty>,
    pub variadic_convention: Option<ArgConvention>,
    pub kw_variadic: Option<&'a Ty>,
    /// The callee's own compile-time parameters a call binds by position.
    pub param_decls: Cow<'a, [ParamDecl]>,
    /// The operand layout the placed call passes.
    pub layout: CallLayout,
}

impl<'a> From<&'a FunctionDeclaration> for CallShape<'a> {
    fn from(declaration: &'a FunctionDeclaration) -> Self {
        Self {
            param_names: &declaration.param_names,
            required: &declaration.required,
            positional_only: declaration.positional_only,
            keyword_only: declaration.keyword_only,
            variadic: declaration.variadic.as_ref(),
            variadic_convention: declaration.variadic_convention,
            kw_variadic: declaration.kw_variadic.as_ref(),
            param_decls: declaration.argument_view(),
            layout: declaration.call_layout(),
        }
    }
}

impl<'a> From<&'a FuncTy> for CallShape<'a> {
    /// The shape of a call through a value of type `contract`, which names
    /// its parameters and collectors but none of its callee's compile-time
    /// parameters.
    fn from(contract: &'a FuncTy) -> Self {
        Self {
            param_names: &contract.names,
            required: &contract.required,
            positional_only: contract.positional_only,
            keyword_only: contract.keyword_only,
            variadic: contract.variadic.as_ref(),
            variadic_convention: contract.variadic_convention,
            kw_variadic: contract.kw_variadic.as_ref(),
            param_decls: Cow::Borrowed(&[]),
            layout: contract.call_layout(),
        }
    }
}

impl CallShape<'_> {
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
            self.param_names.get(leading..).unwrap_or_default(),
            self.required.get(leading..).unwrap_or_default(),
            self.positional_only
                .and_then(|limit| limit.checked_sub(leading)),
            self.keyword_only
                .and_then(|limit| limit.checked_sub(leading)),
            positional,
            keywords,
            CallVariadics {
                positional: self.variadic.is_some(),
                keyword: self.kw_variadic.is_some(),
            },
        )
        .map_err(|error| format!("{error:?}"))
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

impl<'a> ShapedCallee<'a> {
    /// The parameters, collectors, and operand layout the callee declares.
    pub fn shape(self) -> CallShape<'a> {
        match self {
            Self::Declared(declaration) => CallShape::from(declaration),
            Self::Required(requirement) => CallShape {
                param_names: &requirement.param_names,
                required: &requirement.required,
                positional_only: requirement.positional_only,
                keyword_only: requirement.keyword_only,
                variadic: requirement.variadic.as_ref(),
                variadic_convention: requirement.variadic_convention,
                kw_variadic: requirement.kw_variadic.as_ref(),
                param_decls: ParamDecl::argument_view(&requirement.param_decls),
                layout: requirement.call_layout(),
            },
        }
    }

    pub fn param_names(self) -> &'a [String] {
        match self {
            Self::Declared(declaration) => &declaration.param_names,
            Self::Required(requirement) => &requirement.param_names,
        }
    }

    pub fn required(self) -> &'a [bool] {
        match self {
            Self::Declared(declaration) => &declaration.required,
            Self::Required(requirement) => &requirement.required,
        }
    }

    /// The value type of each regular parameter
    /// ([`FunctionDeclaration::value_ty`]).
    pub fn param_types(self) -> Cow<'a, [Ty]> {
        match self {
            Self::Declared(declaration) => Cow::Owned(declaration.value_types()),
            Self::Required(requirement) => Cow::Borrowed(&requirement.param_types),
        }
    }

    pub fn defaults(self) -> &'a [Option<CheckedConst>] {
        match self {
            Self::Declared(declaration) => &declaration.defaults,
            Self::Required(requirement) => &requirement.defaults,
        }
    }

    pub fn param_conventions(self) -> &'a [Option<ArgConvention>] {
        match self {
            Self::Declared(declaration) => &declaration.param_conventions,
            Self::Required(requirement) => &requirement.param_conventions,
        }
    }

    pub const fn positional_only(self) -> Option<usize> {
        match self {
            Self::Declared(declaration) => declaration.positional_only,
            Self::Required(requirement) => requirement.positional_only,
        }
    }

    pub const fn keyword_only(self) -> Option<usize> {
        match self {
            Self::Declared(declaration) => declaration.keyword_only,
            Self::Required(requirement) => requirement.keyword_only,
        }
    }

    pub const fn variadic(self) -> Option<&'a Ty> {
        match self {
            Self::Declared(declaration) => declaration.variadic.as_ref(),
            Self::Required(requirement) => requirement.variadic.as_ref(),
        }
    }

    pub const fn kw_variadic(self) -> Option<&'a Ty> {
        match self {
            Self::Declared(declaration) => declaration.kw_variadic.as_ref(),
            Self::Required(requirement) => requirement.kw_variadic.as_ref(),
        }
    }

    pub const fn variadic_index(self) -> Option<usize> {
        match self {
            Self::Declared(declaration) => declaration.variadic_index,
            Self::Required(requirement) => requirement.variadic_index,
        }
    }

    pub const fn variadic_convention(self) -> Option<ArgConvention> {
        match self {
            Self::Declared(declaration) => declaration.variadic_convention,
            Self::Required(requirement) => requirement.variadic_convention,
        }
    }

    /// Whether the parameter at `slot` takes its argument's storage, the
    /// value of type `ty` at the call ([`by_address_parameter`]).
    pub fn by_address(self, slot: usize, ty: &Ty, declarations: &Declarations) -> bool {
        match self {
            Self::Declared(declaration) => {
                by_address_parameter(declaration, declarations, slot).is_some()
            }
            Self::Required(requirement) => {
                requirement_by_address_parameter(requirement, slot, ty, declarations).is_some()
            }
        }
    }
}

/// The callee a call of `name` over a receiver of type `receiver` binds
/// its arguments against, and the name it fills them as.
///
/// It is `name`'s declaration; for a call through a trait bound
/// (`__trait_dispatch.…`), its trait's member when the requirement has a
/// body ([`requirement_member`]), else the requirement the bound declares
/// ([`Declarations::call_requirement`]), whose defaults run whatever the
/// witness declares.
pub fn resolve_callee<'a>(
    name: &str,
    receiver: Option<&Ty>,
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
    declarations
        .call_requirement(name, receiver, refined_bound)
        .map(|requirement| (name.to_string(), ShapedCallee::Required(requirement)))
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
    shape: &CallShape<'_>,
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
        .layout
        .after(leading)
        .place(&matched, positional, &operands)
        .ok_or_else(|| Unplaced::Unbound("a collector is not passed whole".to_string()))
}

/// The parameter each of a subscript's `keywords` keyword arguments
/// binds, by `callee`'s names, in keyword order.
///
/// Each is the parameter whose contract argument among `arguments`, one per
/// parameter, reads that keyword source; `None` when one names none.
pub fn subscript_keyword_names(
    arguments: &[CheckedCallArgument],
    callee: ShapedCallee<'_>,
    keywords: usize,
) -> Option<Vec<String>> {
    let mut names = vec![None; keywords];
    for (slot, argument) in arguments.iter().enumerate() {
        if let CheckedCallArgumentSource::Keyword(index) = argument.source
            && let Some(name) = names.get_mut(index)
        {
            *name = callee.param_names().get(slot).cloned();
        }
    }
    names.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::{CallShape, Unplaced, place_operands};
    use mojito_ast::call::CallLayout;
    use std::borrow::Cow;

    fn shape<'a>(
        names: &'a [String],
        required: &'a [bool],
        keyword_only: Option<usize>,
    ) -> CallShape<'a> {
        CallShape {
            param_names: names,
            required,
            positional_only: None,
            keyword_only,
            variadic: None,
            variadic_convention: None,
            kw_variadic: None,
            param_decls: Cow::Borrowed(&[]),
            layout: CallLayout::new(names.len(), None, false),
        }
    }

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_string()).collect()
    }

    #[test]
    fn keywords_out_of_order_are_placed_by_parameter() {
        let params = names(&["a", "b", "c"]);
        let required = [true; 3];
        let shape = shape(&params, &required, None);
        let placed = place_operands(&shape, 0, &[1], &[("c", 3), ("b", 2)]);
        assert_eq!(placed, Ok(vec![1, 2, 3]));
    }

    #[test]
    fn a_keyword_only_parameter_follows_the_positional_ones() {
        let params = names(&["a", "k"]);
        let required = [true; 2];
        let shape = shape(&params, &required, Some(1));
        assert_eq!(place_operands(&shape, 0, &[1], &[("k", 2)]), Ok(vec![1, 2]));
        assert!(place_operands(&shape, 0, &[1, 2], &[]).is_err());
    }

    #[test]
    fn an_omitted_default_is_left_out() {
        let params = names(&["a", "b"]);
        let required = [true, false];
        let shape = shape(&params, &required, None);
        assert_eq!(place_operands(&shape, 0, &[1], &[]), Err(Unplaced::LeftOut));
    }

    #[test]
    fn leading_parameters_are_bound_already() {
        let params = names(&["capture", "a", "b"]);
        let required = [true; 3];
        let shape = shape(&params, &required, None);
        assert_eq!(
            place_operands(&shape, 1, &[], &[("b", 2), ("a", 1)]),
            Ok(vec![1, 2])
        );
    }
}
