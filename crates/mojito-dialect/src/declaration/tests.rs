//! The compiler-known requirements beside the signatures they declare.

use mojito_symbol::symbol::{SignatureKey, TRAIT_DISPATCH, method_symbol};

use super::*;
use crate::mangling::HandleForm;
use crate::registered_context;

/// `Copyable`'s initializer requirement is dispatched by the symbol a
/// requirement a trait declares with its signature is.
#[test]
fn the_copy_initializer_is_dispatched_by_its_signature() {
    let ctx = registered_context();
    let requirement = TraitDeclaration::copy_initializer();
    let types = TraitDeclaration::lifecycle_types(&ctx, "Copyable").expect("is a lifecycle trait");
    let own: TypeHandle = ParamType::get(&ctx, ParamTypeBody::SelfType).into();
    assert_eq!(
        types[0].parameters,
        [RefType::implicit(&ctx, own, 0, false)]
    );
    let key = SignatureKey::of(&HandleForm(&ctx), [&own], None)
        .with_keyword_names(requirement.param_names.clone());
    assert_eq!(
        requirement.dispatch,
        method_symbol(TRAIT_DISPATCH, "__init__", &key)
    );
}
