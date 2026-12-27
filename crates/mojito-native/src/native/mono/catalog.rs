//! The module the elaboration reads its declarations in: the program's own,
//! then the package it links, whose record is an op of the program's context,
//! as upstream's elaborator looks a name up in one symbol table.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::declared_params::{DeclaredParam, DeclaredParams};
use mojito_dialect::kgen::module::{Callee, KgenModule};
use mojito_dialect::kgen::types::GeneratorType;
use mojito_dialect::lit::origin::OriginKey;
use mojito_dialect::lit::structs::StructDeclOp;
use mojito_dialect::lit::type_decl_info::TypeDeclInfo;
use std::cell::Ref;

/// The declarations an elaboration looks up by name, with what they say of a
/// type.
#[derive(Default)]
pub(super) struct StructCatalog {
    info: TypeDeclInfo,
}

impl StructCatalog {
    pub(super) fn new(symbols: &Rc<KgenModule>) -> Self {
        Self {
            info: TypeDeclInfo::new(Rc::clone(symbols)),
        }
    }

    /// The module that declares each name.
    pub(super) fn module(&self) -> &KgenModule {
        self.info.module()
    }

    /// The op declaring the struct `name`.
    pub(super) fn op(&self, name: &str) -> Option<StructDeclOp> {
        self.module().lookup_struct(name)
    }

    /// The generator whose inputs are the parameters of the struct `name`.
    pub(super) fn params<'c>(
        &self,
        ctx: &'c Context,
        name: &str,
    ) -> Option<Ref<'c, GeneratorType>> {
        dyn_cast::<GeneratorType>(ctx, self.op(name)?.params(ctx)?)
    }

    /// The function `name`; `None` for one nothing declares.
    ///
    /// # Errors
    ///
    /// As [`KgenModule::callee`].
    pub(super) fn callee(&self, ctx: &Context, name: &str) -> Result<Option<&Callee>, MonoError> {
        self.module()
            .callee(ctx, name)
            .map_err(|error| unread(ctx, &error))
    }

    /// What the source declarations say of a type.
    pub(super) const fn info(&self) -> &TypeDeclInfo {
        &self.info
    }

    /// Join to `index` each non-generic struct `ty` reaches, through its
    /// own structure and its structs' fields, that `index` lacks, each field
    /// exported with its expressions into `exports`.
    pub(super) fn fill_layout(
        &self,
        ctx: &Context,
        exports: &ExportContext,
        index: &RefCell<StructFieldIndex>,
        ty: &Ty,
    ) {
        let reached = mojito_ir::reached_struct_fields(ty, |name| {
            index.borrow().get(name).map(<[Ty]>::to_vec).or_else(|| {
                self.op(name)
                    .filter(|_| !self.takes_arguments(ctx, name))?
                    .fields(ctx)
                    .into_iter()
                    .map(|(_, ty)| export_type(ctx, exports, ty).ok())
                    .collect()
            })
        });
        let mut index = index.borrow_mut();
        for (name, fields) in reached {
            if index.get(&name).is_none() {
                index.insert(name, fields);
            }
        }
    }

    /// Join to `index` the struct instance `name` of the closed `fields`, unless
    /// a non-generic source struct already answers its name.
    ///
    /// A layout is computed over a [`Ty`] (R3561), so this exports each field
    /// with its expressions into `exports`.
    ///
    /// # Errors
    ///
    /// A field that does not export.
    pub(super) fn index_layout(
        &self,
        ctx: &Context,
        exports: &ExportContext,
        index: &RefCell<StructFieldIndex>,
        (name, fields): (&str, &[TypeHandle]),
    ) -> mojito_dialect::pliron::result::Result<()> {
        let shadowed = self.op(name).is_some() && !self.takes_arguments(ctx, name);
        if !shadowed {
            let fields = fields
                .iter()
                .map(|field| export_type(ctx, exports, *field))
                .collect::<Result<_, _>>()?;
            index.borrow_mut().insert(name.to_string(), fields);
        }
        Ok(())
    }

    /// `arguments`, an instance of the struct `name`, with each origin's
    /// `mut=` argument closed: a known `Bool` stays, and any other slot is
    /// what `close` answers from the slot and the origin argument it
    /// governs (a member's `Self`, whose receiver bound the binder), or
    /// erased ([`PayloadValue::RemovedArg`]) where it answers nothing, as
    /// upstream's generator spells a parameter it does not bind. An
    /// elaborated instance is keyed on the closed slot and on no origin.
    /// `arguments` as they stand when they hold no such slot.
    pub(super) fn closed_mutability(
        &self,
        ctx: &Context,
        name: &str,
        arguments: &[PayloadTyArg],
        close: impl Fn(&PayloadTyArg, Option<OriginKey>) -> Option<PayloadTyArg>,
    ) -> Vec<PayloadTyArg> {
        let Some(generator) = self.params(ctx, name) else {
            return arguments.to_vec();
        };
        let params = DeclaredParams::new(ctx, &generator);
        if params.params().len() != arguments.len() {
            return arguments.to_vec();
        }
        let governed = |param: &DeclaredParam<'_>| match &arguments
            [params.governed_origin_position(ctx, param)?]
        {
            PayloadTyArg::Origin { origin, .. } => Some(*origin),
            _ => None,
        };
        let known = |key: &ParamKey| {
            matches!(
                ParamAttr(*key).value(ctx),
                Some(PayloadValue::Bool(_) | PayloadValue::RemovedArg)
            )
        };
        params
            .params()
            .iter()
            .zip(arguments)
            .map(|(param, argument)| match argument {
                PayloadTyArg::Val(key) if !known(key) && param.is_mutability => {
                    close(argument, governed(param)).unwrap_or_else(|| removed_argument(ctx))
                }
                _ => argument.clone(),
            })
            .collect()
    }

    /// Whether the struct `name` is a generic template, which substitution
    /// renames a concrete application of to its instance symbol.
    pub(super) fn is_generic(&self, ctx: &Context, name: &str) -> bool {
        self.params(ctx, name).is_some_and(|generator| {
            DeclaredParams::new(ctx, &generator)
                .instance_params()
                .next()
                .is_some()
        })
    }

    /// Whether the struct `name` declares a parameter an application gives an
    /// argument: one that is no origin and no origin's mutability.
    pub(super) fn takes_arguments(&self, ctx: &Context, name: &str) -> bool {
        self.params(ctx, name)
            .is_some_and(|generator| takes_arguments(ctx, &generator))
    }
}

/// Whether `generator` declares a parameter a call gives an argument
/// ([`DeclaredParams::arguments_params`]).
pub(super) fn takes_arguments(ctx: &Context, generator: &GeneratorType) -> bool {
    DeclaredParams::new(ctx, generator)
        .arguments_params()
        .next()
        .is_some()
}
