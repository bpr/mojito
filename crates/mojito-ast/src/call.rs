//! Phase-neutral function-call argument binding.
//!
//! Checking, MIR declaration lowering, and runtime frame construction share
//! this structural contract. It deliberately knows nothing about types or
//! values; each phase interprets the matched slots. The error adaptations
//! kept here are `MatchError::into_type_error` and
//! `ParamMatchError::into_type_error`, the checker-facing renderings that
//! must live beside the types they convert.

use crate::ast::{DeclaredParam, ExprKind, ParamArg, ParamKind};
use mojito_common::error::TypeError;

#[derive(Clone, Copy)]
/// Source argument selected for one regular parameter slot.
pub enum ArgSlot {
    Positional(usize),
    Keyword(usize),
    Default,
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// Structural reason an argument list cannot bind to a declaration.
pub enum MatchError {
    TooManyPositional {
        expected: usize,
        got: usize,
    },
    UnknownKeyword(String),
    PositionalOnly(String),
    Duplicate(String),
    Missing(String),
    /// A `*pack` did not land in the callee's positional collector: it
    /// filled a regular slot, or the callee has no collector.
    SpreadOutsideVariadic,
    /// A forwarded `**kwargs^` shares the callee's keyword collector with
    /// a keyword argument no named parameter claims.
    KeywordsBesideForward,
}

#[derive(Clone, Copy)]
/// Whether positional and keyword overflow collectors are present.
pub struct CallVariadics {
    pub positional: bool,
    pub keyword: bool,
}

/// Checker-facing adaptation: the structural mismatch as a `TypeError`.
impl MatchError {
    pub fn into_type_error(self, func: &str) -> TypeError {
        let func = mojito_common::error::declared_spelling(func);
        match self {
            Self::TooManyPositional { expected, got } => TypeError::ArityMismatch {
                name: func.to_string(),
                expected,
                got,
            },
            Self::UnknownKeyword(k) => TypeError::BadCall {
                func: func.to_string(),
                reason: format!("unexpected keyword argument '{k}'"),
            },
            Self::PositionalOnly(k) => TypeError::BadCall {
                func: func.to_string(),
                reason: format!("argument '{k}' is positional-only"),
            },
            Self::Duplicate(k) => TypeError::BadCall {
                func: func.to_string(),
                reason: format!("argument '{k}' supplied more than once"),
            },
            Self::Missing(m) => TypeError::BadCall {
                func: func.to_string(),
                reason: format!("missing required argument '{m}'"),
            },
            Self::SpreadOutsideVariadic => TypeError::BadCall {
                func: func.to_string(),
                reason: "unpack is only supported when the callee accepts a variadic pack"
                    .to_string(),
            },
            Self::KeywordsBesideForward => TypeError::BadCall {
                func: func.to_string(),
                reason: "combining a '**' unpack with other keyword arguments for '**kwargs' \
                         is not supported"
                    .to_string(),
            },
        }
    }
}
/// Fully matched regular slots plus variadic overflow source indexes.
pub struct CallSlots {
    pub slots: Vec<ArgSlot>,
    pub positional_overflow: Vec<usize>,
    pub keyword_overflow: Vec<usize>,
}

/// One declared compile-time parameter, as bracket binding sees it.
pub trait CompileTimeParam {
    /// The name a keyword argument spells, without a pack's `*`.
    fn keyword(&self) -> &str;
    /// Whether the parameter is declared before `//`.
    fn infer_only(&self) -> bool;
    /// Whether the parameter is a pack (`*Ts`, `*values: Int`).
    fn variadic(&self) -> bool;
    /// Whether the parameter is declared after a bare `*` or a pack, so
    /// only a keyword argument binds it.
    fn keyword_only(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// Structural reason a compile-time bracket list cannot bind to a
/// declaration's parameters.
pub enum ParamMatchError {
    /// A positional argument left over once every slot that is not
    /// infer-only is full.
    UnexpectedParameter {
        skipped_infer_only: bool,
        expected: usize,
        got: usize,
    },
    /// A keyword naming a slot another argument already filled.
    UnexpectedKeyword(String),
    UnknownKeyword(String),
    /// A `...` that is not the list's last, positional argument.
    MisplacedRest,
}

/// Checker-facing adaptation: the structural mismatch as a `TypeError`.
impl ParamMatchError {
    pub fn into_type_error(self, name: &str) -> TypeError {
        match self {
            Self::UnexpectedParameter {
                skipped_infer_only: true,
                ..
            } => TypeError::BadCall {
                func: name.to_string(),
                reason: "unexpected parameter".to_string(),
            },
            Self::UnexpectedParameter { expected, got, .. } => TypeError::WrongTypeArgCount {
                name: name.to_string(),
                expected,
                got,
            },
            Self::UnexpectedKeyword(keyword) => TypeError::BadCall {
                func: name.to_string(),
                reason: format!("unexpected keyword parameter '{keyword}'"),
            },
            Self::UnknownKeyword(keyword) => TypeError::Unsupported(format!(
                "generic '{name}' has no parameter named '{keyword}'"
            )),
            Self::MisplacedRest => TypeError::BadCall {
                func: name.to_string(),
                reason: "'...' must be the last parameter".to_string(),
            },
        }
    }
}

/// How the `*pack` unpacks of a call fill the callee's positional collector.
///
/// One pack is forwarded whole, or the collector takes the concatenation of
/// every overflow operand, plain and unpacked, as upstream's call emission
/// splits them into segments (`emitConcatenatedPack`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpreadBinding {
    /// The unpack at this position is the collector's one operand.
    Whole(usize),
    /// The collector takes several operands, at least one of them unpacked.
    Concatenated,
}

/// Bind the unpacks at the positions `spreads` to the callee's collector.
///
/// Every one must land in it, never in a regular slot, as upstream's parser
/// no longer limits where an unpack sits or how many a call holds (the
/// callee decides). `None` when the call unpacks nothing.
pub fn bind_spreads(
    matched: &CallSlots,
    spreads: &[usize],
) -> Result<Option<SpreadBinding>, MatchError> {
    if spreads.is_empty() {
        return Ok(None);
    }
    if !spreads
        .iter()
        .all(|spread| matched.positional_overflow.contains(spread))
    {
        return Err(MatchError::SpreadOutsideVariadic);
    }
    Ok(Some(match matched.positional_overflow.as_slice() {
        [whole] => SpreadBinding::Whole(*whole),
        _ => SpreadBinding::Concatenated,
    }))
}

/// Whether the `*pack` at `spread` bound to the callee's positional
/// collector by itself: the whole forwarded pack is that collector's one
/// argument, never a regular slot's.
pub fn bind_spread(matched: &CallSlots, spread: usize) -> Result<(), MatchError> {
    match bind_spreads(matched, &[spread])? {
        Some(SpreadBinding::Whole(_)) => Ok(()),
        _ => Err(MatchError::SpreadOutsideVariadic),
    }
}

/// Whether a forwarded `**kwargs^` bound the callee's keyword collector alone.
///
/// `forwarded` says whether the call forwards one: as upstream's call passes
/// the forwarded dictionary whole, no keyword argument may share the
/// collector with it.
pub const fn bind_keyword_forward(matched: &CallSlots, forwarded: bool) -> Result<(), MatchError> {
    if forwarded && !matched.keyword_overflow.is_empty() {
        Err(MatchError::KeywordsBesideForward)
    } else {
        Ok(())
    }
}

/// Match positional and keyword arguments to regular parameter slots.
pub fn match_call_slots(
    param_names: &[String],
    required: &[bool],
    positional_only: Option<usize>,
    keyword_only: Option<usize>,
    npos: usize,
    kw_names: &[&str],
    variadics: CallVariadics,
) -> Result<CallSlots, MatchError> {
    let nparams = param_names.len();
    debug_assert_eq!(required.len(), nparams);
    let positional_limit = keyword_only.unwrap_or(nparams).min(nparams);
    if npos > positional_limit && !variadics.positional {
        return Err(MatchError::TooManyPositional {
            expected: positional_limit,
            got: npos + kw_names.len(),
        });
    }
    let n_regular_pos = npos.min(positional_limit);
    let positional_overflow = if variadics.positional {
        (positional_limit..npos).collect()
    } else {
        Vec::new()
    };
    let mut slots = vec![None; nparams];
    let mut keyword_overflow = Vec::new();
    for (index, slot) in slots.iter_mut().enumerate().take(n_regular_pos) {
        *slot = Some(ArgSlot::Positional(index));
    }
    for (keyword_index, keyword) in kw_names.iter().enumerate() {
        if kw_names[..keyword_index].contains(keyword) {
            return Err(MatchError::Duplicate((*keyword).to_string()));
        }
        let Some(parameter_index) = param_names.iter().position(|name| name == keyword) else {
            if variadics.keyword {
                keyword_overflow.push(keyword_index);
                continue;
            }
            return Err(MatchError::UnknownKeyword((*keyword).to_string()));
        };
        if positional_only.is_some_and(|limit| parameter_index < limit) {
            return Err(MatchError::PositionalOnly((*keyword).to_string()));
        }
        if slots[parameter_index].is_some() {
            return Err(MatchError::Duplicate((*keyword).to_string()));
        }
        slots[parameter_index] = Some(ArgSlot::Keyword(keyword_index));
    }
    let mut matched = Vec::with_capacity(nparams);
    for (index, slot) in slots.into_iter().enumerate() {
        match slot {
            Some(slot) => matched.push(slot),
            None if required[index] => {
                return Err(MatchError::Missing(param_names[index].clone()));
            }
            None => matched.push(ArgSlot::Default),
        }
    }
    Ok(CallSlots {
        slots: matched,
        positional_overflow,
        keyword_overflow,
    })
}

/// Match a `@fieldwise_init` construction's arguments to the struct's fields.
///
/// The synthesized constructor takes one required parameter per field, named
/// after it, in declaration order, so every returned slot is positional or
/// keyword, never a default.
pub fn match_fieldwise_slots(
    field_names: &[String],
    npos: usize,
    kw_names: &[&str],
) -> Result<Vec<ArgSlot>, MatchError> {
    match_call_slots(
        field_names,
        &vec![true; field_names.len()],
        None,
        None,
        npos,
        kw_names,
        CallVariadics {
            positional: false,
            keyword: false,
        },
    )
    .map(|matched| matched.slots)
}

/// The parameter one operand of a positional call binds, in its callee's
/// [`CallLayout`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutSlot {
    /// The regular parameter at this index.
    Regular(usize),
    /// The positional collector (`*args`).
    Variadic,
    /// The keyword collector (`**kwargs`).
    KwVariadic,
}

/// The operand layout of a call below MIR lowering.
///
/// As upstream's call passes one operand per declared parameter in
/// declaration order, it holds the regular parameters, the positional
/// collector among them at `variadic` (a regular-parameter index), and the
/// keyword collector at `kw_variadic` (an index among both), its last slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallLayout {
    pub regular: usize,
    pub variadic: Option<usize>,
    pub kw_variadic: Option<usize>,
}

