//! Upstream LIT's trait declaration (`LITOps.td`): `lit.trait_decl` and the
//! bodiless `lit.fn` requirements its body holds, with the trait declaration
//! mapped onto them.
//!
//! A declaration crosses as upstream's slots wherever one holds it:
//!
//! - `sym_name` (legalized) and the `mojito_symbol` string, as a
//!   generator's.
//! - `params`, its parameter declarations (the one `_Self` binder) as the
//!   input list of a `!kgen.generator` over `kgen.none`, as a struct's
//!   cross.
//! - `immediateParents`, the `#kgen.trait_symbols` of its `refines`, in
//!   declaration order ([`TraitSymbolsAttr`]).
//! - `linearTypeErrorMsg`, why a value known by the trait alone cannot be
//!   implicitly destroyed, absent for a trait that is or refines
//!   `Deinitable`, and with it the `mojito.trait_decl` gap, the declaring
//!   module ([`TraitDeclAttr`]).
//! - The body: one `lit.fn` per requirement, in order ([`FnOp`]).
//!
//! A requirement is a method declaration with a receiver: its
//! `funcTypeGenerator` is the signature [`crate::kgen::decl`] builds for
//! it, `sym_name` and `mojito_symbol` its dispatch symbol (overloads share
//! a source name, as upstream's mangled `lit.fn` symbols do), `sourceName`
//! its name, and its body one block ending in `hlcf.unreachable`, as
//! upstream's bodiless trait method holds. What has no upstream slot, the
//! arity the overload scan counts, is the `mojito.trait_fn` gap
//! ([`TraitFnAttr`]). Its verifier refuses a signature a requirement does not
//! have: one that raises, returns a reference, or carries the facts only
//! a function declaration holds.

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::{StringAttr, TypeAttr};
use pliron::builtin::op_interfaces::{
    IsolatedFromAboveInterface, NOpdsInterface, NResultsInterface, NoTerminatorInterface,
    OneRegionInterface, SingleBlockRegionInterface, SymbolOpInterface, SymbolTableInterface,
};
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::pliron_op;
use pliron::identifier::{Identifier, Legaliser};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::{input_err_noloc, verify_err};

use crate::declaration::{
    DeclaredCollector, DeclaredFunction, DeclaredTrait, FunctionDeclaration, FunctionProvenance,
    FunctionTypes, InlineLevel, ResultConvention, TraitDeclaration, TraitRequirement,
};
use crate::op_attributes::op_attr;
use crate::registration::register_op_interfaces;

use crate::hlcf::ops::{UnreachableOp, new_op};
use crate::kgen::conformance::{TraitSymbolsAttr, parent_is, string};
use crate::kgen::decl::{import_declaration, signature_types};
use crate::kgen::declared_signature::{verify_declared_parameters, verify_declared_signature};
use crate::kgen::func::PayloadConvention;
use crate::kgen::ops::{FunctionLikeInterface, Signature, function_type, signature_func};
use crate::kgen::pog::{ConstraintOwner, VariadicKind};
use crate::kgen::types::{GeneratorType, NoneType};
use crate::lit::structs::{ATTR_KEY_LINEAR_TYPE_ERROR_MSG, ATTR_KEY_PARAMS};
use crate::mojito::{
    ATTR_KEY_MOJITO_SYMBOL, ATTR_KEY_MOJITO_TRAIT_DECL, ATTR_KEY_MOJITO_TRAIT_FN, TraitDeclAttr,
    TraitFnAttr,
};
use crate::types::{dyn_cast, isa};

pliron::dict_key!(
    /// The key of a `lit.trait_decl`'s parents ([`TraitSymbolsAttr`]).
    ATTR_KEY_IMMEDIATE_PARENTS,
    "immediateParents"
);
pliron::dict_key!(
    /// The key of a `lit.fn`'s source name, a string.
    ATTR_KEY_SOURCE_NAME,
    "sourceName"
);

