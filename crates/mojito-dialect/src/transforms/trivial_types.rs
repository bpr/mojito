//! Which types' values are SSA values upstream: those a copy of which is
//! the value itself.
//!
//! Upstream's parser loads a register-passable trivial value into an SSA value
//! and keeps any other in memory, so its passes merge, fold, and forward any
//! result they meet. A value of any type is an op's result here, so a pass
//! here asks whether a result's type is one of those
//! ([`TypeDeclInfo::copy_is_identity`]).

use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::operation::Operation;
use pliron::pass::{Analysis, AnalysisManager};
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_checked::declarations::Declarations;
use mojito_types::types::Ty;

use crate::export::export_type_declarations;
use crate::kgen::module::{KgenModule, linked_package};
use crate::kgen::param::domain::declared_struct;
use crate::lit::type_decl_info::TypeDeclInfo;
use crate::types::{ExportContext, export_type};

/// The analysis of a `builtin.module`, whose struct declarations it reads.
///
/// It also reads those of the package the module links, as the context has
/// loaded it ([`linked_package`], [`KgenModule`]): a generator's module
/// declares none of its package's structs. The default is an analysis of a
/// module declaring nothing.
#[derive(Default)]
pub struct TrivialTypes {
    declarations: Declarations,
    info: TypeDeclInfo,
    params: ExportContext,
}

impl TrivialTypes {
    /// The answers for `module`, whose declarations are `declarations`, read
    /// outside its analysis.
    ///
    /// # Errors
    ///
    /// As [`KgenModule::of`].
    pub fn of_module(ctx: &Context, module: ModuleOp, declarations: Declarations) -> Result<Self> {
        Ok(Self {
            declarations,
            info: TypeDeclInfo::of(ctx, module)?,
            ..Self::default()
        })
    }

    /// The module's struct and trait declarations.
    pub const fn declarations(&self) -> &Declarations {
        &self.declarations
    }

    /// The structs the module's symbols name.
    pub const fn module(&self) -> &KgenModule {
        self.info.module()
    }

    /// What the module's declarations say of a type.
    pub const fn type_decl_info(&self) -> &TypeDeclInfo {
        &self.info
    }

    /// What exporting the module's types and constants interns into.
    pub const fn params(&self) -> &ExportContext {
        &self.params
    }

    /// The [`Ty`] `ty` stands for.
    pub fn export(&self, ctx: &Context, ty: TypeHandle) -> Result<Ty> {
        export_type(ctx, &self.params, ty)
    }

    /// The lifecycle member `member` of the struct `ty` names, `None` for a
    /// struct without one or any other type.
    pub fn struct_member(&self, ctx: &Context, ty: TypeHandle, member: &str) -> Option<String> {
        let applied = declared_struct(ctx, ty)?;
        self.module()
            .lookup_struct(&applied.symbol)?
            .member(ctx, member)
    }

    /// Whether a copy of a value of `ty` is the value itself: a
    /// register-passable trivial value ([`TypeDeclInfo::copy_is_identity`]).
    pub fn copy_is_identity(&self, ctx: &Context, ty: TypeHandle) -> Result<bool> {
        self.info.copy_is_identity(ctx, ty)
    }
}

impl Analysis for TrivialTypes {
    fn name(&self) -> &'static str {
        "trivial-types"
    }

    fn compute(op: Ptr<Operation>, ctx: &Context, _analyses: &mut AnalysisManager) -> Result<Self> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "the trivial types are a `builtin.module`'s"
            );
        };
        let params = ExportContext::default();
        let declarations = Declarations {
            imported: linked_package(ctx, module, &|_| None)?,
            ..export_type_declarations(ctx, &params, module)?
        };
        Ok(Self {
            params,
            ..Self::of_module(ctx, module, declarations)?
        })
    }
}
