//! Function types, parameter lists, and what each declares: the way back of
//! `import_func` and `import_generator`.

use mojito_ast::ast::ArgConvention;
use mojito_common::token::SourceSpan;
use mojito_dialect::kgen::func::{FnMetadata, PayloadConvention};
use mojito_dialect::kgen::pog::{
    CallableDefaultKey, CallableDefaultPayload, ConstraintKey, ConstraintOwner, ConstraintPayload,
    DeclExtra, OptionalBinder, OptionalNumber, OptionalType, PassingKind, PayloadOperand,
    PogDefault, PogMetadata, VariadicKind,
};
use mojito_dialect::kgen::types::{FuncType, GeneratorType};
use mojito_dialect::lit::signature::{
    PayloadEnvironment, PayloadRefArg, PayloadSigMutability, SigKey, SigPayload,
};
use mojito_dialect::lit::types::{OriginSetType, OriginType, TraitType};
use mojito_dialect::types::{dyn_cast, isa};
use mojito_types::ct::FuncSymbolRef;
use mojito_types::origin::{
    CallableEnvironment, CaptureAccess, CaptureOrigin, CaptureOriginSet, Mutability, OriginParamId,
    RefSig, SigMutability, SigOrigin,
};
use mojito_types::param_expr::ParamId;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    CallableDefault, ConstraintOperand, FuncTy, GeneratorTy, GenericConstraint, LitOriginMut,
    OriginMutability, ParamDecl,
};
use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use super::Seam;
use super::origins::slot;