/// `lit.trait_decl`: a trait declaration, its body its requirements.
#[pliron_op(
    name = "lit.trait_decl",
    format,
    interfaces = [
        OneRegionInterface,
        SingleBlockRegionInterface,
        NoTerminatorInterface,
        SymbolOpInterface,
        SymbolTableInterface,
        IsolatedFromAboveInterface,
        NOpdsInterface<0>,
        NResultsInterface<0>
    ],
)]
pub struct TraitDeclOp;

impl TraitDeclOp {
    /// The symbol the declaration carries.
    pub fn symbol(&self, ctx: &Context) -> Option<String> {
        string(ctx, self.get_operation(), &ATTR_KEY_MOJITO_SYMBOL)
    }

    /// The body's one block.
    pub fn body(&self, ctx: &Context) -> Ptr<BasicBlock> {
        self.get_body(ctx, 0)
    }

    /// The declaration's parents, in declaration order.
    pub fn parents(&self, ctx: &Context) -> Option<Vec<String>> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<TraitSymbolsAttr>(&ATTR_KEY_IMMEDIATE_PARENTS)
            .map(|attr| attr.0.clone())
    }

    /// Why a value known by the trait alone cannot be implicitly destroyed;
    /// `None` for a trait that is or refines `Deinitable`.
    pub fn linear_type_error_msg(&self, ctx: &Context) -> Option<String> {
        string(ctx, self.get_operation(), &ATTR_KEY_LINEAR_TYPE_ERROR_MSG)
    }

    /// The dotted path of the module declaring a linear trait.
    pub fn module_path(&self, ctx: &Context) -> Option<String> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<TraitDeclAttr>(&ATTR_KEY_MOJITO_TRAIT_DECL)
            .map(|extra| extra.module.clone())
    }

    /// The requirements the declaration itself lists, in order.
    pub fn requirements(&self, ctx: &Context) -> Vec<FnOp> {
        self.body(ctx)
            .deref(ctx)
            .iter(ctx)
            .filter_map(|op| Operation::get_op::<FnOp>(op, ctx))
            .collect()
    }

    /// The requirement the declaration itself lists under the dispatch
    /// symbol `dispatch`, not one a parent does.
    pub fn requirement(&self, ctx: &Context, dispatch: &str) -> Option<FnOp> {
        self.requirements(ctx).into_iter().find(|requirement| {
            requirement
                .get_operation()
                .deref(ctx)
                .attributes
                .get::<StringAttr>(&ATTR_KEY_MOJITO_SYMBOL)
                .is_some_and(|symbol| symbol.as_str() == dispatch)
        })
    }

    /// The `!kgen.generator` whose input list is the trait's parameters.
    pub fn generator(&self, ctx: &Context) -> Option<GeneratorType> {
        Some(dyn_cast::<GeneratorType>(ctx, self.params(ctx)?)?.clone())
    }

    /// [`Self::generator`]'s handle.
    pub fn params(&self, ctx: &Context) -> Option<TypeHandle> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<TypeAttr>(&ATTR_KEY_PARAMS)
            .map(|attr| attr.get_type(ctx))
    }
}

impl Verify for TraitDeclOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation();
        if !parent_is::<ModuleOp>(ctx, op) {
            return verify_err!(
                self.loc(ctx),
                "a `lit.trait_decl` sits in a `builtin.module`"
            );
        }
        let Some(name) = self.symbol(ctx) else {
            return verify_err!(self.loc(ctx), "a `lit.trait_decl` carries its symbol");
        };
        let params = self
            .generator(ctx)
            .filter(|generator| isa::<NoneType>(ctx, generator.body));
        let Some(params) = params else {
            return verify_err!(
                self.loc(ctx),
                "a `lit.trait_decl`'s `params` are a `!kgen.generator` over `kgen.none`"
            );
        };
        verify_declared_parameters(ctx, &self.loc(ctx), &name, &params)?;
        if self.parents(ctx).is_none() {
            return verify_err!(
                self.loc(ctx),
                "a `lit.trait_decl`'s `immediateParents` are a `#kgen.trait_symbols`"
            );
        }
        if self.linear_type_error_msg(ctx).is_some() != self.module_path(ctx).is_some() {
            return verify_err!(
                self.loc(ctx),
                "a `lit.trait_decl` carries a `linearTypeErrorMsg` exactly when it carries a \
                 `mojito.trait_decl`"
            );
        }
        let block = self.body(ctx);
        if block
            .deref(ctx)
            .iter(ctx)
            .any(|inner| !Operation::is_op::<FnOp>(inner, ctx))
        {
            return verify_err!(
                self.loc(ctx),
                "a `lit.trait_decl` holds its `lit.fn` requirements alone"
            );
        }
        Ok(())
    }
}