/// The operands of a positional call, per slot of its callee's
/// [`CallLayout`]: each regular parameter's operand index, `None` for a
/// trailing default the call leaves to the callee, and each collector's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutOperands {
    pub regular: Vec<Option<usize>>,
    pub variadic: Option<usize>,
    pub kw_variadic: Option<usize>,
}

impl CallLayout {
    /// The layout of `regular` parameters with a positional collector at
    /// `variadic` (`None` when the callee takes none; the end when the
    /// index is unrecorded) and a keyword collector, when `kw_variadic`,
    /// at `kw_variadic_index` (the end when unrecorded).
    pub fn new(
        regular: usize,
        variadic: Option<Option<usize>>,
        kw_variadic: Option<Option<usize>>,
    ) -> Self {
        let variadic = variadic.map(|index| index.unwrap_or(regular).min(regular));
        let kw_variadic = kw_variadic
            .map(|index| index.unwrap_or_else(|| regular + usize::from(variadic.is_some())));
        Self {
            regular,
            variadic,
            kw_variadic,
        }
    }

    /// How many operands a complete call passes.
    pub const fn len(&self) -> usize {
        self.regular + self.variadic.is_some() as usize + self.kw_variadic.is_some() as usize
    }

    /// Whether the layout has no slot.
    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The layout past its first `leading` regular parameters, which a
    /// call through a closure value passes from its captures.
    #[must_use]
    pub fn after(self, leading: usize) -> Self {
        Self {
            regular: self.regular.saturating_sub(leading),
            variadic: self.variadic.map(|index| index.saturating_sub(leading)),
            kw_variadic: self.kw_variadic.map(|index| index.saturating_sub(leading)),
        }
    }

