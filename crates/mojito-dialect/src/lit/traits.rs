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
//! - The body: one `lit.fn` per requirement, in order ([`FnOp`]).
//!
//! A requirement is a method declaration with a receiver: its
//! `funcTypeGenerator` is the signature [`crate::kgen::decl`] builds for
//! it, `sym_name` and `mojito_symbol` its dispatch symbol (overloads share
//! a source name, as upstream's mangled `lit.fn` symbols do), `sourceName`
//! its name, and its body one block ending in `hlcf.unreachable`, as
//! upstream's bodiless trait method holds. What has no upstream slot, the
//! arity the overload scan counts, is the `mojito.trait_fn` gap
//! ([`TraitFnAttr`]). Export refuses a signature a requirement does not
//! keep: one that raises, returns a reference, or carries the facts only
//! a function declaration holds.

use std::cell::Ref;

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
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::identifier::{Identifier, Legaliser};
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::verify_err;

use mojito_checked::declaration::{
    FunctionDeclaration, FunctionProvenance, InlineLevel, TraitDeclaration, TraitRequirement,
};

use crate::hlcf::ops::{UnreachableOp, new_op};
use crate::kgen::conformance::{TraitSymbolsAttr, parent_is, string};
use crate::kgen::decl::{export_declaration, import_declaration};
use crate::kgen::declared_signature::verify_declared_signature;
use crate::kgen::func::{PayloadConvention, export_generator, import_generator};
use crate::kgen::ops::{FunctionLikeInterface, Signature, function_type, signature_func};
use crate::kgen::pog::{ConstraintOwner, VariadicKind};
use crate::kgen::types::{GeneratorType, NoneType};
use crate::lit::structs::ATTR_KEY_PARAMS;
use crate::mojito::{
    ATTR_KEY_MOJITO_SYMBOL, ATTR_KEY_MOJITO_TRAIT_FN, FnDeclAttr, OptionalName, TraitFnAttr,
};
use crate::types::{ExportContext, dyn_cast, isa};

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
        self.params(ctx).map(|generator| generator.clone())
    }

    /// The `!kgen.generator` over `kgen.none` of its parameters.
    fn params(self, ctx: &Context) -> Option<Ref<'_, GeneratorType>> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<TypeAttr>(&ATTR_KEY_PARAMS)
            .and_then(|attr| dyn_cast::<GeneratorType>(ctx, attr.get_type(ctx)))
            .filter(|generator| isa::<NoneType>(ctx, generator.body))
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
        if self.symbol(ctx).is_none() {
            return verify_err!(self.loc(ctx), "a `lit.trait_decl` carries its symbol");
        }
        if self.params(ctx).is_none() {
            return verify_err!(
                self.loc(ctx),
                "a `lit.trait_decl`'s `params` are a `!kgen.generator` over `kgen.none`"
            );
        }
        if self.parents(ctx).is_none() {
            return verify_err!(
                self.loc(ctx),
                "a `lit.trait_decl`'s `immediateParents` are a `#kgen.trait_symbols`"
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
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<TraitFnAttr>(&ATTR_KEY_MOJITO_TRAIT_FN)
            .cloned()
    }
}

#[op_interface_impl]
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

/// The `lit.trait_decl` standing for `declaration`, its symbols legalized
/// by `legalizer`. A requirement whose signature does not cross is
/// refused by name.
pub fn import_trait(
    ctx: &mut Context,
    legalizer: &mut Legaliser,
    declaration: &TraitDeclaration,
) -> Result<TraitDeclOp> {
    let params = import_generator(ctx, &declaration.param_decls, NoneType::get(ctx).into())?;
    let op = crate::hlcf::ops::new_op::<TraitDeclOp>(ctx, vec![], vec![], 1);
    op.set_symbol_name(ctx, legalizer.legalise(&declaration.name));
    {
        let attributes = &mut op.get_operation().deref_mut(ctx).attributes;
        attributes.set(
            ATTR_KEY_MOJITO_SYMBOL.clone(),
            StringAttr::new(declaration.name.clone()),
        );
        attributes.set(ATTR_KEY_PARAMS.clone(), TypeAttr::new(params));
        attributes.set(
            ATTR_KEY_IMMEDIATE_PARENTS.clone(),
            TraitSymbolsAttr(declaration.refines.clone()),
        );
    }
    let block = BasicBlock::new(ctx, None, vec![]);
    block.insert_at_front(op.get_region(ctx), ctx);
    for requirement in &declaration.requirements {
        let (signature, _) = import_declaration(ctx, &requirement_declaration(requirement))?;
        let extra = TraitFnAttr {
            arity: requirement.arity as u64,
        };
        let name = legalizer.legalise(&requirement.dispatch);
        let function = FnOp::new(ctx, name, &signature, &requirement.name, extra)?;
        function.get_operation().insert_at_back(block, ctx);
    }
    Ok(op)
}