/// `lit.fn`: a function declaration; here a trait requirement, its body
/// one block taking its `functionType`'s inputs and ending in
/// `hlcf.unreachable`.
#[pliron_op(
    name = "lit.fn",
    format,
    interfaces = [
        OneRegionInterface,
        SingleBlockRegionInterface,
        SymbolOpInterface,
        IsolatedFromAboveInterface,
        NOpdsInterface<0>,
        NResultsInterface<0>
    ],
)]
pub struct FnOp;

impl FnOp {
    /// The bodiless requirement named `name` with `signature`, spelled
    /// `source_name`, carrying `extra`.
    pub fn new(
        ctx: &mut Context,
        name: Identifier,
        signature: &Signature,
        source_name: &str,
        extra: TraitFnAttr,
    ) -> Result<Self> {
        let function_type = signature_func(ctx, signature.func_type_generator)?.values;
        let op = crate::hlcf::ops::new_op::<Self>(ctx, vec![], vec![], 1);
        op.set_symbol_name(ctx, name);
        signature.set(ctx, op.get_operation(), function_type);
        {
            let attributes = &mut op.get_operation().deref_mut(ctx).attributes;
            attributes.set(
                ATTR_KEY_SOURCE_NAME.clone(),
                StringAttr::new(source_name.to_string()),
            );
            attributes.set(ATTR_KEY_MOJITO_TRAIT_FN.clone(), extra);
        }
        let inputs = function_inputs(ctx, function_type);
        let block = BasicBlock::new(ctx, None, inputs);
        block.insert_at_front(op.get_region(ctx), ctx);
        new_op::<UnreachableOp>(ctx, Vec::new(), Vec::new(), 0)
            .get_operation()
            .insert_at_back(block, ctx);
        Ok(op)
    }

    /// The name the requirement is spelled by.
    pub fn source_name(&self, ctx: &Context) -> Option<String> {
        string(ctx, self.get_operation(), &ATTR_KEY_SOURCE_NAME)
    }

    /// The `mojito.trait_fn` the requirement carries.
    pub fn extra(&self, ctx: &Context) -> Option<TraitFnAttr> {
        op_attr::<TraitFnAttr>(ctx, self.get_operation(), &ATTR_KEY_MOJITO_TRAIT_FN)
    }
}

impl FunctionLikeInterface for FnOp {
    fn result_types(&self, ctx: &Context) -> Vec<TypeHandle> {
        function_type(ctx, self.get_operation())
            .and_then(|ty| dyn_cast::<FunctionType>(ctx, ty).map(|ty| ty.res_types()))
            .unwrap_or_default()
    }
}

impl Verify for FnOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation();
        if !parent_is::<TraitDeclOp>(ctx, op) {
            return verify_err!(self.loc(ctx), "a `lit.fn` sits in a `lit.trait_decl`");
        }
        let signature = Signature::of(ctx, op)?;
        let values = signature_func(ctx, signature.func_type_generator)?.values;
        if Some(values) != function_type(ctx, op) {
            return verify_err!(
                self.loc(ctx),
                "a `lit.fn`'s `functionType` is its signature's values"
            );
        }
        if self.source_name(ctx).is_none() || self.extra(ctx).is_none() {
            return verify_err!(
                self.loc(ctx),
                "a `lit.fn` carries its `sourceName` and its `mojito.trait_fn`"
            );
        }
        verify_declared_signature(ctx, &self.loc(ctx), &signature, true)?;
        if !signs_requirement(ctx, &signature)? {
            return verify_err!(
                self.loc(ctx),
                "a `lit.fn` neither raises, returns a reference, nor carries a keyword \
                 collector's convention, a `where` clause, or an inline level"
            );
        }
        let block = self.get_body(ctx, 0);
        let arguments: Vec<TypeHandle> = block
            .deref(ctx)
            .arguments()
            .map(|argument| argument.get_type(ctx))
            .collect();
        let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
        let unreachable =
            matches!(ops.as_slice(), [only] if Operation::is_op::<UnreachableOp>(*only, ctx));
        if arguments != function_inputs(ctx, values) || !unreachable {
            return verify_err!(
                self.loc(ctx),
                "a requirement's `lit.fn` body is one `hlcf.unreachable` block taking its \
                 `functionType`'s inputs"
            );
        }
        Ok(())
    }
}