    /// The parameter the operand at `index` binds; `None` past the layout.
    pub fn slot(&self, index: usize) -> Option<LayoutSlot> {
        if index >= self.len() {
            return None;
        }
        let mut index = index;
        if let Some(keyword) = self.kw_variadic {
            if index == keyword {
                return Some(LayoutSlot::KwVariadic);
            }
            index -= usize::from(index > keyword);
        }
        if let Some(positional) = self.variadic {
            if index == positional {
                return Some(LayoutSlot::Variadic);
            }
            index -= usize::from(index > positional);
        }
        Some(LayoutSlot::Regular(index))
    }

    /// The operand position of `slot`; `None` when the layout lacks it.
    pub fn position(&self, slot: LayoutSlot) -> Option<usize> {
        (0..self.len()).find(|&index| self.slot(index) == Some(slot))
    }

    /// Bind a call passing `npos` operands in this layout. A call may stop
    /// short of trailing regular parameters `required` does not require,
    /// whose defaults the callee then supplies; any other count is the
    /// mismatch it names.
    pub fn bind(
        &self,
        param_names: &[String],
        required: &[bool],
        npos: usize,
    ) -> Result<LayoutOperands, MatchError> {
        let len = self.len();
        if npos > len {
            return Err(MatchError::TooManyPositional {
                expected: len,
                got: npos,
            });
        }
        let mut operands = LayoutOperands {
            regular: vec![None; self.regular],
            variadic: None,
            kw_variadic: None,
        };
        for index in 0..len {
            match self.slot(index) {
                Some(LayoutSlot::Regular(slot)) if index < npos => {
                    operands.regular[slot] = Some(index);
                }
                Some(LayoutSlot::Regular(slot)) if !required.get(slot).copied().unwrap_or(true) => {
                }
                Some(LayoutSlot::Regular(slot)) => {
                    return Err(MatchError::Missing(
                        param_names.get(slot).cloned().unwrap_or_default(),
                    ));
                }
                Some(LayoutSlot::Variadic) if index < npos => operands.variadic = Some(index),
                Some(LayoutSlot::KwVariadic) if index < npos => operands.kw_variadic = Some(index),
                Some(LayoutSlot::Variadic) => return Err(MatchError::SpreadOutsideVariadic),
                Some(LayoutSlot::KwVariadic) | None => {
                    return Err(MatchError::Missing("**".to_string()));
                }
            }
        }
        Ok(operands)
    }

