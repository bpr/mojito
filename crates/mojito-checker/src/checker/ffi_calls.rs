//! Typing of the `external_call` builtin over the closed libc callee table
//! (`mojito_dialect::ffi`): upstream's spelling
//! `external_call[callee, return_type, num_fixed_args=](*args)` for the
//! allowlisted callees only.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::ParamArg;
use mojito_checked::checked::MlirOpKind;
use mojito_dialect::ffi;
use mojito_dialect::pop::call::{accepts_arg, accepts_ret};

impl Checker<'_> {
    /// Type `external_call["callee", ReturnType, num_fixed_args=n](args...)`.
    /// The callee must be a string literal naming an allowlisted libc
    /// function; the declared return type and every argument are checked
    /// against the callee's C prototype, so the backends never see a shape
    /// the table does not describe. The call never raises.
    ///
    /// The call is the op `pop.external_call` upstream's `external_call`
    /// body emits, over the call's arguments: the check records it as the
    /// decided op [`MlirOpKind::ExternalCall`] naming the callee, and the
    /// declared return type is the op's result type.
    pub(super) fn infer_external_call(
        &self,
        span: &SourceSpan,
        param_args: &[ParamArg],
        args: &[Expr],
    ) -> Result<AstType, TypeError> {
        let callee_name = match param_args.first() {
            Some(ParamArg::Value(Expr {
                kind: ExprKind::Str(text),
                ..
            })) => text.clone(),
            _ => {
                return Err(TypeError::BadCall {
                    func: "external_call".to_string(),
                    reason: "the callee must be a string literal parameter argument".to_string(),
                });
            }
        };
        let Some(row) = ffi::callee(&callee_name) else {
            return Err(TypeError::BadCall {
                func: "external_call".to_string(),
                reason: format!(
                    "callee '{callee_name}' is not in Mojito's libc allowlist ({})",
                    ffi::callee_names()
                ),
            });
        };
        let Some(return_arg) = param_args.get(1) else {
            return Err(TypeError::BadCall {
                func: "external_call".to_string(),
                reason: "expected the return type as the second parameter argument".to_string(),
            });
        };
        let ret = self.type_param_argument(return_arg, "external_call")?;
        if !accepts_ret(self.ctx, row.ret, ret.0) {
            return Err(TypeError::TypeMismatch {
                expected: row.ret.describe(),
                found: self.spelled_type(ret),
                context: format!("return type of external_call[\"{callee_name}\"]"),
            });
        }
        for extra in param_args.iter().skip(2) {
            let fixed = match extra {
                ParamArg::Named { name, value } if name == "num_fixed_args" => match &**value {
                    ParamArg::Value(Expr {
                        kind: ExprKind::Int(literal),
                        ..
                    }) => literal.wrapping_signed(64),
                    _ => None,
                },
                _ => {
                    return Err(TypeError::BadCall {
                        func: "external_call".to_string(),
                        reason:
                            "only 'num_fixed_args=<count>' may follow the return type parameter"
                                .to_string(),
                    });
                }
            };
            if fixed != Some(row.params.len() as i64) {
                return Err(TypeError::BadCall {
                    func: "external_call".to_string(),
                    reason: format!(
                        "'{callee_name}' takes {} fixed argument(s) before its variadic tail",
                        row.params.len()
                    ),
                });
            }
        }
        let (min, max) = row.arity();
        if args.len() < min || args.len() > max {
            return Err(TypeError::ArityMismatch {
                name: format!("external_call[\"{callee_name}\"]"),
                expected: if args.len() < min { min } else { max },
                got: args.len(),
            });
        }
        for (index, arg) in args.iter().enumerate() {
            let kind = row.param(index).expect("arity checked above");
            let ty = self.infer(arg)?;
            if kind.is_integer() {
                let runtime_ty = ty.default_literal(self.ctx);
                if !runtime_ty.is_equal_canon(self.ctx, ty) {
                    self.record_literal_materializations(arg, ty, runtime_ty)?;
                }
            }
            if !accepts_arg(self.ctx, kind, ty.0) {
                return Err(TypeError::TypeMismatch {
                    expected: kind.describe(),
                    found: ty.display(self.printer()).to_string(),
                    context: format!("argument {} to external_call[\"{callee_name}\"]", index + 1),
                });
            }
        }
        self.record_mlir_op(
            span.clone(),
            MlirOpKind::ExternalCall {
                symbol: callee_name,
            },
        );
        Ok(ret)
    }
}
