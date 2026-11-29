//! Which compile-time expressions are requests: the one predicate the
//! checker consults before lifting such an expression into the function MIR
//! binds, which the elaborator below MIR evaluates. See
//! `docs/notes/ctfe-request-path.md`.

use mojito_ast::ast::{Expr, ExprKind};
use mojito_ast::lang_items::LangItem;
use mojito_symbol::symbol::OverloadLookup;

/// What a call by name applies, as the phase asking sees its declarations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Callee {
    /// A module `def` or overload set, generic or not.
    Function,
    /// A struct, whose construction calls its `__init__`.
    Struct,
    /// Anything else: a builtin, a local, an unknown name.
    Other,
}

/// The declarations [`applies_callable`] consults.
pub trait CalleeOracle {
    /// What a call by `name` applies.
    fn callee(&self, name: &str) -> Callee;

    /// Whether `name`, the receiver of a method call, names a struct, which
    /// makes the call a static one (`S.f(n)`).
    fn names_struct(&self, name: &str) -> bool;
}

/// Whether `expression` applies a callable the check does not fold
/// itself.
///
/// That is a call of a module `def`, a construction of a struct (`P(3)`),
/// or a static method of one (`S.f(n)`), anywhere below its root (`f(1)`,
/// `S.f(n) + 1`, `[f(1), 2]`, `L[f(2)]`). A compile-time evaluation of one
/// in a body is a request the elaborator below MIR serves from its
/// worklist. A `SIMD` construction is no request, the check folding its
/// builtin initializer or denoting any other as its application
/// (`Checker::selected_call`), and neither is a `Dict` or `Set` one, which
/// the elaborator folds as a literal; but a method of a literal is
/// (`"abc".byte_length()`, `{"a": 1}.get("a")`), and so is
/// a subscript of any display (`[2, 1][0]`, `(1, "a")[1]`, `{"a": 1}["a"]`),
/// the display's `__getitem_param__` or `__getitem__` call, and an operator over a tuple display (`(1, 2) < (1, 3)`), which calls
/// `Tuple`'s dunder.
pub fn applies_callable(expression: &Expr, oracle: &impl CalleeOracle) -> bool {
    struct Finder<'o, O> {
        oracle: &'o O,
        found: bool,
    }

    impl<O: CalleeOracle> mojito_ast::visit::Visitor for Finder<'_, O> {
        fn visit_expr(&mut self, expr: &Expr) {
            self.found |= match &expr.kind {
                ExprKind::Call { name, .. } => {
                    !super::builtins::names_range(name)
                        && !matches!(name.as_str(), "reflect" | "conforms_to" | "materialize")
                        && match self.oracle.callee(name) {
                            Callee::Function => true,
                            Callee::Struct => !is_keyed_collection(name),
                            Callee::Other => false,
                        }
                }
                ExprKind::MethodCall { object, .. } => {
                    matches!(&object.kind,
                        ExprKind::Identifier(owner) if self.oracle.names_struct(owner))
                        || is_literal(object, self.oracle)
                }
                ExprKind::Index { object, .. } => {
                    is_keyed_display(object, self.oracle)
                        || matches!(object.kind, ExprKind::ListLit(_) | ExprKind::TupleLit(_))
                }
                ExprKind::Infix(op, left, right) if op.dunder().is_some() => {
                    is_tuple_display(left) || is_tuple_display(right)
                }
                ExprKind::Compare { first, rest } => std::iter::once(&**first)
                    .chain(rest.iter().map(|(_, operand)| operand))
                    .zip(rest)
                    .any(|(left, (op, right))| {
                        op.dunder().is_some() && (is_tuple_display(left) || is_tuple_display(right))
                    }),
                _ => false,
            };
        }
    }

    if !computes_value(expression, oracle) {
        return false;
    }
    let mut finder = Finder {
        oracle,
        found: false,
    };
    mojito_ast::visit::walk_expr(&mut finder, expression);
    finder.found
}