    /// The operands of a call `matched` binds against this layout's
    /// declaration, in layout order: each regular slot's positional or
    /// keyword operand, the positional collector the call passes alone,
    /// and its one keyword-overflow operand as the keyword collector.
    /// `None` when a slot is left out or a collector is not passed whole.
    pub fn place<T: Copy>(
        &self,
        matched: &CallSlots,
        positional: &[T],
        keywords: &[T],
    ) -> Option<Vec<T>> {
        (0..self.len())
            .map(|index| match self.slot(index)? {
                LayoutSlot::Regular(slot) => match matched.slots.get(slot)? {
                    ArgSlot::Positional(operand) => positional.get(*operand).copied(),
                    ArgSlot::Keyword(operand) => keywords.get(*operand).copied(),
                    ArgSlot::Default => None,
                },
                LayoutSlot::Variadic => match matched.positional_overflow.as_slice() {
                    [operand] => positional.get(*operand).copied(),
                    _ => None,
                },
                LayoutSlot::KwVariadic => match matched.keyword_overflow.as_slice() {
                    [operand] => keywords.get(*operand).copied(),
                    _ => None,
                },
            })
            .collect()
    }
}

/// Convert a parser marker to the regular-parameter index space used by
/// calls. A named `out` result is not part of that space: the caller never
/// supplies it.
#[allow(
    clippy::single_option_map,
    reason = "all 14 call sites thread Option<usize> through unchanged"
)]
pub fn regular_marker_index<P: DeclaredParam>(
    params: &[P],
    marker: Option<usize>,
) -> Option<usize> {
    marker.map(|index| {
        params[..index]
            .iter()
            .filter(|parameter| {
                parameter.kind() == ParamKind::Regular && !parameter.is_named_result()
            })
            .count()
    })
}

/// Effective keyword-only boundary after combining `*` and `*args` markers.
pub fn effective_keyword_only_index<P: DeclaredParam>(
    params: &[P],
    keyword_only: Option<usize>,
    variadic_index: Option<usize>,
) -> Option<usize> {
    [
        regular_marker_index(params, keyword_only),
        regular_marker_index(params, variadic_index),
    ]
    .into_iter()
    .flatten()
    .min()
}