/// What the `lit.trait_decl` of a declaration holds, before the op is made:
/// its slots, then its requirements, as a package's record holds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraitForm {
    /// The `mojito_symbol`.
    pub name: String,
    pub params: TypeHandle,
    pub immediate_parents: Vec<String>,
    pub linear_type_error_msg: Option<String>,
    /// The declaring module's dotted path.
    pub module: String,
    pub requirements: Vec<RequirementForm>,
}

impl TraitForm {
    /// The form of `declared`. A requirement whose signature does not
    /// cross is refused by name.
    ///
    /// # Errors
    ///
    /// Such a requirement.
    pub fn of(ctx: &Context, declared: &DeclaredTrait) -> Result<Self> {
        let DeclaredTrait {
            declaration,
            param_list,
            requirements,
        } = declared;
        if requirements.len() != declaration.requirements.len() {
            return input_err_noloc!(
                "trait `{}` types each of its requirements",
                declaration.name
            );
        }
        Ok(Self {
            name: declaration.name.clone(),
            params: *param_list,
            immediate_parents: declaration.refines.clone(),
            linear_type_error_msg: declaration.linear_type_error_msg.clone(),
            module: declaration.module.clone(),
            requirements: declaration
                .requirements
                .iter()
                .zip(requirements)
                .map(|(requirement, types)| {
                    let declared = DeclaredFunction {
                        declaration: requirement_declaration(requirement),
                        types: types.clone(),
                    };
                    Ok(RequirementForm {
                        signature: import_declaration(ctx, &declared)?.0,
                        source_name: requirement.name.clone(),
                        extra: TraitFnAttr {
                            arity: requirement.arity as u64,
                        },
                    })
                })
                .collect::<Result<_>>()?,
        })
    }

    /// The types of each requirement of `declaration`, whose form this is:
    /// what [`Self::of`] made the form of.
    ///
    /// # Errors
    ///
    /// A requirement whose signature is not the declaration's.
    pub fn types(
        &self,
        ctx: &Context,
        declaration: &TraitDeclaration,
    ) -> Result<Vec<FunctionTypes>> {
        (self.requirements.iter().zip(&declaration.requirements))
            .map(|(form, requirement)| {
                signature_types(ctx, &form.signature, &requirement_declaration(requirement))
            })
            .collect()
    }

    /// The `lit.trait_decl` holding the form, its symbols legalized by
    /// `legalizer`.
    ///
    /// # Errors
    ///
    /// A requirement whose signature is no function's.
    pub fn build(self, ctx: &mut Context, legalizer: &mut Legaliser) -> Result<TraitDeclOp> {
        let op = crate::hlcf::ops::new_op::<TraitDeclOp>(ctx, vec![], vec![], 1);
        op.set_symbol_name(ctx, legalizer.legalise(&self.name));
        {
            let attributes = &mut op.get_operation().deref_mut(ctx).attributes;
            attributes.set(ATTR_KEY_MOJITO_SYMBOL.clone(), StringAttr::new(self.name));
            attributes.set(ATTR_KEY_PARAMS.clone(), TypeAttr::new(self.params));
            attributes.set(
                ATTR_KEY_IMMEDIATE_PARENTS.clone(),
                TraitSymbolsAttr(self.immediate_parents),
            );
            if let Some(message) = self.linear_type_error_msg {
                attributes.set(
                    ATTR_KEY_LINEAR_TYPE_ERROR_MSG.clone(),
                    StringAttr::new(message),
                );
                attributes.set(
                    ATTR_KEY_MOJITO_TRAIT_DECL.clone(),
                    TraitDeclAttr {
                        module: self.module,
                    },
                );
            }
        }
        let block = BasicBlock::new(ctx, None, vec![]);
        block.insert_at_front(op.get_region(ctx), ctx);
        for requirement in self.requirements {
            let RequirementForm {
                signature,
                source_name,
                extra,
            } = requirement;
            let name = legalizer.legalise(&signature.symbol);
            let function = FnOp::new(ctx, name, &signature, &source_name, extra)?;
            function.get_operation().insert_at_back(block, ctx);
        }
        Ok(op)
    }
}

