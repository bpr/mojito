//! How a bracketed `__mlir_type[...]` or `__mlir_attr[...]` spells the text and
//! the operands KGEN concatenates.

use mojito_ast::ast::{Expr, ExprKind, ParamArg};
use mojito_dialect::library_names::MLIR_VALUE_FIELD;

/// A bracketed `__mlir_type[...]` spelling as KGEN concatenates it.
///
/// The text pieces (the backtick-stropped arguments no plain identifier
/// spells) join without whitespace, each other argument a `{}` hole, beside
/// those operands in order.
pub(super) fn mlir_type_spelling(args: &[ParamArg]) -> (String, Vec<&ParamArg>) {
    mlir_bracket_pieces(args, |text| text.split_whitespace().collect())
}

/// A bracketed `__mlir_attr[...]` spelling as KGEN concatenates it.
///
/// The text pieces join verbatim, each operand a `{}` hole, beside those
/// operands in order, the pieces as [`mlir_type_spelling`] reads them.
pub(super) fn mlir_attribute_spelling(args: &[ParamArg]) -> (String, Vec<&ParamArg>) {
    mlir_bracket_pieces(args, str::to_string)
}

/// The parameter an MLIR type operand reads the `_mlir_value` of.
///
/// `n._mlir_value` and `Self.dtype._mlir_value` read a `SIMDLength`'s
/// `index` storage and a `DType`'s `!kgen.dtype`, which an MLIR type
/// spelling reads through the struct value itself. `None` for an operand
/// that reads no `_mlir_value`.
pub(super) fn mlir_value_operand(arg: &ParamArg) -> Option<ParamArg> {
    match arg {
        ParamArg::Value(Expr {
            kind: ExprKind::Member { object, field },
            ..
        }) if field == MLIR_VALUE_FIELD => Some(ParamArg::Value((**object).clone())),
        _ => None,
    }
}

/// The pieces of an MLIR bracket spelling, each text piece through `piece`
/// and each other argument a `{}` hole, beside those operands in order.
///
/// A text piece is a backtick-stropped argument: one no plain identifier
/// spells, or one whose source span covers its backticks (`` `8` ``,
/// `` `fast` ``), which the lexer drops from the name. A linked name
/// (`__module$std$sys$info$_empty_target`) is an identifier.
fn mlir_bracket_pieces(
    args: &[ParamArg],
    piece: impl Fn(&str) -> String,
) -> (String, Vec<&ParamArg>) {
    let mut operands = Vec::new();
    let text = args
        .iter()
        .map(|arg| match arg {
            ParamArg::Value(Expr {
                kind: ExprKind::Identifier(text),
                span: (start, end),
                ..
            }) if !text
                .chars()
                .all(|c| c == '_' || c == '$' || c.is_alphanumeric())
                || end.checked_sub(*start) == Some(text.len() + 2) =>
            {
                piece(text)
            }
            operand => {
                operands.push(operand);
                "{}".to_string()
            }
        })
        .collect();
    (text, operands)
}