/// The trait declaration `op` stands for, its expressions into `params`.
pub fn export_trait(
    ctx: &Context,
    params: &ExportContext,
    op: TraitDeclOp,
) -> Result<TraitDeclaration> {
    let Some(name) = op.symbol(ctx) else {
        return input_err_noloc!("a `lit.trait_decl` carries its symbol");
    };
    let Some(generator) = op.params(ctx) else {
        return input_err_noloc!("trait `{name}`'s `params` are a `!kgen.generator`");
    };
    let Some(refines) = op.parents(ctx) else {
        return input_err_noloc!("trait `{name}`'s `immediateParents` are a `#kgen.trait_symbols`");
    };
    let requirement_extra = FnDeclAttr {
        method: true,
        synthesized: false,
        enclosing: OptionalName::Absent,
        region_binders: import_generator(ctx, &[], NoneType::get(ctx).into())?,
    };
    let requirements = op
        .body(ctx)
        .deref(ctx)
        .iter(ctx)
        .map(|inner| {
            let Some(function) = Operation::get_op::<FnOp>(inner, ctx) else {
                return input_err_noloc!("trait `{name}` holds its `lit.fn` requirements alone");
            };
            export_requirement(ctx, params, &name, function, &requirement_extra)
        })
        .collect::<Result<_>>()?;
    Ok(TraitDeclaration {
        param_decls: export_generator(ctx, params, &generator)?,
        name,
        refines,
        requirements,
    })
}

/// The function declaration whose signature stands for `requirement`: a
/// method, its dispatch symbol its name, with none of the facts a
/// requirement does not keep.
pub fn requirement_declaration(requirement: &TraitRequirement) -> FunctionDeclaration {
    let mut declaration = FunctionDeclaration {
        lowered_name: requirement.dispatch.clone(),
        param_names: requirement.param_names.clone(),
        param_types: requirement.param_types.clone(),
        defaults: requirement.defaults.clone(),
        required: requirement.required.clone(),
        variadic: requirement.variadic.clone(),
        variadic_convention: requirement.variadic_convention,
        variadic_index: requirement.variadic_index,
        kw_variadic: requirement.kw_variadic.clone(),
        kw_variadic_convention: None,
        positional_only: requirement.positional_only,
        keyword_only: requirement.keyword_only,
        param_decls: requirement.param_decls.clone(),
        has_receiver: true,
        receiver_convention: requirement.receiver_convention,
        param_conventions: requirement.param_conventions.clone(),
        ret_ty: requirement.return_type.clone(),
        returns_reference: false,
        result_convention: mojito_checked::checked::ResultConvention::Direct,
        raises: false,
        error_ty: None,
        ref_params: Vec::new(),
        receiver_ty: None,
        receiver_ref: None,
        availability: Vec::new(),
        enclosing: None,
        region_binders: Vec::new(),
        inline: InlineLevel::default(),
        provenance: FunctionProvenance::Source,
    };
    declaration.ref_params = declaration.conventions_mask();
    declaration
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

/// The requirement `function` of trait `name` stands for, its signature
/// read as a method declaration carrying `extra`.
fn export_requirement(
    ctx: &Context,
    params: &ExportContext,
    name: &str,
    function: FnOp,
    extra: &FnDeclAttr,
) -> Result<TraitRequirement> {
    let op = function.get_operation();
    let signature = Signature::of(ctx, op)?;
    let (Some(source_name), Some(trait_fn)) = (function.source_name(ctx), function.extra(ctx))
    else {
        return input_err_noloc!(
            "trait `{name}`'s requirement `{}` carries its `sourceName` and `mojito.trait_fn`",
            signature.symbol
        );
    };
    let declaration = export_declaration(ctx, params, &signature, extra)?;
    let Ok(arity) = usize::try_from(trait_fn.arity) else {
        return input_err_noloc!("{} is beyond this host's usize", trait_fn.arity);
    };
    Ok(TraitRequirement {
        name: source_name,
        arity,
        dispatch: declaration.lowered_name,
        param_names: declaration.param_names,
        param_types: declaration.param_types,
        defaults: declaration.defaults,
        param_conventions: declaration.param_conventions,
        variadic_index: declaration.variadic_index,
        required: declaration.required,
        positional_only: declaration.positional_only,
        keyword_only: declaration.keyword_only,
        variadic: declaration.variadic,
        kw_variadic: declaration.kw_variadic,
        variadic_convention: declaration.variadic_convention,
        receiver_convention: declaration.receiver_convention,
        param_decls: declaration.param_decls,
        return_type: declaration.ret_ty,
    })
}

/// The inputs of the `builtin.function` `ty`.
fn function_inputs(ctx: &Context, ty: TypeHandle) -> Vec<TypeHandle> {
    dyn_cast::<FunctionType>(ctx, ty).map_or_else(Vec::new, |ty| ty.arg_types())
}

#[cfg(test)]
mod tests;