/// The parameter each compile-time bracket argument binds, in argument
/// order, given each argument's keyword (`None` for a positional one).
///
/// Positional arguments bind first, in order, each to the next parameter
/// that is not infer-only; a pack takes every positional argument from its
/// slot on. Each keyword then binds its parameter by name, an infer-only one
/// included. Where a keyword is written plays no part, so `C[b=2, 1]` binds
/// `1` to `a`, except that an infer-only parameter binds by keyword only
/// ahead of every positional argument: the first positional argument steps
/// past the infer-only list, as upstream's binder does, so `f[Int, o=x]`
/// is an unexpected keyword where `f[o=x, Int]` binds. The first
/// positional mismatch is reported before any keyword one.
pub fn match_parameter_slots<P: CompileTimeParam>(
    params: &[P],
    keywords: &[Option<&str>],
) -> Result<Vec<usize>, ParamMatchError> {
    let bound = bind_parameter_slots(params, keywords);
    let mut positional_first = bound
        .iter()
        .zip(keywords)
        .filter(|(_, keyword)| keyword.is_none())
        .chain(
            bound
                .iter()
                .zip(keywords)
                .filter(|(_, keyword)| keyword.is_some()),
        );
    if let Some(error) = positional_first.find_map(|(slot, _)| slot.as_ref().err()) {
        return Err(error.clone());
    }
    Ok(bound.into_iter().flatten().collect())
}

/// Per bracket argument, the parameter it binds by
/// [`match_parameter_slots`]' rule, or why it binds none.
///
/// A consumer that tolerates an argument binding nothing (a lowered list's
/// erased origin argument) reads each result on its own; one argument's
/// mismatch leaves every other binding as the rule makes it.
pub fn bind_parameter_slots<P: CompileTimeParam>(
    params: &[P],
    keywords: &[Option<&str>],
) -> Vec<Result<usize, ParamMatchError>> {
    let expected = params
        .iter()
        .filter(|param| !param.infer_only() && !param.keyword_only())
        .count();
    let mut filled = vec![false; params.len()];
    let mut next = 0;
    let mut skipped_infer_only = false;
    let positional: Vec<Option<Result<usize, ParamMatchError>>> = keywords
        .iter()
        .map(|keyword| {
            if keyword.is_some() {
                return None;
            }
            while params.get(next).is_some_and(CompileTimeParam::infer_only) {
                skipped_infer_only = true;
                next += 1;
            }
            let Some(param) = params.get(next).filter(|param| !param.keyword_only()) else {
                return Some(Err(ParamMatchError::UnexpectedParameter {
                    skipped_infer_only,
                    expected,
                    got: keywords.len(),
                }));
            };
            let index = next;
            filled[index] = true;
            next += usize::from(!param.variadic());
            Some(Ok(index))
        })
        .collect();
    let first_positional = keywords.iter().position(Option::is_none);
    positional
        .into_iter()
        .zip(keywords)
        .enumerate()
        .map(|(position, (slot, keyword))| {
            slot.unwrap_or_else(|| {
                let keyword = keyword.unwrap_or_default();
                let after_positional = first_positional.is_some_and(|first| first < position);
                match params.iter().position(|param| param.keyword() == keyword) {
                    None => Err(ParamMatchError::UnknownKeyword(keyword.to_string())),
                    Some(index)
                        if filled[index] || (after_positional && params[index].infer_only()) =>
                    {
                        Err(ParamMatchError::UnexpectedKeyword(keyword.to_string()))
                    }
                    Some(index) => {
                        filled[index] = true;
                        Ok(index)
                    }
                }
            })
        })
        .collect()
}

/// How a bracket argument leaves a parameter unbound: a `_` its own slot,
/// a trailing `...` every slot the arguments before it leave, defaulted
/// ones included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unbound {
    Hole,
    Rest,
}

/// The unbound marker `argument` spells itself (`_` or `...`, in either
/// spelling the parser gives it), a keyword argument's value not looked
/// through.
pub fn unbound_marker(argument: &ParamArg) -> Option<Unbound> {
    let name = match argument {
        ParamArg::Value(value) => match &value.kind {
            ExprKind::Identifier(name) => name,
            _ => return None,
        },
        ParamArg::Named { .. } => return None,
    };
    match name.as_str() {
        "_" => Some(Unbound::Hole),
        "..." => Some(Unbound::Rest),
        _ => None,
    }
}

