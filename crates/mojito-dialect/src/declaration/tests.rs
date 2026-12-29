//! A struct's declaration as a test writes it, and the compiler-known
//! requirements beside the signatures they declare.

use mojito_symbol::symbol::{SignatureKey, TRAIT_DISPATCH, method_symbol};
use mojito_types::param_expr::ParamExpr;
use mojito_types::types::{GenericConstraint, ParamDecl, Ty};

use super::*;
use crate::kgen::func::import_generator;
use crate::kgen::param::import_param;
use crate::kgen::pog::import_constraint;
use crate::mangling::HandleForm;
use crate::mojito::PayloadAssociatedParameter;
use crate::types::import_type;

/// A conformance's trait and conditions, spelled in no context.
pub type WrittenRow = (String, Vec<GenericConstraint>);

/// A struct's declaration, its types, parameters, clauses, and values spelled
/// in no context.
#[derive(Clone)]
pub struct WrittenStruct {
    pub declaration: StructDeclaration,
    pub param_decls: Vec<ParamDecl>,
    pub fields: Vec<(String, Ty)>,
    pub associated: Vec<(String, Ty)>,
    pub parameterized: Vec<(String, Vec<PayloadAssociatedParameter>, Ty)>,
    pub conformances: Vec<WrittenRow>,
    pub declared: Vec<WrittenRow>,
    pub associated_values: Vec<(String, ParamExpr)>,
    pub parameterized_values: Vec<(String, Vec<ParamDecl>, ParamExpr)>,
}

impl WrittenStruct {
    /// A struct `name` of `param_decls` that declares its `fields` alone.
    pub fn new(name: &str, param_decls: Vec<ParamDecl>, fields: Vec<(String, Ty)>) -> Self {
        Self {
            declaration: StructDeclaration {
                name: name.to_string(),
                module: String::new(),
                explicit_destructors: HashMap::new(),
                provided_defaults: Vec::new(),
                explicit_destroy: None,
                register_passable: false,
                transparent_wrapper: false,
                members: Vec::new(),
                witness_tables: Vec::new(),
            },
            param_decls,
            fields,
            associated: Vec::new(),
            parameterized: Vec::new(),
            conformances: Vec::new(),
            declared: Vec::new(),
            associated_values: Vec::new(),
            parameterized_values: Vec::new(),
        }
    }

    /// The declaration, its types nodes of `ctx`.
    pub fn declared(&self, ctx: &Context) -> DeclaredStruct {
        let held = |ty: &Ty| import_type(ctx, ty).expect("imports");
        let members = |members: &[(String, Ty)]| {
            (members.iter().map(|(name, ty)| (name.clone(), held(ty)))).collect()
        };
        let list = |decls: &[ParamDecl]| {
            import_generator(ctx, decls, NoneType::get(ctx).into()).expect("imports")
        };
        let value = |value: &ParamExpr| import_param(ctx, value).expect("imports").0;
        let rows = |rows: &[WrittenRow]| {
            rows.iter()
                .map(|(trait_name, conditions)| StructConformance {
                    trait_name: trait_name.clone(),
                    conditions: (conditions.iter())
                        .map(|condition| import_constraint(ctx, condition).expect("imports"))
                        .collect(),
                })
                .collect()
        };
        DeclaredStruct {
            declaration: self.declaration.clone(),
            types: StructTypes {
                param_list: list(&self.param_decls),
                fields: members(&self.fields),
                associated: members(&self.associated),
                parameterized: (self.parameterized.iter())
                    .map(|(name, params, template)| PayloadAssociatedType {
                        name: name.clone(),
                        params: params.clone(),
                        template: held(template),
                    })
                    .collect(),
                conformances: rows(&self.conformances),
                declared: rows(&self.declared),
                associated_values: (self.associated_values.iter())
                    .map(|(name, member)| (name.clone(), value(member)))
                    .collect(),
                parameterized_values: (self.parameterized_values.iter())
                    .map(|(name, params, body)| PayloadAssociatedValue {
                        name: name.clone(),
                        params: list(params),
                        body: value(body),
                    })
                    .collect(),
            },
        }
    }
}

/// `Copyable`'s initializer requirement is dispatched by the symbol a
/// requirement a trait declares with its signature is.
#[test]
fn the_copy_initializer_is_dispatched_by_its_signature() {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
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