/// A trait's requirement, as its `lit.fn` holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementForm {
    pub signature: Signature,
    pub source_name: String,
    pub extra: TraitFnAttr,
}

/// The `lit.trait_decl` standing for `declared`, its symbols legalized
/// by `legalizer`.
///
/// # Errors
///
/// As [`TraitForm::of`] and [`TraitForm::build`].
pub fn import_trait(
    ctx: &mut Context,
    legalizer: &mut Legaliser,
    declared: &DeclaredTrait,
) -> Result<TraitDeclOp> {
    TraitForm::of(ctx, declared)?.build(ctx, legalizer)
}

/// The function declaration whose signature stands for `requirement`: a
/// method, its dispatch symbol its name, with none of the facts a
/// requirement does not keep.
pub fn requirement_declaration(requirement: &TraitRequirement) -> FunctionDeclaration {
    FunctionDeclaration {
        lowered_name: requirement.dispatch.clone(),
        param_names: requirement.param_names.clone(),
        required: requirement.required.clone(),
        variadic: requirement.variadic,
        variadic_index: requirement.variadic_index,
        kw_variadic: (requirement.has_kw_variadic)
            .then_some(DeclaredCollector { convention: None }),
        positional_only: requirement.positional_only,
        keyword_only: requirement.keyword_only,
        has_receiver: true,
        receiver_convention: requirement.receiver_convention,
        param_conventions: requirement.param_conventions.clone(),
        implicit_origins: requirement.implicit_origins,
        returns_reference: false,
        result_convention: ResultConvention::Direct,
        raises: false,
        receiver_passing: requirement.receiver_passing,
        enclosing: None,
        inline: InlineLevel::default(),
        provenance: FunctionProvenance::Source,
    }
}

/// Whether `signature` signs only what a [`TraitRequirement`] keeps: it
/// neither raises, returns a reference, nor carries a keyword collector's
/// convention, a `where` clause of its own, or an inline level.
fn signs_requirement(ctx: &Context, signature: &Signature) -> Result<bool> {
    let func = signature_func(ctx, signature.func_type_generator)?;
    let generator = dyn_cast::<GeneratorType>(ctx, signature.func_type_generator);
    let clause = generator.is_some_and(|generator| {
        let mut constraints = generator.params.body_constraints.iter();
        constraints.any(|constraint| constraint.decl == ConstraintOwner::Function)
    });
    let collector_convention =
        func.args
            .pogs
            .iter()
            .zip(&func.metadata.conventions)
            .any(|(pog, convention)| {
                pog.variadic == VariadicKind::KwVararg
                    && *convention != PayloadConvention::Unspelled
            });
    let effects = &func.metadata.effects;
    Ok(!effects.throws
        && !effects.refresult
        && !collector_convention
        && !clause
        && signature.inline == InlineLevel::default())
}

/// The inputs of the `builtin.function` `ty`.
fn function_inputs(ctx: &Context, ty: TypeHandle) -> Vec<TypeHandle> {
    dyn_cast::<FunctionType>(ctx, ty).map_or_else(Vec::new, |ty| ty.arg_types())
}

register_op_interfaces! {
    FunctionLikeInterface => [FnOp],
}

#[cfg(test)]
mod tests;