impl Seam<'_> {
    /// A function type, whose collectors and error the dialects hold as
    /// arguments of their own passing kinds.
    pub(super) fn func(&self, func: &FuncType) -> Result<FuncTy> {
        let (inputs, results) = match dyn_cast::<FunctionType>(self.ctx, func.values) {
            Some(values) => (values.arg_types(), values.res_types()),
            None => return input_err_noloc!("a `!kgen.func`'s values are a `builtin.function`"),
        };
        let [ret] = results.as_slice() else {
            return input_err_noloc!("a function's type has one result");
        };
        let FnMetadata {
            conventions,
            effects,
            origins,
        } = &func.metadata;
        let mut out = FuncTy {
            environment: self.environment(&origins.environment)?,
            params: Vec::new(),
            names: Vec::new(),
            ret: self.exported(*ret)?,
            required: Vec::new(),
            variadic: None,
            variadic_convention: None,
            kw_variadic: None,
            positional_only: None,
            keyword_only: None,
            raises: effects.throws,
            error: None,
            conventions: Vec::new(),
            ref_params: (origins.ref_args.iter())
                .map(|contract| self.contract(contract))
                .collect::<Result<_>>()?,
            ref_return: self.contract(&origins.ref_result)?.map(Box::new),
            defaults: None,
        };
        for ((ty, pog), convention) in inputs.iter().zip(&func.args.pogs).zip(conventions) {
            let ty = self.exported(*ty)?;
            match pog.variadic {
                VariadicKind::NotVararg if pog.passing == PassingKind::Implicit => {
                    out.error = Some(ty);
                    continue;
                }
                VariadicKind::PosVararg | VariadicKind::PackVararg => {
                    out.variadic = Some(ty);
                    out.variadic_convention = spelled(*convention)?;
                    continue;
                }
                VariadicKind::KwVararg => {
                    out.kw_variadic = Some(ty);
                    continue;
                }
                VariadicKind::NotVararg => {}
            }
            let index = out.params.len();
            match pog.passing {
                PassingKind::Pos => out.positional_only = Some(index + 1),
                PassingKind::Kw => {
                    out.keyword_only.get_or_insert(index);
                }
                _ => {}
            }
            if let PogDefault::Declared { symbol, arguments } = &pog.default
                && out.defaults.is_none()
            {
                out.defaults = Some(Box::new(FuncSymbolRef {
                    symbol: SymbolRef::new(symbol.as_str()),
                    arguments: self.exported_arguments(arguments)?,
                }));
            }
            out.required.push(pog.default == PogDefault::Absent);
            out.params.push(ty);
            out.names.push(pog.name.clone());
            out.conventions.push(spelled(*convention)?);
        }
        Ok(out)
    }

    /// A generator, over a function type for a generic function's.
    pub(super) fn generator(&self, generator: &GeneratorType) -> Result<GeneratorTy> {
        let mut constraints = vec![Vec::new(); generator.inputs.len()];
        for body in &generator.params.body_constraints {
            let ConstraintOwner::Decl(at) = &body.decl else {
                return input_err_noloc!(
                    "a function's own `where` clauses are its declaration's, not its parameters'"
                );
            };
            constraints[slot(*at)?].push(self.constraint(body.constraint)?);
        }
        let params = (generator.inputs.iter())
            .zip(&generator.params.pogs)
            .zip(&generator.decls)
            .zip(constraints)
            .map(|(((input, pog), extra), constraints)| {
                self.declaration(*input, pog, extra, constraints)
            })
            .collect::<Result<_>>()?;
        Ok(GeneratorTy {
            params,
            body: self.exported(generator.body)?,
        })
    }

    fn environment(&self, environment: &PayloadEnvironment) -> Result<CallableEnvironment> {
        Ok(match environment {
            PayloadEnvironment::Default => CallableEnvironment::Default,
            PayloadEnvironment::Thin => CallableEnvironment::Thin,
            PayloadEnvironment::Capturing(captures) => {
                let captures = captures.iter().map(|capture| {
                    Ok(CaptureOrigin {
                        origin: self.exported_origin(capture.origin)?,
                        access: if capture.write {
                            CaptureAccess::Write
                        } else {
                            CaptureAccess::Read
                        },
                    })
                });
                CallableEnvironment::Capturing(CaptureOriginSet(captures.collect::<Result<_>>()?))
            }
        })
    }

    fn contract(&self, contract: &PayloadRefArg) -> Result<Option<RefSig>> {
        let PayloadRefArg::Ref(sig) = contract else {
            return Ok(None);
        };
        Ok(Some(RefSig {
            origin: self.sig(sig.origin)?,
            mutability: match sig.mutability {
                PayloadSigMutability::Immutable => SigMutability::Immutable,
                PayloadSigMutability::Mutable => SigMutability::Mutable,
                PayloadSigMutability::BoolParam(at) => SigMutability::BoolParam(slot(at)?),
                PayloadSigMutability::Infer => SigMutability::Infer,
            },
            address_space: self.exported_space(&sig.address_space)?,
        }))
    }

    fn declaration(
        &self,
        input: TypeHandle,
        pog: &PogMetadata,
        extra: &DeclExtra,
        constraints: Vec<GenericConstraint>,
    ) -> Result<ParamDecl> {
        let name = pog.name.clone();
        let (infer_only, keyword_only) = match pog.passing {
            PassingKind::Inferred => (true, false),
            PassingKind::Kw => (false, true),
            PassingKind::PosOrKw => (false, false),
            passing => {
                return input_err_noloc!("parameter `{name}` cannot be passed `{passing:?}`");
            }
        };
        let id = |owner: &str, at: u64| slot(at).map(|at| ParamId::new(owner, at));
        let refused = || {
            input_err_noloc!(
                "parameter `{}`'s input type, pog, and declaration disagree on its kind",
                pog.name
            )
        };
        Ok(match extra {
            DeclExtra::Type {
                owner,
                slot,
                trait_param,
                callable_bound,
            } => {
                let Some(bounds) = dyn_cast::<TraitType>(self.ctx, input) else {
                    return refused();
                };
                let default = match &pog.default {
                    PogDefault::Absent => None,
                    PogDefault::Type(ty) => Some(self.exported(*ty)?),
                    _ => return refused(),
                };
                ParamDecl::Type {
                    id: id(owner, *slot)?,
                    name,
                    bounds: bounds.0.clone(),
                    trait_param: match trait_param {
                        OptionalBinder::Absent => None,
                        OptionalBinder::Some(binder) => Some(binder.reference()?),
                    },
                    callable_bound: match callable_bound {
                        OptionalType::Absent => None,
                        OptionalType::Some(bound) => Some(self.exported(*bound)?),
                    },
                    default,
                    infer_only,
                    keyword_only,
                    variadic: match pog.variadic {
                        VariadicKind::NotVararg => false,
                        VariadicKind::PackVararg => true,
                        _ => return refused(),
                    },
                    constraints,
                }
            }
            DeclExtra::Value { owner, slot } => {
                let (default, callable_default) = match &pog.default {
                    PogDefault::Absent => (None, None),
                    PogDefault::Value(key) => (Some(self.exported_param(*key)?), None),
                    PogDefault::Callable(key) => (None, Some(self.callable_default(*key)?)),
                    _ => return refused(),
                };
                ParamDecl::Value {
                    id: id(owner, *slot)?,
                    name,
                    ty: self.exported(input)?,
                    default,
                    callable_default,
                    infer_only,
                    keyword_only,
                    variadic: match pog.variadic {
                        VariadicKind::NotVararg => false,
                        VariadicKind::PosVararg => true,
                        _ => return refused(),
                    },
                    constraints,
                }
            }
            DeclExtra::Origin {
                owner,
                slot,
                origin,
                lit,
                mlir_origin,
            } => {
                if pog.default != PogDefault::Absent
                    || pog.variadic != VariadicKind::NotVararg
                    || !constraints.is_empty()
                {
                    return refused();
                }
                let mutability = if isa::<OriginSetType>(self.ctx, input) {
                    OriginMutability::Set
                } else if isa::<OriginType>(self.ctx, input) {
                    match self.origin_type(input)? {
                        LitOriginMut::Known(mutable) => OriginMutability::Fixed(mutable),
                        LitOriginMut::Expr(read) => match Mutability::of_mut_argument(&read) {
                            Some(Mutability::Param(binder))
                                if Mutability::Param(binder.clone()).mut_argument() == read =>
                            {
                                OriginMutability::Binder(*binder)
                            }
                            _ => {
                                return input_err_noloc!(
                                    "origin parameter `{name}`'s type `!lit.origin<{read}>` reads no `Bool` binder"
                                );
                            }
                        },
                    }
                } else {
                    return refused();
                };
                ParamDecl::Origin {
                    id: id(owner, *slot)?,
                    name,
                    origin: OriginParamId(*origin),
                    mutability,
                    infer_only,
                    keyword_only,
                    lit: *lit,
                    mlir_origin: match mlir_origin {
                        OptionalNumber::Absent => None,
                        OptionalNumber::Some(id) => Some(OriginParamId(*id)),
                    },
                }
            }
        })
    }

    fn constraint(&self, key: ConstraintKey) -> Result<GenericConstraint> {
        let operand = |operand: &PayloadOperand| self.operand(operand);
        let child = |key: ConstraintKey| self.constraint(key).map(Box::new);
        Ok(match key.get(self.ctx).clone() {
            ConstraintPayload::WithMessage { condition, message } => {
                GenericConstraint::WithMessage(child(condition)?, message)
            }
            ConstraintPayload::Located {
                clause,
                file,
                start,
                end,
            } => GenericConstraint::Located(
                child(clause)?,
                SourceSpan {
                    source: (!file.is_empty()).then_some(file),
                    span: (slot(start)?, slot(end)?),
                    syntax: None,
                },
            ),
            ConstraintPayload::Conforms {
                operand: subject,
                trait_name,
            } => GenericConstraint::Conforms {
                operand: operand(&subject)?,
                trait_name,
            },
            ConstraintPayload::PackPredicate {
                operand: subject,
                predicate,
                all,
            } => GenericConstraint::PackPredicate {
                operand: operand(&subject)?,
                predicate: Self::pack_predicate(&predicate),
                all,
            },
            ConstraintPayload::PackContains {
                operand: subject,
                element,
            } => GenericConstraint::PackContains {
                operand: operand(&subject)?,
                element: operand(&element)?,
            },
            ConstraintPayload::Trivial {
                lifecycle,
                operand: subject,
            } => GenericConstraint::Trivial(lifecycle.lifecycle(), operand(&subject)?),
            ConstraintPayload::Eq(left, right) => {
                GenericConstraint::Eq(operand(&left)?, operand(&right)?)
            }
            ConstraintPayload::Ne(left, right) => {
                GenericConstraint::Ne(operand(&left)?, operand(&right)?)
            }
            ConstraintPayload::Lt(left, right) => {
                GenericConstraint::Lt(operand(&left)?, operand(&right)?)
            }
            ConstraintPayload::Le(left, right) => {
                GenericConstraint::Le(operand(&left)?, operand(&right)?)
            }
            ConstraintPayload::Gt(left, right) => {
                GenericConstraint::Gt(operand(&left)?, operand(&right)?)
            }
            ConstraintPayload::Ge(left, right) => {
                GenericConstraint::Ge(operand(&left)?, operand(&right)?)
            }
            ConstraintPayload::And(left, right) => {
                GenericConstraint::And(child(left)?, child(right)?)
            }
            ConstraintPayload::Or(left, right) => {
                GenericConstraint::Or(child(left)?, child(right)?)
            }
            ConstraintPayload::Not(inner) => GenericConstraint::Not(child(inner)?),
            ConstraintPayload::Bool(value) => GenericConstraint::Bool(value),
        })
    }

    fn callable_default(&self, key: CallableDefaultKey) -> Result<CallableDefault> {
        Ok(match key.get(self.ctx).clone() {
            CallableDefaultPayload::Symbol { symbol, arguments } => {
                CallableDefault::Symbol(FuncSymbolRef {
                    symbol: SymbolRef::new(symbol.as_str()),
                    arguments: self.exported_arguments(&arguments)?,
                })
            }
            CallableDefaultPayload::Parameter(binder) => {
                CallableDefault::Parameter(binder.reference()?)
            }
            CallableDefaultPayload::If {
                condition,
                then_value,
                else_value,
            } => CallableDefault::If {
                condition: self.exported_param(condition)?,
                then_value: Box::new(self.callable_default(then_value)?),
                else_value: Box::new(self.callable_default(else_value)?),
            },
        })
    }

    fn operand(&self, operand: &PayloadOperand) -> Result<ConstraintOperand> {
        let inner = |operands: &[PayloadOperand]| match operands {
            [inner] => self.operand(inner).map(Box::new),
            _ => input_err_noloc!("a nested constraint operand holds one operand"),
        };
        Ok(match operand {
            PayloadOperand::Param(binder) => ConstraintOperand::Param(binder.reference()?),
            PayloadOperand::Value(value) => ConstraintOperand::Value(self.value(value)?),
            PayloadOperand::Type(ty) => ConstraintOperand::Type(self.exported(*ty)?),
            PayloadOperand::PackLength(operands) => ConstraintOperand::PackLength(inner(operands)?),
            PayloadOperand::Values(operands) => ConstraintOperand::Values(inner(operands)?),
            PayloadOperand::Expr(key) => ConstraintOperand::Expr(self.exported_param(*key)?),
        })
    }

    fn sig(&self, key: SigKey) -> Result<SigOrigin> {
        Ok(match key.get(self.ctx).clone() {
            SigPayload::SelfArg => SigOrigin::Self_,
            SigPayload::ArgSlot(index) => SigOrigin::Param(slot(index)?),
            SigPayload::Bound(origin) => SigOrigin::Bound(self.exported_origin(origin)?),
            SigPayload::Static => SigOrigin::Static,
            SigPayload::Untracked(mutable) => SigOrigin::Untracked { mutable },
            SigPayload::Any(mutable) => SigOrigin::UnsafeAny { mutable },
            SigPayload::Projected { base, path } => SigOrigin::Projected(
                Box::new(self.sig(base)?),
                path.iter()
                    .map(|segment| self.segment(segment))
                    .collect::<Result<_>>()?,
            ),
            SigPayload::Union(members) => SigOrigin::Union(
                members
                    .iter()
                    .map(|member| self.sig(*member))
                    .collect::<Result<_>>()?,
            ),
            SigPayload::Infer => SigOrigin::Infer,
        })
    }
}

/// The convention an argument spells.
fn spelled(convention: PayloadConvention) -> Result<Option<ArgConvention>> {
    Ok(Some(match convention {
        PayloadConvention::Unspelled => return Ok(None),
        PayloadConvention::Imm => ArgConvention::Imm,
        PayloadConvention::Mut => ArgConvention::Mut,
        PayloadConvention::Ref => ArgConvention::Ref,
        PayloadConvention::OwnedInMem => ArgConvention::Var,
        PayloadConvention::DeinitMem => ArgConvention::Deinit,
        PayloadConvention::ByrefResult => ArgConvention::Out,
        PayloadConvention::ByrefError => {
            return input_err_noloc!("`byref_error` is the implicit error argument's alone");
        }
    }))
}
