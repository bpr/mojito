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

use crate::kgen::module::KgenModule;
use crate::lit::type_decl_info::TypeDeclInfo;
use crate::types::ExportContext;

/// The analysis of a `builtin.module`, whose struct declarations it reads.
///
/// It also reads those of the package the module links, as the context has
/// loaded it ([`KgenModule`]): a generator's module
/// declares none of its package's structs. The default is an analysis of a
/// module declaring nothing.
#[derive(Default)]
pub struct TrivialTypes {
    info: TypeDeclInfo,
    params: ExportContext,
}

impl TrivialTypes {
    /// The answers for `module`, read outside its analysis.
    ///
    /// # Errors
    ///
    /// As [`KgenModule::of`].
    pub fn of_module(ctx: &Context, module: ModuleOp) -> Result<Self> {
        Ok(Self {
            info: TypeDeclInfo::of(ctx, module)?,
            ..Self::default()
        })
    }

    /// The structs the module's symbols name.
    pub fn module(&self) -> &KgenModule {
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

    /// The lifecycle member `member` of the struct `ty` names
    /// ([`TypeDeclInfo::struct_member`]).
    pub fn struct_member(&self, ctx: &Context, ty: TypeHandle, member: &str) -> Option<String> {
        self.info.struct_member(ctx, ty, member)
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
        Self::of_module(ctx, module)
    }
}
