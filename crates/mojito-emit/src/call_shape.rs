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
use pliron::printable::Printable;
use pliron::result::Result as BuildResult;
use pliron::r#type::TypeHandle;

use mojito_ast::call::ArgSlot;
use mojito_checked::checked::{CheckedCallArgument, CheckedCallArgumentSource};
use mojito_dialect::call_contract::{CallShape, CalleeSignature};
use mojito_dialect::declarations::Declarations;
use mojito_dialect::kgen::module::{Callee, KgenModule};
use mojito_dialect::kgen::types::{FuncType, GeneratorType};
use mojito_dialect::types::dyn_cast;

/// The function a call binds its arguments against and takes each omitted
/// one's default from, as its op declares it.
///
/// It is the callee, or, for a call through a bound whose requirement has
/// no body, the requirement, as upstream's requirement function type
/// declares its parameters and their default attributes.
#[derive(Clone)]
pub enum ShapedCallee<'a> {
    Declared(&'a Callee),
    Required {
        /// The trait declaring the requirement.
        trait_name: String,
        /// The requirement's `!kgen.generator`.
        signature: TypeHandle,
    },
}

impl ShapedCallee<'_> {
    /// The parameters, collectors, and operand layout the callee declares.
    ///
    /// # Errors
    ///
    /// A signature that is no function's.
    pub fn shape(&self, ctx: &Context) -> BuildResult<CallShape> {
        let (signature, operands) = match self {
            Self::Declared(callee) => (callee.signature, Some(callee.operands.clone())),
            Self::Required { signature, .. } => {
                (*signature, CalleeSignature::of_requirement(ctx, *signature))
            }
        };
        let params = dyn_cast::<GeneratorType>(ctx, signature).map(|params| params.clone());
        let func = params
            .as_ref()
            .and_then(|params| dyn_cast::<FuncType>(ctx, params.body));
        let (Some(func), Some(operands)) = (func, operands) else {
            return input_err_noloc!("`{}` is no function's signature", signature.disp(ctx));
        };
        Ok(CallShape::read(&func, params.clone(), operands))
    }
}

/// The callee a call of `name` over a receiver of type `receiver` binds
/// its arguments against, and the name it fills them as.
///
/// It is the function `name`; for a call through a trait bound
/// (`__trait_dispatch.…`), its trait's member when the requirement has a
/// body ([`requirement_member`]), else the requirement the bound declares
/// ([`KgenModule::called_requirement`]), whose defaults run whatever the
/// witness declares.
///
/// # Errors
///
/// As [`KgenModule::callee`].
pub fn resolve_callee<'a>(
    ctx: &Context,
    name: &str,
    receiver: Option<TypeHandle>,
    refined_bound: Option<&[String]>,
    (module, declarations): (&'a KgenModule, &Declarations),
) -> BuildResult<Option<(String, ShapedCallee<'a>)>> {
    if let Some(callee) = module.callee(ctx, name)? {
        return Ok(Some((name.to_string(), ShapedCallee::Declared(callee))));
    }
    if let Some(member) = requirement_member(name, declarations) {
        return Ok(module
            .callee(ctx, &member)?
            .map(|callee| (member, ShapedCallee::Declared(callee))));
    }
    Ok(module
        .called_requirement(ctx, name, receiver, refined_bound)?
        .map(|(trait_name, signature)| {
            let callee = ShapedCallee::Required {
                trait_name,
                signature,
            };
            (name.to_string(), callee)
        }))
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
        .map_err(|error| Unplaced::Unbound(format!("{error:?}")))?;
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
    use super::{ShapedCallee, Unplaced, place_operands};

    use mojito_common::literal::IntLiteral;
    use mojito_dialect::call_contract::CallShape;
    use mojito_dialect::declaration::{
        CheckedConst, DeclaredCollector, DeclaredFunction, FunctionDeclaration, FunctionTypes,
    };
    use mojito_dialect::kgen::decl::import_declaration;
    use mojito_dialect::kgen::module::Callee;
    use mojito_dialect::kgen::param::domain::closed_type;
    use mojito_dialect::kgen::pog::ArgDefaultKey;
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
        ctx: &Context,
        names: &[&str],
        required: &[bool],
        keyword_only: Option<usize>,
        variadic: bool,
    ) -> DeclaredFunction {
        let int = closed_type(ctx, &Ty::int());
        let two = ArgDefaultKey::new(ctx, (&CheckedConst::Int(IntLiteral::from(2))).into());
        let params = names.iter().map(|name| ((*name).to_string(), int));
        let positional = DeclaredFunction::positional(ctx, "f", params, int);
        DeclaredFunction {
            declaration: FunctionDeclaration {
                required: required.to_vec(),
                variadic: variadic.then_some(DeclaredCollector { convention: None }),
                variadic_index: keyword_only.filter(|_| variadic),
                keyword_only,
                ..positional.declaration
            },
            types: FunctionTypes {
                defaults: required
                    .iter()
                    .map(|required| (!required).then_some(two))
                    .collect(),
                variadic: variadic.then_some(int),
                ..positional.types
            },
        }
    }

    /// The shape of a call of `declared`.
    pub fn shape(ctx: &Context, declared: &DeclaredFunction) -> CallShape {
        let (signature, extra) = import_declaration(ctx, declared).expect("imports");
        let callee = Callee::declared(ctx, signature, &extra).expect("a function's signature");
        ShapedCallee::Declared(&callee)
            .shape(ctx)
            .expect("the declaration has a signature")
    }

    #[test]
    fn keywords_out_of_order_are_placed_by_parameter() {
        let ctx = context();
        let shape = shape(
            &ctx,
            &declaration(&ctx, &["a", "b", "c"], &[true; 3], None, false),
        );
        let placed = place_operands(&shape, 0, &[1], &[("c", 3), ("b", 2)]);
        assert_eq!(placed, Ok(vec![1, 2, 3]));
    }

    #[test]
    fn a_keyword_only_parameter_follows_the_positional_ones() {
        let ctx = context();
        let shape = shape(
            &ctx,
            &declaration(&ctx, &["a", "k"], &[true; 2], Some(1), false),
        );
        assert_eq!(place_operands(&shape, 0, &[1], &[("k", 2)]), Ok(vec![1, 2]));
        assert!(place_operands(&shape, 0, &[1, 2], &[]).is_err());
    }

    #[test]
    fn an_omitted_default_is_left_out() {
        let ctx = context();
        let shape = shape(
            &ctx,
            &declaration(&ctx, &["a", "b"], &[true, false], None, false),
        );
        assert_eq!(place_operands(&shape, 0, &[1], &[]), Err(Unplaced::LeftOut));
    }

    #[test]
    fn leading_parameters_are_bound_already() {
        let ctx = context();
        let shape = shape(
            &ctx,
            &declaration(&ctx, &["capture", "a", "b"], &[true; 3], None, false),
        );
        assert_eq!(
            place_operands(&shape, 1, &[], &[("b", 2), ("a", 1)]),
            Ok(vec![1, 2])
        );
    }
}