/// Whether a `comptime` binding's initializer, module or local, is one
/// compile-time application the check lifts.
///
/// A module constant's is `$comptime$NAME$module`, a local one's
/// `$comptime$<declaration>$c<k>`.
///
/// It is when it applies a callable ([`applies_callable`]), when it is a
/// collection display (`[1, 2]`, `{"a": 1}`) or an initializer list
/// (`{1, kw=2}`), or when it calls a dictionary
/// or set's literal constructor (`Dict[K, V, H](keys, values, None)`): the
/// pin constructs each by running its initializer (it names `[1, 2]` an
/// `Array[Int, Int(2)]`), never folds one as an attribute.
pub fn lifts_comptime_value(expression: &Expr, oracle: &impl CalleeOracle) -> bool {
    applies_callable(expression, oracle)
        || matches!(
            expression.kind,
            ExprKind::ListLit(_) | ExprKind::BraceLit(_) | ExprKind::InitializerList { .. }
        )
        || (matches!(expression.kind, ExprKind::Call { .. })
            && is_keyed_display(expression, oracle))
}

/// Whether `expression` is rooted where it computes one value.
///
/// A call, an operator, a member, a display, or a subscript does (`f(1)`,
/// `S.f(n) + 1`, `[f(1), 2]`, `L[f(2)]`); a bracket application of a type
/// (`Buffer[f(2)]`) is a type, whatever its arguments apply.
pub fn computes_value(expression: &Expr, oracle: &impl CalleeOracle) -> bool {
    match &expression.kind {
        ExprKind::Index { object, .. } => !matches!(&object.kind,
            ExprKind::Identifier(name) if oracle.names_struct(name)),
        kind => matches!(
            kind,
            ExprKind::Call { .. }
                | ExprKind::MethodCall { .. }
                | ExprKind::Member { .. }
                | ExprKind::Infix(..)
                | ExprKind::Prefix(..)
                | ExprKind::Compare { .. }
                | ExprKind::ListLit(_)
                | ExprKind::TupleLit(_)
                | ExprKind::BraceLit(_)
                | ExprKind::InitializerList { .. }
        ),
    }
}

/// Whether `expression` is a dictionary or set display, bare or spelled by
/// its literal constructor (`Dict[K, V, H](keys, values, None)`).
fn is_keyed_display(expression: &Expr, oracle: &impl CalleeOracle) -> bool {
    match &expression.kind {
        ExprKind::BraceLit(_) => true,
        ExprKind::Call { name, .. } => {
            is_keyed_collection(name) && oracle.callee(name) == Callee::Struct
        }
        _ => false,
    }
}

/// Whether `name` is the linked `Dict` or `Set`, the collections a keyed
/// display builds.
fn is_keyed_collection(name: &str) -> bool {
    LangItem::of_linked(name).is_some_and(|item| matches!(item, LangItem::Dict | LangItem::Set))
}

/// Whether `expression` is a tuple display, `(1, 2)`.
const fn is_tuple_display(expression: &Expr) -> bool {
    matches!(expression.kind, ExprKind::TupleLit(_))
}

/// Whether `expression` is a literal value: a scalar, a string, a display,
/// or a construction the elaborator folds as one.
fn is_literal(expression: &Expr, oracle: &impl CalleeOracle) -> bool {
    match &expression.kind {
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::Str(_)
        | ExprKind::ListLit(_)
        | ExprKind::TupleLit(_)
        | ExprKind::BraceLit(_) => true,
        ExprKind::Call { name, .. } => {
            is_keyed_collection(name) && oracle.callee(name) == Callee::Struct
        }
        _ => false,
    }
}

/// The checker's view: a name a local binding shadows applies nothing, and
/// a struct's `Self` constructs that struct.
impl CalleeOracle for super::Checker {
    fn callee(&self, name: &str) -> Callee {
        let shadowed = self.binding_scope(name).is_some_and(|scope| scope != 0);
        let function = self.overload_sets.is_function(name)
            || matches!(
                self.lookup(name).map(mojito_types::types::Ty::kind),
                Some(
                    mojito_types::types::TyKind::Func(_)
                        | mojito_types::types::TyKind::GenericFunc(_)
                        | mojito_types::types::TyKind::Overload(_)
                )
            );
        if shadowed {
            Callee::Other
        } else if function {
            Callee::Function
        } else if self.structs.contains_key(name)
            || (name == "Self" && self.self_struct_owner().is_some())
        {
            Callee::Struct
        } else {
            Callee::Other
        }
    }

    fn names_struct(&self, name: &str) -> bool {
        self.binding_scope(name).is_none() && self.structs.contains_key(name)
    }
}