/// A bracket list's binding with its unbound markers taken out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnboundSlots {
    /// How many leading arguments bind a slot, `_` included: the list
    /// without its trailing `...`.
    pub listed: usize,
    /// The positions of the arguments that bind a value.
    pub kept: Vec<usize>,
    /// Per parameter, the marker that leaves it unbound, if any.
    pub open: Vec<Option<Unbound>>,
}

impl UnboundSlots {
    /// Whether the list leaves any parameter unbound.
    pub fn any_open(&self) -> bool {
        self.open.iter().any(Option::is_some)
    }
}

/// The parameters a bracket list leaves unbound.
///
/// As upstream's parameter inference marks them, a `_` (positional or
/// keyword) leaves its own slot unbound, installing no default there, and
/// a trailing `...` every slot that is not infer-only and no other argument
/// fills.
pub fn bracket_unbound_slots<P: CompileTimeParam>(
    params: &[P],
    arguments: &[ParamArg],
) -> Result<UnboundSlots, ParamMatchError> {
    let marker = |argument: &ParamArg| match argument {
        ParamArg::Named { value, .. } => unbound_marker(value),
        positional @ ParamArg::Value(_) => unbound_marker(positional),
    };
    let rest = matches!(arguments.last(), Some(last @ ParamArg::Value(_))
        if unbound_marker(last) == Some(Unbound::Rest));
    let bound = &arguments[..arguments.len() - usize::from(rest)];
    if bound
        .iter()
        .any(|argument| marker(argument) == Some(Unbound::Rest))
    {
        return Err(ParamMatchError::MisplacedRest);
    }
    let slots = match_parameter_slots(params, &bracket_keywords(bound))?;
    let mut open = vec![None; params.len()];
    let mut filled = vec![false; params.len()];
    let mut kept = Vec::with_capacity(bound.len());
    for (position, (argument, slot)) in bound.iter().zip(slots).enumerate() {
        filled[slot] = true;
        if marker(argument) == Some(Unbound::Hole) {
            open[slot] = Some(Unbound::Hole);
        } else {
            kept.push(position);
        }
    }
    if rest {
        for (index, param) in params.iter().enumerate() {
            if !filled[index] && !param.infer_only() {
                open[index] = Some(Unbound::Rest);
            }
        }
    }
    Ok(UnboundSlots {
        listed: bound.len(),
        kept,
        open,
    })
}

/// Each source bracket argument's keyword, as [`match_parameter_slots`]
/// reads it.
pub fn bracket_keywords(arguments: &[ParamArg]) -> Vec<Option<&str>> {
    arguments
        .iter()
        .map(|argument| match argument {
            ParamArg::Named { name, .. } => Some(name.as_str()),
            ParamArg::Value(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Param(&'static str, bool, bool);

    struct KeywordOnly(Param);

    impl CompileTimeParam for KeywordOnly {
        fn keyword(&self) -> &str {
            self.0.keyword()
        }

        fn infer_only(&self) -> bool {
            self.0.infer_only()
        }

        fn variadic(&self) -> bool {
            self.0.variadic()
        }

        fn keyword_only(&self) -> bool {
            self.0.0 == "k"
        }
    }

    impl CompileTimeParam for Param {
        fn keyword(&self) -> &str {
            self.0
        }

        fn infer_only(&self) -> bool {
            self.1
        }

        fn variadic(&self) -> bool {
            self.2
        }
    }

    #[test]
    fn match_parameter_slots_binds_positionals_before_keywords() {
        let params = [Param("a", false, false), Param("b", false, false)];
        assert_eq!(
            match_parameter_slots(&params, &[Some("b"), None]),
            Ok(vec![1, 0])
        );
        assert_eq!(
            match_parameter_slots(&params, &[Some("a"), None]),
            Err(ParamMatchError::UnexpectedKeyword("a".to_string()))
        );
    }

    #[test]
    fn match_parameter_slots_binds_an_infer_only_parameter_by_keyword() {
        let params = [Param("T", true, false), Param("n", false, false)];
        assert_eq!(
            match_parameter_slots(&params, &[Some("T"), Some("n")]),
            Ok(vec![0, 1])
        );
        assert_eq!(
            match_parameter_slots(&params, &[Some("T"), None]),
            Ok(vec![0, 1])
        );
        assert_eq!(
            match_parameter_slots(&params, &[None, None]),
            Err(ParamMatchError::UnexpectedParameter {
                skipped_infer_only: true,
                expected: 1,
                got: 2,
            })
        );
    }

    #[test]
    fn match_parameter_slots_binds_an_infer_only_keyword_only_before_positionals() {
        let params = [Param("o", true, false), Param("T", false, false)];
        assert_eq!(
            match_parameter_slots(&params, &[Some("o"), None]),
            Ok(vec![0, 1])
        );
        assert_eq!(
            match_parameter_slots(&params, &[None, Some("o")]),
            Err(ParamMatchError::UnexpectedKeyword("o".to_string()))
        );
    }

    #[test]
    fn match_parameter_slots_binds_a_keyword_only_parameter_by_keyword_alone() {
        let params = [
            KeywordOnly(Param("a", false, false)),
            KeywordOnly(Param("k", false, false)),
        ];
        assert_eq!(
            match_parameter_slots(&params, &[None, Some("k")]),
            Ok(vec![0, 1])
        );
        assert_eq!(
            match_parameter_slots(&params, &[None, None]),
            Err(ParamMatchError::UnexpectedParameter {
                skipped_infer_only: false,
                expected: 1,
                got: 2,
            })
        );
    }

    #[test]
    fn match_parameter_slots_collects_positionals_after_a_keyword_into_a_pack() {
        let params = [Param("T", true, false), Param("vs", false, true)];
        assert_eq!(
            match_parameter_slots(&params, &[Some("T"), None, None]),
            Ok(vec![0, 1, 1])
        );
    }

    #[test]
    fn match_parameter_slots_rejects_a_surplus_or_unknown_argument() {
        let params = [Param("a", false, false)];
        assert_eq!(
            match_parameter_slots(&params, &[None, None]),
            Err(ParamMatchError::UnexpectedParameter {
                skipped_infer_only: false,
                expected: 1,
                got: 2,
            })
        );
        assert_eq!(
            match_parameter_slots(&params, &[Some("z")]),
            Err(ParamMatchError::UnknownKeyword("z".to_string()))
        );
    }

    #[test]
    fn match_parameter_slots_rejects_a_keyword_for_a_positionally_filled_slot() {
        let params = [Param("a", false, false), Param("b", false, false)];
        assert_eq!(
            match_parameter_slots(&params, &[Some("a"), None]),
            Err(ParamMatchError::UnexpectedKeyword("a".to_string()))
        );
    }

    #[test]
    fn bind_parameter_slots_keeps_each_binding_beside_an_unmatched_argument() {
        // An infer-only keyword after a positional argument is unexpected,
        // as the pin reports `S[1, T=Int]`.
        let params = [Param("T", true, false), Param("a", false, false)];
        assert_eq!(
            bind_parameter_slots(&params, &[None, Some("o"), Some("T"), None]),
            vec![
                Ok(1),
                Err(ParamMatchError::UnknownKeyword("o".to_string())),
                Err(ParamMatchError::UnexpectedKeyword("T".to_string())),
                Err(ParamMatchError::UnexpectedParameter {
                    skipped_infer_only: true,
                    expected: 1,
                    got: 4,
                }),
            ]
        );
    }

    fn bracket(source: &[&str]) -> Vec<ParamArg> {
        source
            .iter()
            .map(|argument| {
                let (name, value) = match argument.split_once('=') {
                    Some((name, value)) => (Some(name), value),
                    None => (None, *argument),
                };
                let value = ParamArg::Value(crate::ast::Expr::new(
                    ExprKind::Identifier(value.to_string()),
                    mojito_common::token::Span::default(),
                ));
                match name {
                    Some(name) => ParamArg::Named {
                        name: name.to_string(),
                        value: Box::new(value),
                    },
                    None => value,
                }
            })
            .collect()
    }

    fn unbound(listed: usize, kept: &[usize], open: &str) -> UnboundSlots {
        let open = open
            .chars()
            .map(|slot| match slot {
                '_' => Some(Unbound::Hole),
                '.' => Some(Unbound::Rest),
                _ => None,
            })
            .collect();
        UnboundSlots {
            listed,
            kept: kept.to_vec(),
            open,
        }
    }

    #[test]
    fn bracket_unbound_slots_marks_a_hole_and_a_trailing_rest() {
        let params = [
            Param("a", false, false),
            Param("b", false, false),
            Param("c", false, false),
        ];
        let slots = |source: &[&str]| bracket_unbound_slots(&params, &bracket(source));
        assert_eq!(slots(&["x", "_", "y"]), Ok(unbound(3, &[0, 2], "x_x")));
        assert_eq!(slots(&["b=x", "..."]), Ok(unbound(1, &[0], ".x.")));
        assert_eq!(slots(&["..."]), Ok(unbound(0, &[], "...")));
        assert_eq!(slots(&["_", "x", "..."]), Ok(unbound(2, &[1], "_x.")));
        assert_eq!(
            slots(&["a=_", "b=x", "c=y"]),
            Ok(unbound(3, &[1, 2], "_xx"))
        );
        assert_eq!(slots(&["...", "x"]), Err(ParamMatchError::MisplacedRest));
        assert_eq!(slots(&["b=..."]), Err(ParamMatchError::MisplacedRest));
    }

    #[test]
    fn bracket_unbound_slots_leaves_an_infer_only_parameter_to_inference() {
        let params = [Param("T", true, false), Param("a", false, false)];
        assert_eq!(
            bracket_unbound_slots(&params, &bracket(&["..."])),
            Ok(unbound(0, &[], "x."))
        );
    }

    fn names() -> Vec<String> {
        ["a", "b", "c"].map(str::to_string).to_vec()
    }

    #[test]
    fn matches_mixed_arguments_defaults_and_both_overflows() {
        let matched = match_call_slots(
            &names(),
            &[true, false, true],
            None,
            Some(2),
            3,
            &["c", "extra"],
            CallVariadics {
                positional: true,
                keyword: true,
            },
        )
        .unwrap();

        assert!(matches!(matched.slots[0], ArgSlot::Positional(0)));
        assert!(matches!(matched.slots[1], ArgSlot::Positional(1)));
        assert!(matches!(matched.slots[2], ArgSlot::Keyword(0)));
        assert_eq!(matched.positional_overflow, [2]);
        assert_eq!(matched.keyword_overflow, [1]);
    }

    #[test]
    fn rejects_keyword_binding_to_a_positional_only_parameter() {
        let error = match_call_slots(
            &names(),
            &[true, false, false],
            Some(1),
            None,
            0,
            &["a"],
            CallVariadics {
                positional: false,
                keyword: false,
            },
        )
        .err()
        .unwrap();
        assert_eq!(error, MatchError::PositionalOnly("a".to_string()));
    }

    #[test]
    fn rejects_duplicate_keyword_collector_entries() {
        let error = match_call_slots(
            &[],
            &[],
            None,
            None,
            0,
            &["extra", "extra"],
            CallVariadics {
                positional: false,
                keyword: true,
            },
        )
        .err()
        .expect("collector keys must remain unique");
        assert_eq!(error, MatchError::Duplicate("extra".to_string()));
    }

    #[test]
    fn spreads_concatenate_in_the_positional_collector() {
        let variadics = CallVariadics {
            positional: true,
            keyword: false,
        };
        let matched = match_call_slots(&[], &[], None, None, 3, &[], variadics)
            .expect("every operand overflows into the collector");
        assert_eq!(bind_spreads(&matched, &[]), Ok(None));
        assert_eq!(
            bind_spreads(&matched, &[1]),
            Ok(Some(SpreadBinding::Concatenated))
        );
        assert_eq!(
            bind_spreads(&matched, &[0, 2]),
            Ok(Some(SpreadBinding::Concatenated))
        );
        let alone = match_call_slots(&names()[..1], &[true], None, None, 2, &[], variadics)
            .expect("one regular slot plus the spread");
        assert_eq!(
            bind_spreads(&alone, &[1]),
            Ok(Some(SpreadBinding::Whole(1)))
        );
        assert_eq!(
            bind_spreads(&alone, &[0, 1]),
            Err(MatchError::SpreadOutsideVariadic)
        );
    }

    #[test]
    fn a_spread_binds_alone_to_the_positional_collector() {
        let variadics = CallVariadics {
            positional: true,
            keyword: false,
        };
        let matched = match_call_slots(&names()[..1], &[true], None, None, 2, &[], variadics)
            .expect("one regular slot plus the spread");
        assert_eq!(bind_spread(&matched, 1), Ok(()));
        let filled = match_call_slots(&names()[..2], &[true, true], None, None, 2, &[], variadics)
            .expect("the spread fills the second regular slot");
        assert_eq!(
            bind_spread(&filled, 1),
            Err(MatchError::SpreadOutsideVariadic)
        );
    }
}
