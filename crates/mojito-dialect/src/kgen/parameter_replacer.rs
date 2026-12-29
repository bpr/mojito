//! Replacement in a type or a parameter, upstream's `ParameterReplacer`
//! (`ParameterReplacer.h`).
//!
//! A [`ParameterReplacer`] answers for the parts it replaces, and
//! [`Replacing`] walks every other part of a type, a parameter, an origin, and
//! a compile-time value, rebuilding a changed one through its canonical
//! constructor. An unchanged part is the same handle, so a walk that replaces
//! nothing gives back the handle it was given.
//!
//! A generator type, and the element of a tabulation, is a parameter scope:
//! the walk is one deeper inside it, as upstream counts the depth of a
//! `#kgen.param.index.ref`. A generator type is a signature too, which the
//! depth of a function type's slots counts
//! (`mojito_types::param_expr::ParamId::signature_slot`), and its other
//! declarations hide the bindings of the binders they redeclare.
//!
//! `mojito_types::types::rewrite_ty` and
//! `mojito_types::param_expr::ParamContext::replace` are the check's copies,
//! and a change to one goes in both.

use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::{FunctionType, IntegerType};
use pliron::context::Context;
use pliron::printable::Printable;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;
use pliron::utils::table::HMap;

use mojito_ast::lang_items::LangItem;
use mojito_types::param_expr::domain::BoolDomain;
use mojito_types::param_expr::{ParamError, signature_depth, signature_owner};
use mojito_types::types::binds_pack_elementwise;

use super::func::FnMetadata;
use super::param::boolean::{bool_constant, truth};
use super::param::domain::{is_trait, value_type};
use super::param::list::{self, array_size};
use super::param::type_value::{self, resolve, type_shape};
use super::param::value::{
    PayloadCell, PayloadMemory, PayloadValue, PayloadValueField, constant, int_literal,
    spelled_value, type_of,
};
use super::param::{
    ParamAttr, ParamKey, ParamPayload, PayloadBinder, PayloadField, PayloadNode, PayloadPackQuery,
    PayloadSlot, generator, operator, order, proposition, struct_value,
};
use super::parameter_evaluation_context::Evaluation;
use super::pog::{
    CallableDefaultKey, CallableDefaultPayload, ConstraintKey, ConstraintPayload, DeclExtra,
    OptionalBinder, OptionalType, PayloadOperand, PogDefault, PogList, PogMetadata,
};
use super::types::{
    self as kgen, FuncType, GeneratorType, ParamListType, ParamType, ParamTypeBody, SimdDtypeSlot,
    SimdWidthSlot, TypeType,
};
use crate::lit::application::{address_space_slot, application, dtype_slot, width_slot};
use crate::lit::origin::{
    OriginKey, OriginPayload, PayloadIndex, PayloadSeg, PayloadTag, TypedOrigin, is_symbolic_cast,
    mut_cast, pointer_parts, projected, recast, reference_mutability, static_mutability, union,
    union_mutability,
};
use crate::lit::signature::{
    FnOriginMetadata, PayloadCapture, PayloadEnvironment, PayloadRefArg, PayloadRefSig, SigKey,
    SigPayload,
};
use crate::lit::types::{self as lit, MetaType, OriginMutSlot, OriginType, StructType, TraitType};
use crate::mojito::{
    ComptimeListType, MetaListType, MetaTupleType, RuntimePackType, VariadicPackType,
};
use crate::pop::types::{ArraySizeSlot, ArrayType};
use crate::types::{PayloadAddressSpace, PayloadTyArg, dyn_cast, is_dataless, isa};

/// What a replacer answers for one part: its replacement, or `None` to have
/// the walk replace the part's own parts.
pub type Replaced<T> = Result<Option<T>, ParamError>;

/// What a replacement replaces.
///
/// Each method is asked of a part before its own parts are walked, and may
/// walk parts itself through `walk`, whose [`Replacing::depth`] is the number
/// of parameter scopes around the part.
pub trait ParameterReplacer {
    fn try_replace_param(
        &self,
        _walk: &mut Replacing<'_, Self>,
        _key: ParamKey,
    ) -> Replaced<ParamKey> {
        Ok(None)
    }

    fn try_replace_type(
        &self,
        _walk: &mut Replacing<'_, Self>,
        _ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        Ok(None)
    }

    fn try_replace_origin(
        &self,
        _walk: &mut Replacing<'_, Self>,
        _origin: OriginKey,
    ) -> Replaced<OriginKey> {
        Ok(None)
    }

    fn try_replace_value(
        &self,
        _walk: &mut Replacing<'_, Self>,
        _value: &PayloadValue,
    ) -> Replaced<PayloadValue> {
        Ok(None)
    }

    /// The replacement of a reference to the function `symbol` at
    /// `arguments`, a constant's, a callable default's, or the one a function
    /// type's defaults are declared by.
    fn try_replace_symbol(
        &self,
        _walk: &mut Replacing<'_, Self>,
        _symbol: &str,
        _arguments: &[PayloadTyArg],
    ) -> Replaced<(String, Vec<PayloadTyArg>)> {
        Ok(None)
    }

    /// The replacement of the binder a constraint or a callable default
    /// names, which has no type there.
    fn try_replace_binder(
        &self,
        _walk: &mut Replacing<'_, Self>,
        _binder: &PayloadBinder,
    ) -> Replaced<ParamKey> {
        Ok(None)
    }

    /// The context a fold that binds a generator's parameters or a
    /// tabulation's index evaluates in, upstream's `getEvaluationContext`.
    fn evaluation_context(&self) -> Evaluation<'_> {
        None
    }

    /// Whether a declaration of `binder` hides a binding from the signature
    /// that declares it.
    fn binds(&self, _binder: &ScopedBinder) -> bool {
        false
    }
}

/// A binder a signature declares, by identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScopedBinder {
    Param { owner: String, slot: u64 },
    Origin(u32),
}

/// One replacement under way: the replacer, the scopes the walk is in, and
/// what it has replaced.
pub struct Replacing<'a, R: ?Sized> {
    ctx: &'a Context,
    replacer: &'a R,
    depth: u32,
    signatures: u32,
    hidden: Vec<ScopedBinder>,
    memo: Memo,
}

impl<'a, R: ParameterReplacer + ?Sized> Replacing<'a, R> {
    pub fn new(ctx: &'a Context, replacer: &'a R) -> Self {
        Self {
            ctx,
            replacer,
            depth: 0,
            signatures: 0,
            hidden: Vec::new(),
            memo: Memo::default(),
        }
    }

    pub const fn context(&self) -> &'a Context {
        self.ctx
    }

    /// The number of parameter scopes around the part being walked.
    pub const fn depth(&self) -> u32 {
        self.depth
    }

    /// The number of signatures among the scopes around the part.
    pub const fn signatures(&self) -> u32 {
        self.signatures
    }

    /// Whether a signature around the part redeclares the origin binder `id`.
    pub fn hides_origin(&self, id: u32) -> bool {
        self.hidden.contains(&ScopedBinder::Origin(id))
    }

    /// The binder the part names as `binder`, as it is named outside the
    /// walk: a signature's slot a depth nearer for each signature between.
    /// `None` for one a signature around the part declares.
    pub fn outside(&self, binder: &PayloadBinder) -> Option<PayloadBinder> {
        if let Some(depth) = signature_depth(&binder.owner) {
            return Some(PayloadBinder {
                owner: signature_owner(depth.checked_sub(self.signatures)?).into_owned(),
                ..binder.clone()
            });
        }
        let (owner, slot) = (binder.owner.clone(), binder.slot);
        (!self.hidden.contains(&ScopedBinder::Param { owner, slot })).then(|| binder.clone())
    }

    /// The parameter `key` with its parts replaced.
    pub fn param(&mut self, key: ParamKey) -> Result<ParamKey, ParamError> {
        let at = (key, self.depth, self.signatures);
        if let Some(done) = self.memo.params.get(&at) {
            return Ok(*done);
        }
        let replacer = self.replacer;
        let replaced = match replacer.try_replace_param(self, key)? {
            Some(replaced) => replaced,
            None => self.param_parts(key)?,
        };
        self.memo.params.insert(at, replaced);
        Ok(replaced)
    }

    /// The type `ty` with its parts replaced.
    pub fn ty(&mut self, ty: TypeHandle) -> Result<TypeHandle, ParamError> {
        let at = (ty, self.depth, self.signatures);
        if let Some(done) = self.memo.types.get(&at) {
            return Ok(*done);
        }
        let replacer = self.replacer;
        let replaced = match replacer.try_replace_type(self, ty)? {
            Some(replaced) => replaced,
            None => self.type_parts(ty)?,
        };
        self.memo.types.insert(at, replaced);
        Ok(replaced)
    }

    /// The origin `origin` with its parts replaced.
    ///
    /// A projection whose base became an origin naming no tracked storage is
    /// that origin, which has no region to project.
    pub fn origin(&mut self, origin: OriginKey) -> Result<OriginKey, ParamError> {
        let replacer = self.replacer;
        if let Some(replaced) = replacer.try_replace_origin(self, origin)? {
            return Ok(replaced);
        }
        let ctx = self.ctx;
        let (base, segment) = match origin.get(ctx) {
            OriginPayload::Binder(_)
            | OriginPayload::SelfRef
            | OriginPayload::Local(_)
            | OriginPayload::OriginOf(_)
            | OriginPayload::StaticRoot
            | OriginPayload::Untracked(_)
            | OriginPayload::Any(_)
            | OriginPayload::Unbound
            | OriginPayload::Implicit { .. } => return Ok(origin),
            OriginPayload::Union(members) => {
                let replaced = self.each(members, Self::origin)?;
                return Ok(if replaced == *members {
                    origin
                } else {
                    union(ctx, replaced)
                });
            }
            OriginPayload::MutCast { operand, ty } => {
                let (replaced, cast) = (self.origin(*operand)?, self.ty(*ty)?);
                if (replaced, cast) == (*operand, *ty) {
                    return Ok(origin);
                }
                let mutability = dyn_cast::<OriginType>(ctx, cast)
                    .map(|ty| ty.0.clone())
                    .ok_or_else(|| self.unlisted(cast))?;
                return Ok(mut_cast(ctx, replaced, mutability));
            }
            OriginPayload::Field { base, name } => (*base, PayloadSeg::Field(name.clone())),
            OriginPayload::Element { base, index } => (*base, PayloadSeg::Element(index.clone())),
            OriginPayload::Interior { base, tag } => (*base, PayloadSeg::Interior(tag.clone())),
            OriginPayload::Subtree(base) => (*base, PayloadSeg::Subtree),
            OriginPayload::AnyIndex(base) => (*base, PayloadSeg::AnyIndex),
        };
        let (replaced, step) = (self.origin(base)?, self.segment(&segment)?);
        Ok(if replaced == base && step == segment {
            origin
        } else {
            projected(ctx, replaced, &step).unwrap_or(replaced)
        })
    }

    /// The compile-time value `value` with its types, its symbols' arguments,
    /// and its generators replaced.
    pub fn value(&mut self, value: &PayloadValue) -> Result<PayloadValue, ParamError> {
        let replacer = self.replacer;
        if let Some(replaced) = replacer.try_replace_value(self, value)? {
            return Ok(replaced);
        }
        Ok(match value {
            PayloadValue::Tuple(values) => PayloadValue::Tuple(self.values(values)?),
            PayloadValue::List(values) => PayloadValue::List(self.values(values)?),
            PayloadValue::StoreToMem(values) => PayloadValue::StoreToMem(self.values(values)?),
            PayloadValue::Struct { name, fields } => PayloadValue::Struct {
                name: name.clone(),
                fields: self.each_of(fields, |walk, field| {
                    Ok(PayloadValueField {
                        name: field.name.clone(),
                        value: walk.value(&field.value)?,
                    })
                })?,
            },
            PayloadValue::Variant {
                alternatives,
                index,
                payload,
            } => PayloadValue::Variant {
                alternatives: self.each(alternatives, Self::ty)?,
                index: *index,
                payload: self.values(payload)?,
            },
            PayloadValue::Pointer {
                memory: PayloadMemory::Slots(cells),
                offset,
            } => PayloadValue::Pointer {
                memory: PayloadMemory::Slots(self.each_of(cells, |walk, cell| {
                    Ok(match cell {
                        PayloadCell::Written(value) => PayloadCell::Written(walk.value(value)?),
                        PayloadCell::Empty => PayloadCell::Empty,
                    })
                })?),
                offset: *offset,
            },
            PayloadValue::Type(ty) => PayloadValue::Type(self.ty(*ty)?),
            PayloadValue::PopArray { element, elements } => PayloadValue::PopArray {
                element: self.ty(*element)?,
                elements: self.values(elements)?,
            },
            PayloadValue::Generator { ty, body } => {
                let own =
                    generator::signature_of(self.ctx, *ty).ok_or_else(|| self.unlisted(*ty))?;
                let (signature, body) = self.within(&own.decls, |walk| {
                    Ok((walk.signature(&own)?, walk.param(*body)?))
                })?;
                PayloadValue::Generator {
                    ty: generator::declared_type(self.ctx, signature),
                    body,
                }
            }
            PayloadValue::FuncSymbol { symbol, arguments } => {
                let (symbol, arguments) = self.symbol(symbol, arguments)?;
                PayloadValue::FuncSymbol { symbol, arguments }
            }
            PayloadValue::Int(_)
            | PayloadValue::UInt(_)
            | PayloadValue::Index(_)
            | PayloadValue::Float(_)
            | PayloadValue::IntLiteral(_)
            | PayloadValue::FloatLiteral(_)
            | PayloadValue::Bool(_)
            | PayloadValue::None
            | PayloadValue::Str(_)
            | PayloadValue::Dtype(_)
            | PayloadValue::Simd { .. }
            | PayloadValue::Pointer { .. }
            | PayloadValue::Trait(_)
            | PayloadValue::KgenString(_)
            | PayloadValue::PopIntLiteral(_)
            | PayloadValue::PopFloatLiteral(_)
            | PayloadValue::MlirAttr(_)
            | PayloadValue::KgenTarget(_)
            | PayloadValue::RemovedArg => value.clone(),
        })
    }

    /// The parameter argument `argument` with its parts replaced. An argument
    /// holds a type as a value of `!kgen.type`.
    pub fn ty_arg(&mut self, argument: &PayloadTyArg) -> Result<PayloadTyArg, ParamError> {
        Ok(match argument {
            PayloadTyArg::Ty(ty) => PayloadTyArg::Ty(self.ty(*ty)?),
            PayloadTyArg::Val(key) => {
                let replaced = self.param(*key)?;
                let names_type = matches!(
                    replaced.get(self.ctx).node,
                    PayloadNode::TypeShape(_) | PayloadNode::Constant(PayloadValue::Type(_))
                );
                PayloadTyArg::Val(if replaced != *key && names_type {
                    ParamAttr(replaced)
                        .retyped(self.ctx, TypeType::get(self.ctx).into())
                        .0
                } else {
                    replaced
                })
            }
            PayloadTyArg::Origin { origin, kind } => PayloadTyArg::Origin {
                origin: self.origin(*origin)?,
                kind: *kind,
            },
        })
    }

    /// `ty`, the type of a parameter, with its parts replaced: `!kgen.type`
    /// for a type value whose trait became no trait.
    pub fn declared(&mut self, ty: TypeHandle) -> Result<TypeHandle, ParamError> {
        let ctx = self.ctx;
        if let Some(list) = dyn_cast::<ParamListType>(ctx, ty) {
            return Ok(ParamListType::get(ctx, self.declared(list.0)?).into());
        }
        if let Some(held) = dyn_cast::<MetaTupleType>(ctx, ty) {
            return Ok(MetaTupleType::get(ctx, self.each(&held.0, Self::declared)?).into());
        }
        if let Some(held) = dyn_cast::<MetaListType>(ctx, ty) {
            return Ok(MetaListType::get(ctx, self.each(&held.0, Self::declared)?).into());
        }
        let replaced = self.ty(ty)?;
        Ok(match is_trait(ctx, ty) {
            _ if replaced == ty => ty,
            true if is_trait(ctx, replaced) => replaced,
            true => TypeType::get(ctx).into(),
            false => value_type(ctx, replaced),
        })
    }

    /// `key`, a constant or a reference the replacer leaves in place, with its
    /// type replaced: one typed by the binders it was declared under is typed
    /// at their values.
    pub fn retyped(&mut self, key: ParamKey) -> Result<ParamKey, ParamError> {
        let ty = self.declared(key.get(self.ctx).ty)?;
        Ok(ParamAttr(key).retyped(self.ctx, ty).0)
    }

    /// The declarations and the body of `generator` with their parts replaced,
    /// its own parameters among them: a walk enters no scope for a signature it
    /// is given. A function type in place of a parameter the body was is what the
    /// generator yields ([`generator::body_of`]).
    pub fn signature(&mut self, generator: &GeneratorType) -> Result<GeneratorType, ParamError> {
        let mut inputs = Vec::with_capacity(generator.inputs.len());
        let mut decls = Vec::with_capacity(generator.decls.len());
        for (input, decl) in generator.inputs.iter().zip(&generator.decls) {
            let (input, decl) = self.declaration(*input, decl)?;
            inputs.push(input);
            decls.push(decl);
        }
        let body = self.ty(generator.body)?;
        let body = if isa::<FuncType>(self.ctx, generator.body) {
            body
        } else {
            generator::body_of(self.ctx, body)?
        };
        Ok(GeneratorType {
            inputs,
            body,
            params: self.pog_list(&generator.params)?,
            decls,
        })
    }

    /// The `where` constraint `constraint` with its operands replaced.
    pub fn constraint(&mut self, constraint: ConstraintKey) -> Result<ConstraintKey, ParamError> {
        let ctx = self.ctx;
        let node = match constraint.get(ctx) {
            ConstraintPayload::WithMessage { condition, message } => {
                ConstraintPayload::WithMessage {
                    condition: self.constraint(*condition)?,
                    message: message.clone(),
                }
            }
            ConstraintPayload::Located {
                clause,
                file,
                start,
                end,
            } => ConstraintPayload::Located {
                clause: self.constraint(*clause)?,
                file: file.clone(),
                start: *start,
                end: *end,
            },
            ConstraintPayload::Conforms {
                operand,
                trait_name,
            } => ConstraintPayload::Conforms {
                operand: self.operand(operand)?,
                trait_name: trait_name.clone(),
            },
            ConstraintPayload::PackPredicate {
                operand,
                predicate,
                all,
            } => ConstraintPayload::PackPredicate {
                operand: self.operand(operand)?,
                predicate: predicate.clone(),
                all: *all,
            },
            ConstraintPayload::PackContains { operand, element } => {
                ConstraintPayload::PackContains {
                    operand: self.operand(operand)?,
                    element: self.operand(element)?,
                }
            }
            ConstraintPayload::Trivial { lifecycle, operand } => ConstraintPayload::Trivial {
                lifecycle: *lifecycle,
                operand: self.operand(operand)?,
            },
            ConstraintPayload::Eq(left, right) => {
                ConstraintPayload::Eq(self.operand(left)?, self.operand(right)?)
            }
            ConstraintPayload::Ne(left, right) => {
                ConstraintPayload::Ne(self.operand(left)?, self.operand(right)?)
            }
            ConstraintPayload::Lt(left, right) => {
                ConstraintPayload::Lt(self.operand(left)?, self.operand(right)?)
            }
            ConstraintPayload::Le(left, right) => {
                ConstraintPayload::Le(self.operand(left)?, self.operand(right)?)
            }
            ConstraintPayload::Gt(left, right) => {
                ConstraintPayload::Gt(self.operand(left)?, self.operand(right)?)
            }
            ConstraintPayload::Ge(left, right) => {
                ConstraintPayload::Ge(self.operand(left)?, self.operand(right)?)
            }
            ConstraintPayload::And(left, right) => {
                ConstraintPayload::And(self.constraint(*left)?, self.constraint(*right)?)
            }
            ConstraintPayload::Or(left, right) => {
                ConstraintPayload::Or(self.constraint(*left)?, self.constraint(*right)?)
            }
            ConstraintPayload::Not(inner) => ConstraintPayload::Not(self.constraint(*inner)?),
            ConstraintPayload::Bool(_) => return Ok(constraint),
        };
        Ok(Uniqued::new(ctx, node))
    }

    /// A type whose replacer answers nothing, rebuilt over its replaced parts.
    pub fn type_parts(&mut self, ty: TypeHandle) -> Result<TypeHandle, ParamError> {
        let ctx = self.ctx;
        if is_dataless(ctx, ty) || isa::<IntegerType>(ctx, ty) || isa::<TraitType>(ctx, ty) {
            return Ok(ty);
        }
        if let Some(held) = dyn_cast::<StructType>(ctx, ty) {
            return self.struct_type(ty, &held);
        }
        if let Some(held) = dyn_cast::<ParamType>(ctx, ty) {
            return self.param_type(ty, &held.0);
        }
        if let Some(held) = dyn_cast::<kgen::SimdType>(ctx, ty) {
            let width = match &held.width {
                SimdWidthSlot::Expr(key) => width_slot(ctx, self.param(*key)?)?,
                known @ SimdWidthSlot::Known(_) => known.clone(),
            };
            let dtype = match &held.dtype {
                SimdDtypeSlot::Expr(key) => dtype_slot(ctx, self.param(*key)?)?,
                known => known.clone(),
            };
            return Ok(kgen::SimdType::get(ctx, width, dtype).into());
        }
        if let Some(held) = dyn_cast::<kgen::PointerType>(ctx, ty) {
            let element = self.ty(held.element)?;
            let space = self.address_space(&held.address_space)?;
            return Ok(kgen::PointerType::get(ctx, element, space).into());
        }
        if let Some(held) = dyn_cast::<lit::RefType>(ctx, ty) {
            let referent = self.ty(held.referent)?;
            let origin = self.typed_origin(&held.origin)?;
            let space = self.address_space(&held.address_space)?;
            return Ok(lit::RefType::get(ctx, referent, origin, space).into());
        }
        if let Some(held) = dyn_cast::<lit::RefPackType>(ctx, ty) {
            let elements = self.elements(&held.elements)?;
            let origin = self.typed_origin(&held.origin)?;
            return Ok(lit::RefPackType::get(ctx, elements, origin).into());
        }
        if let Some(held) = dyn_cast::<ArrayType>(ctx, ty) {
            let size = match &held.size {
                ArraySizeSlot::Expr(key) => array_size(ctx, self.param(*key)?)?,
                known @ ArraySizeSlot::Known(_) => known.clone(),
            };
            return Ok(ArrayType::get(ctx, size, self.ty(held.element)?).into());
        }
        if let Some(held) = dyn_cast::<kgen::StructType>(ctx, ty) {
            return Ok(kgen::StructType::get(ctx, self.elements(&held.0)?).into());
        }
        if let Some(held) = dyn_cast::<kgen::VariantType>(ctx, ty) {
            return Ok(kgen::VariantType::get(ctx, self.elements(&held.0)?).into());
        }
        if let Some(held) = dyn_cast::<RuntimePackType>(ctx, ty) {
            return Ok(RuntimePackType::get(ctx, self.elements(&held.0)?).into());
        }
        if let Some(held) = dyn_cast::<VariadicPackType>(ctx, ty) {
            // A collector over a pack bound to its element types is the tuple
            // of the elements.
            let element = self.ty(held.0)?;
            return Ok(
                match dyn_cast::<RuntimePackType>(ctx, element)
                    .filter(|_| spreads_pack(ctx, held.0))
                {
                    Some(elements) => kgen::StructType::get(ctx, elements.0.clone()).into(),
                    None => VariadicPackType::get(ctx, element).into(),
                },
            );
        }
        if let Some(held) = dyn_cast::<ComptimeListType>(ctx, ty) {
            return Ok(ComptimeListType::get(ctx, self.ty(held.0)?).into());
        }
        if let Some(held) = dyn_cast::<ParamListType>(ctx, ty) {
            return Ok(ParamListType::get(ctx, self.ty(held.0)?).into());
        }
        if let Some(held) = dyn_cast::<MetaType>(ctx, ty) {
            return Ok(MetaType::get(ctx, self.ty(held.0)?).into());
        }
        if let Some(held) = dyn_cast::<OriginType>(ctx, ty) {
            return match &held.0 {
                OriginMutSlot::Known(_) => Ok(ty),
                OriginMutSlot::Expr(key) => {
                    let replaced = self.param(*key)?;
                    let slot = truth(ctx, replaced)
                        .map_or(OriginMutSlot::Expr(replaced), OriginMutSlot::Known);
                    Ok(OriginType::get(ctx, slot).into())
                }
            };
        }
        if let Some(held) = dyn_cast::<FuncType>(ctx, ty) {
            return self.func_type(&held);
        }
        if let Some(held) = dyn_cast::<GeneratorType>(ctx, ty) {
            return self.generator_type(ty, &held);
        }
        if [isa::<MetaTupleType>(ctx, ty), isa::<MetaListType>(ctx, ty)].contains(&true) {
            return self.declared(ty);
        }
        Err(self.unlisted(ty))
    }

    /// The types `ty` stands for, when it spreads a pack or a list whose
    /// elements the replacement made known.
    pub fn spread(&mut self, ty: TypeHandle) -> Result<Option<Vec<TypeHandle>>, ParamError> {
        let ctx = self.ctx;
        if spreads_pack(ctx, ty) {
            let replaced = self.ty(ty)?;
            return Ok(dyn_cast::<RuntimePackType>(ctx, replaced).map(|pack| pack.0.clone()));
        }
        let list = match dyn_cast::<ParamType>(ctx, ty).as_deref() {
            Some(ParamType(ParamTypeBody::Expr(key)))
                if isa::<ParamListType>(ctx, key.get(ctx).ty) =>
            {
                *key
            }
            _ => return Ok(None),
        };
        let replaced = self.param(list)?;
        if replaced == list {
            return Ok(None);
        }
        Ok(
            list::elements(ctx, replaced, self.replacer.evaluation_context())?.map(|elements| {
                elements
                    .into_iter()
                    .map(|element| resolve(ctx, element))
                    .collect()
            }),
        )
    }

    /// A parameter whose replacer answers nothing, rebuilt over its replaced
    /// parts.
    pub(super) fn param_parts(&mut self, key: ParamKey) -> Result<ParamKey, ParamError> {
        let ctx = self.ctx;
        let payload = key.get(ctx);
        Ok(match &payload.node {
            PayloadNode::Constant(value) => self.constant(key, value)?,
            PayloadNode::DeclRef(_)
            | PayloadNode::IndexRef { .. }
            | PayloadNode::Unsolved
            | PayloadNode::Hole { .. } => self.retyped(key)?,
            PayloadNode::Origin(origin) => {
                let node = PayloadNode::Origin(self.origin(*origin)?);
                let ty = self.declared(payload.ty)?;
                Uniqued::new(ctx, ParamPayload { ty, node })
            }
            PayloadNode::Op { op, operands } => {
                let replaced = self.each(operands, Self::param)?;
                if replaced == *operands {
                    key
                } else if op.0.is_atom() {
                    operator::rebuild(ctx, op.0, &replaced)?
                } else {
                    operator::get(ctx, op.0, &replaced)?
                }
            }
            PayloadNode::Identical(left, right) => {
                let replaced = (self.param(*left)?, self.param(*right)?);
                if replaced == (*left, *right) {
                    key
                } else {
                    proposition::identical(ctx, replaced.0, replaced.1)
                }
            }
            PayloadNode::Conforms {
                subject,
                trait_name,
            } => proposition::conforms(ctx, self.param(*subject)?, trait_name)?,
            PayloadNode::Trivial { lifecycle, subject } => {
                proposition::trivial(ctx, *lifecycle, self.param(*subject)?)?
            }
            PayloadNode::TypeShape(shape) => {
                let (replaced, kind) = (self.ty(*shape)?, self.declared(payload.ty)?);
                if (replaced, kind) == (*shape, payload.ty) {
                    key
                } else {
                    type_shape(ctx, replaced, kind)
                }
            }
            PayloadNode::Select { elements, index } => {
                let replaced = self.each(elements, Self::ty)?;
                let (at, kind) = (self.param(*index)?, self.declared(payload.ty)?);
                if replaced == *elements && (at, kind) == (*index, payload.ty) {
                    key
                } else {
                    list::select(ctx, &replaced, at, kind)?
                }
            }
            PayloadNode::ListGet { list, index } => {
                let replaced = (self.param(*list)?, self.param(*index)?);
                let ty = self.declared(payload.ty)?;
                if replaced == (*list, *index) && ty == payload.ty {
                    key
                } else {
                    list::list_get(
                        ctx,
                        replaced.0,
                        replaced.1,
                        Some(ty),
                        self.replacer.evaluation_context(),
                    )?
                }
            }
            PayloadNode::Field { base, name } => {
                let (replaced, ty) = (self.param(*base)?, self.declared(payload.ty)?);
                if (replaced, ty) == (*base, payload.ty) {
                    key
                } else {
                    struct_value::field(ctx, replaced, name, ty)?
                }
            }
            PayloadNode::Reflect { subject, query } => {
                type_value::reflect(ctx, self.param(*subject)?, query.clone())
            }
            PayloadNode::TypeMember {
                subject,
                name,
                args,
            } => {
                let args = self.each(args, Self::param)?;
                let (subject, ty) = (self.param(*subject)?, self.declared(payload.ty)?);
                type_value::type_member(ctx, subject, name, args, ty)
            }
            PayloadNode::PackQuery { pack, query } => {
                let replaced = self.param(*pack)?;
                let asked = match query {
                    PayloadPackQuery::Contains(element) => {
                        PayloadPackQuery::Contains(self.param(*element)?)
                    }
                    PayloadPackQuery::IndexOf(element) => {
                        PayloadPackQuery::IndexOf(self.param(*element)?)
                    }
                    PayloadPackQuery::Length
                    | PayloadPackQuery::Conforms(_)
                    | PayloadPackQuery::Predicate { .. } => query.clone(),
                };
                if replaced == *pack && asked == *query {
                    key
                } else if asked == PayloadPackQuery::Length {
                    list::length(ctx, replaced)?
                } else {
                    list::pack_query(ctx, replaced, asked, self.replacer.evaluation_context())
                }
            }
            PayloadNode::Apply { function, args } => {
                let args = self.each(args, Self::param)?;
                let ty = self.declared(payload.ty)?;
                struct_value::apply(ctx, function, args, ty)
            }
            PayloadNode::ListTabulate { count, element } => {
                let replaced = (
                    self.param(*count)?,
                    self.deeper(|walk| walk.param(*element))?,
                );
                if replaced == (*count, *element) {
                    key
                } else {
                    list::tabulate(
                        ctx,
                        replaced.0,
                        replaced.1,
                        self.replacer.evaluation_context(),
                    )?
                }
            }
            PayloadNode::ListConcat { lists } => {
                let replaced = self.each(lists, Self::param)?;
                if replaced == *lists {
                    key
                } else {
                    list::concat(ctx, &replaced)?
                }
            }
            PayloadNode::ListLiteral { elements } => {
                let replaced = self.each(elements, Self::param)?;
                if replaced == *elements {
                    key
                } else {
                    list::value_list(ctx, replaced)?
                }
            }
            PayloadNode::BindParams { generator, args } => {
                let replaced = self.param(*generator)?;
                let bound = self.each_of(args, |walk, slot| {
                    Ok(match slot {
                        PayloadSlot::Bound(arg) => PayloadSlot::Bound(walk.param(*arg)?),
                        PayloadSlot::Unbound => PayloadSlot::Unbound,
                    })
                })?;
                if replaced == *generator && bound == *args {
                    key
                } else {
                    generator::bind_params(
                        ctx,
                        replaced,
                        &bound,
                        self.replacer.evaluation_context(),
                    )?
                }
            }
            PayloadNode::StructValue { fields, spelling } => {
                let replaced = self.each_of(fields, |walk, field| {
                    Ok(PayloadField {
                        name: field.name.clone(),
                        value: walk.param(field.value)?,
                    })
                })?;
                let spelled = self.param(*spelling)?;
                if replaced == *fields && spelled == *spelling {
                    key
                } else {
                    struct_value::struct_value(ctx, &replaced, spelled)
                }
            }
        })
    }

    /// The constant `key`, holding `value`, with the value and its type
    /// replaced. One typed by its value alone stays so.
    fn constant(&mut self, key: ParamKey, value: &PayloadValue) -> Result<ParamKey, ParamError> {
        let ctx = self.ctx;
        let replaced = self.value(value)?;
        if replaced == *value {
            return self.retyped(key);
        }
        let ty = key.get(ctx).ty;
        if let PayloadValue::Type(held) = replaced {
            return Ok(type_shape(ctx, held, self.declared(ty)?));
        }
        let own = type_of(ctx, value).is_ok_and(|own| order::same_type(ctx, own, ty));
        let ty = if own {
            type_of(ctx, &replaced).map_err(|error| unsupported(&error))?
        } else {
            self.declared(ty)?
        };
        Ok(constant(ctx, ty, replaced))
    }

    /// The struct type `ty`, `held`, over its replaced arguments. The argument
    /// that spreads a pack or a list now known becomes its elements: one by
    /// one for a struct that spells its pack so, beside which the pack's
    /// visible `TypeList` drops, and as the one list for any other.
    fn struct_type(&mut self, ty: TypeHandle, held: &StructType) -> Result<TypeHandle, ParamError> {
        let ctx = self.ctx;
        let mut spread = None;
        for (index, argument) in held.args.iter().enumerate() {
            if let PayloadTyArg::Ty(pack) = argument
                && let Some(elements) = self.spread(*pack)?
            {
                spread = Some((index, elements));
                break;
            }
        }
        let Some((position, elements)) = spread else {
            let mut args = self.ty_args(&held.args)?;
            if args == held.args {
                return Ok(ty);
            }
            if held.symbol == LangItem::Pointer.linked() {
                self.pointer_mutability(&held.args, &mut args);
            }
            return Ok(application(ctx, &held.symbol, args));
        };
        let elementwise = binds_pack_elementwise(&held.symbol);
        let mut elements = Some(if elementwise {
            elements.into_iter().map(PayloadTyArg::Ty).collect()
        } else {
            vec![PayloadTyArg::Val(list::type_list(ctx, &elements))]
        });
        let mut args: Vec<PayloadTyArg> = Vec::new();
        for (index, argument) in held.args.iter().enumerate() {
            if index == position {
                args.extend(elements.take().into_iter().flatten());
            } else if !(elementwise && is_pack_value(ctx, argument)) {
                args.push(self.ty_arg(argument)?);
            }
        }
        Ok(application(ctx, &held.symbol, args))
    }

    /// Give a pointer whose binder's origin was replaced the mutability the
    /// new origin alone decides: a known one, or a symbolic cast's own. One at
    /// a known mutability casts the origin to it ([`recast`]).
    fn pointer_mutability(&self, before: &[PayloadTyArg], args: &mut [PayloadTyArg]) {
        let ctx = self.ctx;
        let [
            _,
            _,
            PayloadTyArg::Origin {
                origin: replaced, ..
            },
            _,
        ] = before
        else {
            return;
        };
        let [
            PayloadTyArg::Val(mutability),
            _,
            PayloadTyArg::Origin { origin, .. },
            _,
        ] = args
        else {
            return;
        };
        if origin == replaced {
            return;
        }
        if let Some(known) = truth(ctx, *mutability) {
            *origin = recast(ctx, *origin, &OriginMutSlot::Known(known));
            return;
        }
        if let Some(mutable) = static_mutability(ctx, *origin) {
            *mutability = bool_constant(ctx, BoolDomain::Bool, mutable);
        } else if is_symbolic_cast(ctx, *origin)
            && let OriginPayload::MutCast { ty, .. } = origin.get(ctx)
            && let Some(cast) = dyn_cast::<OriginType>(ctx, *ty)
            && let OriginMutSlot::Expr(read) = cast.0
        {
            *mutability = read;
        }
    }

    /// The type `ty` a parameter denotes, `body`, with its parts replaced.
    fn param_type(
        &mut self,
        ty: TypeHandle,
        body: &ParamTypeBody,
    ) -> Result<TypeHandle, ParamError> {
        let ctx = self.ctx;
        let body = match body {
            ParamTypeBody::SelfType => return Ok(ty),
            ParamTypeBody::Binder {
                binder,
                bounds,
                callable_bound,
                trait_param,
            } => {
                let (bounds, trait_param) = self.trait_bound(bounds, trait_param.as_ref());
                ParamTypeBody::Binder {
                    binder: binder.clone(),
                    bounds,
                    callable_bound: callable_bound.map(|bound| self.ty(bound)).transpose()?,
                    trait_param,
                }
            }
            ParamTypeBody::Assoc { base, name, args } => ParamTypeBody::Assoc {
                base: self.ty(*base)?,
                name: name.clone(),
                args: self.ty_args(args)?,
            },
            ParamTypeBody::Expr(key) => {
                let replaced = self.param(*key)?;
                return Ok(if replaced == *key {
                    ty
                } else {
                    resolve(ctx, replaced)
                });
            }
        };
        Ok(ParamType::get(ctx, body).into())
    }

    /// The trait set `bounds` and the trait-valued binder `trait_param`
    /// bounding a type binder. A binder bound to a trait gives its traits as
    /// the bounds, and one bound to another binder that one.
    fn trait_bound(
        &mut self,
        bounds: &[String],
        trait_param: Option<&PayloadBinder>,
    ) -> (Vec<String>, Option<PayloadBinder>) {
        let Some(binder) = trait_param else {
            return (bounds.to_vec(), None);
        };
        let ctx = self.ctx;
        let ty = MetaType::get(ctx, TraitType::get(ctx, bounds.to_vec()).into()).into();
        let node = PayloadNode::DeclRef(binder.clone());
        let replaced = self.param(Uniqued::new(ctx, ParamPayload { ty, node }));
        match replaced.as_ref().map(|key| &key.get(ctx).node) {
            Ok(PayloadNode::Constant(PayloadValue::Trait(traits))) => (traits.clone(), None),
            Ok(PayloadNode::DeclRef(forwarded)) => (bounds.to_vec(), Some(forwarded.clone())),
            _ => (bounds.to_vec(), Some(binder.clone())),
        }
    }

    fn func_type(&mut self, func: &FuncType) -> Result<TypeHandle, ParamError> {
        let ctx = self.ctx;
        let (inputs, results) = dyn_cast::<FunctionType>(ctx, func.values)
            .map(|values| (values.arg_types(), values.res_types()))
            .ok_or_else(|| self.unlisted(func.values))?;
        let inputs = self.each(&inputs, Self::ty)?;
        let results = self.each(&results, Self::ty)?;
        let origins = &func.metadata.origins;
        let metadata = FnMetadata {
            conventions: func.metadata.conventions.clone(),
            effects: func.metadata.effects.clone(),
            origins: FnOriginMetadata {
                environment: self.environment(&origins.environment)?,
                ref_args: self.each_of(&origins.ref_args, Self::contract)?,
                ref_result: self.contract(&origins.ref_result)?,
            },
        };
        let args = self.pog_list(&func.args)?;
        let values = FunctionType::get(ctx, inputs, results).into();
        Ok(FuncType::get(ctx, values, metadata, args).into())
    }

    /// The generator type `ty`, `held`, over its replaced signature.
    fn generator_type(
        &mut self,
        ty: TypeHandle,
        held: &GeneratorType,
    ) -> Result<TypeHandle, ParamError> {
        let replaced = self.within(&held.decls, |walk| walk.signature(held))?;
        Ok(if replaced == *held {
            ty
        } else {
            generator::generator_type(self.ctx, replaced)
        })
    }

    /// One parameter declaration: its input type, and what the declaration
    /// keeps beside it.
    fn declaration(
        &mut self,
        input: TypeHandle,
        decl: &DeclExtra,
    ) -> Result<(TypeHandle, DeclExtra), ParamError> {
        let ctx = self.ctx;
        let DeclExtra::Type {
            owner,
            slot,
            trait_param,
            callable_bound,
        } = decl
        else {
            return Ok((self.ty(input)?, decl.clone()));
        };
        let bounds = dyn_cast::<TraitType>(ctx, input)
            .map(|traits| traits.0.clone())
            .ok_or_else(|| self.unlisted(input))?;
        let binder = match trait_param {
            OptionalBinder::Some(binder) => Some(binder),
            OptionalBinder::Absent => None,
        };
        let (bounds, trait_param) = self.trait_bound(&bounds, binder);
        let decl = DeclExtra::Type {
            owner: owner.clone(),
            slot: *slot,
            trait_param: trait_param.map_or(OptionalBinder::Absent, OptionalBinder::Some),
            callable_bound: match callable_bound {
                OptionalType::Some(bound) => OptionalType::Some(self.ty(*bound)?),
                OptionalType::Absent => OptionalType::Absent,
            },
        };
        Ok((TraitType::get(ctx, bounds).into(), decl))
    }

    /// An argument or parameter list: its defaults, and its constraints.
    fn pog_list(&mut self, list: &PogList) -> Result<PogList, ParamError> {
        let pogs = self.each_of(&list.pogs, |walk, pog| {
            Ok(PogMetadata {
                default: match &pog.default {
                    PogDefault::Value(key) => PogDefault::Value(walk.param(*key)?),
                    PogDefault::Type(ty) => PogDefault::Type(walk.ty(*ty)?),
                    PogDefault::Callable(key) => PogDefault::Callable(walk.callable_default(*key)?),
                    PogDefault::Declared { symbol, arguments } => {
                        let (symbol, arguments) = walk.symbol(symbol, arguments)?;
                        PogDefault::Declared { symbol, arguments }
                    }
                    // An argument's default is its own function's, which
                    // names none of the signature's parameters.
                    known @ (PogDefault::Absent | PogDefault::Elided | PogDefault::Argument(_)) => {
                        known.clone()
                    }
                },
                ..pog.clone()
            })
        })?;
        let body_constraints = self.each_of(&list.body_constraints, |walk, body| {
            let mut body = body.clone();
            body.constraint = walk.constraint(body.constraint)?;
            Ok(body)
        })?;
        Ok(PogList {
            pogs,
            body_constraints,
        })
    }

    /// A reference to the function `symbol` at `arguments` with its parts
    /// replaced.
    fn symbol(
        &mut self,
        symbol: &str,
        arguments: &[PayloadTyArg],
    ) -> Result<(String, Vec<PayloadTyArg>), ParamError> {
        let replacer = self.replacer;
        match replacer.try_replace_symbol(self, symbol, arguments)? {
            Some(replaced) => Ok(replaced),
            None => Ok((symbol.to_string(), self.ty_args(arguments)?)),
        }
    }

    fn callable_default(
        &mut self,
        default: CallableDefaultKey,
    ) -> Result<CallableDefaultKey, ParamError> {
        let ctx = self.ctx;
        let node = match default.get(ctx) {
            CallableDefaultPayload::Parameter(binder) => {
                let replacer = self.replacer;
                let Some(bound) = replacer.try_replace_binder(self, binder)? else {
                    return Ok(default);
                };
                match &bound.get(ctx).node {
                    PayloadNode::DeclRef(binder) => {
                        CallableDefaultPayload::Parameter(binder.clone())
                    }
                    PayloadNode::Constant(PayloadValue::FuncSymbol { symbol, arguments }) => {
                        CallableDefaultPayload::Symbol {
                            symbol: symbol.clone(),
                            arguments: arguments.clone(),
                        }
                    }
                    _ => return Ok(default),
                }
            }
            CallableDefaultPayload::Symbol { symbol, arguments } => {
                let (symbol, arguments) = self.symbol(symbol, arguments)?;
                CallableDefaultPayload::Symbol { symbol, arguments }
            }
            CallableDefaultPayload::If {
                condition,
                then_value,
                else_value,
            } => CallableDefaultPayload::If {
                condition: self.param(*condition)?,
                then_value: self.callable_default(*then_value)?,
                else_value: self.callable_default(*else_value)?,
            },
        };
        Ok(Uniqued::new(ctx, node))
    }

    fn operand(&mut self, operand: &PayloadOperand) -> Result<PayloadOperand, ParamError> {
        let replacer = self.replacer;
        Ok(match operand {
            PayloadOperand::Param(binder) => replacer
                .try_replace_binder(self, binder)?
                .map_or_else(|| operand.clone(), |bound| self.operand_of(bound)),
            PayloadOperand::Value(value) => PayloadOperand::Value(self.value(value)?),
            PayloadOperand::Type(ty) => PayloadOperand::Type(self.ty(*ty)?),
            PayloadOperand::PackLength(inner) => {
                PayloadOperand::PackLength(self.each_of(inner, Self::operand)?)
            }
            PayloadOperand::Values(inner) => {
                PayloadOperand::Values(self.each_of(inner, Self::operand)?)
            }
            PayloadOperand::Expr(key) => {
                let replaced = self.param(*key)?;
                if replaced == *key {
                    operand.clone()
                } else {
                    self.operand_of(replaced)
                }
            }
        })
    }

    /// The operand the parameter `key` is: a type, a value, a binder's name,
    /// or an expression.
    fn operand_of(&self, key: ParamKey) -> PayloadOperand {
        match &key.get(self.ctx).node {
            PayloadNode::TypeShape(ty) | PayloadNode::Constant(PayloadValue::Type(ty)) => {
                match dyn_cast::<ParamType>(self.ctx, *ty).as_deref() {
                    Some(ParamType(ParamTypeBody::Binder { binder, .. })) => {
                        PayloadOperand::Param(binder.clone())
                    }
                    _ => PayloadOperand::Type(*ty),
                }
            }
            PayloadNode::Constant(value) => PayloadOperand::Value(value.clone()),
            PayloadNode::DeclRef(binder) => PayloadOperand::Param(binder.clone()),
            _ => PayloadOperand::Expr(key),
        }
    }

    fn environment(
        &mut self,
        environment: &PayloadEnvironment,
    ) -> Result<PayloadEnvironment, ParamError> {
        Ok(match environment {
            PayloadEnvironment::Capturing(captures) => {
                PayloadEnvironment::Capturing(self.each_of(captures, |walk, capture| {
                    Ok(PayloadCapture {
                        origin: walk.origin(capture.origin)?,
                        write: capture.write,
                    })
                })?)
            }
            closed @ (PayloadEnvironment::Default | PayloadEnvironment::Thin) => closed.clone(),
        })
    }

    fn contract(&mut self, contract: &PayloadRefArg) -> Result<PayloadRefArg, ParamError> {
        let PayloadRefArg::Ref(held) = contract else {
            return Ok(PayloadRefArg::Plain);
        };
        Ok(PayloadRefArg::Ref(PayloadRefSig {
            origin: self.contract_origin(held.origin)?,
            mutability: held.mutability.clone(),
            address_space: self.address_space(&held.address_space)?,
        }))
    }

    fn contract_origin(&mut self, origin: SigKey) -> Result<SigKey, ParamError> {
        let ctx = self.ctx;
        let node = match origin.get(ctx) {
            SigPayload::SelfArg
            | SigPayload::ArgSlot(_)
            | SigPayload::Static
            | SigPayload::Untracked(_)
            | SigPayload::Any(_)
            | SigPayload::Infer => return Ok(origin),
            SigPayload::Bound(bound) => SigPayload::Bound(self.origin(*bound)?),
            SigPayload::Projected { base, path } => SigPayload::Projected {
                base: self.contract_origin(*base)?,
                path: self.each_of(path, Self::segment)?,
            },
            SigPayload::Union(members) => {
                SigPayload::Union(self.each(members, Self::contract_origin)?)
            }
        };
        Ok(Uniqued::new(ctx, node))
    }

    /// A projection step: an index or a tag that became constant is known.
    fn segment(&mut self, segment: &PayloadSeg) -> Result<PayloadSeg, ParamError> {
        let ctx = self.ctx;
        let mismatch = |operand: &str, expected: LangItem, found| ParamError::TypeMismatch {
            operation: format!("'{operand}' operand"),
            expected: expected.name().to_string(),
            found: spelled_value(ctx, found),
        };
        Ok(match segment {
            PayloadSeg::Element(PayloadIndex::Expr(key)) => {
                let replaced = self.param(*key)?;
                PayloadSeg::Element(match replaced.get(ctx).node.as_constant() {
                    None => PayloadIndex::Expr(replaced),
                    Some(value) => match element_index(value) {
                        Some(index) => PayloadIndex::Known(index),
                        None => return Err(mismatch("_get_element", LangItem::Int, value)),
                    },
                })
            }
            PayloadSeg::Interior(PayloadTag::Expr(key)) => {
                let replaced = self.param(*key)?;
                PayloadSeg::Interior(match replaced.get(ctx).node.as_constant() {
                    None => PayloadTag::Expr(replaced),
                    Some(PayloadValue::Str(tag)) => PayloadTag::Known(tag.clone()),
                    Some(value) => {
                        return Err(mismatch(
                            "_get_owned_interior",
                            LangItem::StringLiteral,
                            value,
                        ));
                    }
                })
            }
            closed => closed.clone(),
        })
    }

    /// A reference's origin and its mutability. A mutability that became
    /// neither known, a binder's read, nor an `and` of them is kept, and so is
    /// an origin replaced by an unbound slot. One a pointer holds is spelled
    /// as the pointer spells it. An origin that was
    /// replaced decides a binder's mutability where it alone can.
    fn typed_origin(&mut self, held: &TypedOrigin) -> Result<TypedOrigin, ParamError> {
        let ctx = self.ctx;
        let origin = self.origin(held.origin)?;
        let mut slot = held.mutability(ctx).ok_or_else(|| self.unlisted(held.ty))?;
        if let OriginMutSlot::Expr(read) = &slot {
            let replaced = self.param(*read)?;
            if replaced != *read {
                slot = reference_mutability(ctx, replaced)
                    .or_else(|| union_mutability(ctx, replaced))
                    .unwrap_or(slot);
            }
        }
        let typed = |origin, slot| TypedOrigin {
            origin,
            ty: OriginType::get(ctx, slot).into(),
        };
        if origin == held.origin {
            return Ok(typed(origin, slot));
        }
        let decided = match slot.known() {
            Some(_) => slot.clone(),
            None => {
                static_mutability(ctx, origin).map_or_else(|| slot.clone(), OriginMutSlot::Known)
            }
        };
        let origin = recast(ctx, origin, &decided);
        Ok(match pointer_parts(ctx, origin, decided.clone()) {
            Some((origin, slot)) => typed(origin, slot),
            None if matches!(origin.get(ctx), OriginPayload::Unbound) => typed(held.origin, slot),
            None => typed(origin, decided),
        })
    }

    fn address_space(
        &mut self,
        space: &PayloadAddressSpace,
    ) -> Result<PayloadAddressSpace, ParamError> {
        match space {
            PayloadAddressSpace::Known(_) => Ok(space.clone()),
            PayloadAddressSpace::Expr(key) => address_space_slot(self.ctx, self.param(*key)?),
        }
    }

    /// The element types `types`, one that spreads a pack or a list now known
    /// being its elements.
    fn elements(&mut self, types: &[TypeHandle]) -> Result<Vec<TypeHandle>, ParamError> {
        if let [spread] = types
            && let Some(elements) = self.spread(*spread)?
        {
            return Ok(elements);
        }
        self.each(types, Self::ty)
    }

    fn values(&mut self, values: &[PayloadValue]) -> Result<Vec<PayloadValue>, ParamError> {
        self.each_of(values, Self::value)
    }

    fn ty_args(&mut self, args: &[PayloadTyArg]) -> Result<Vec<PayloadTyArg>, ParamError> {
        self.each_of(args, Self::ty_arg)
    }

    /// Each of the handles `parts` through `walk`.
    fn each<T: Copy, U>(
        &mut self,
        parts: &[T],
        mut walk: impl FnMut(&mut Self, T) -> Result<U, ParamError>,
    ) -> Result<Vec<U>, ParamError> {
        parts.iter().map(|part| walk(self, *part)).collect()
    }

    /// Each of `parts` through `walk`.
    fn each_of<T, U>(
        &mut self,
        parts: &[T],
        mut walk: impl FnMut(&mut Self, &T) -> Result<U, ParamError>,
    ) -> Result<Vec<U>, ParamError> {
        parts.iter().map(|part| walk(self, part)).collect()
    }

    /// `walk` inside one more parameter scope.
    fn deeper<T>(
        &mut self,
        walk: impl FnOnce(&mut Self) -> Result<T, ParamError>,
    ) -> Result<T, ParamError> {
        self.depth += 1;
        let walked = walk(self);
        self.depth -= 1;
        walked
    }

    /// `walk` inside the scope of the declarations `decls`. A binding one of
    /// them hides changes what a part at the same depth becomes, so the walk
    /// then remembers nothing from outside.
    fn within<T>(
        &mut self,
        decls: &[DeclExtra],
        walk: impl FnOnce(&mut Self) -> Result<T, ParamError>,
    ) -> Result<T, ParamError> {
        let outer = self.hidden.len();
        for binder in decls.iter().flat_map(declared_binders) {
            if self.replacer.binds(&binder) {
                self.hidden.push(binder);
            }
        }
        self.signatures += 1;
        let walked = if self.hidden.len() == outer {
            self.deeper(walk)
        } else {
            let memo = std::mem::take(&mut self.memo);
            let walked = self.deeper(walk);
            self.memo = memo;
            self.hidden.truncate(outer);
            walked
        };
        self.signatures -= 1;
        walked
    }

    fn unlisted(&self, ty: TypeHandle) -> ParamError {
        ParamError::Unsupported(format!("replacing a parameter in `{}`", ty.disp(self.ctx)))
    }
}

/// Whether `ty` is the spread of a pack binder, whose name keeps its star.
pub fn spreads_pack(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<ParamType>(ctx, ty).is_some_and(
        |held| matches!(&held.0, ParamTypeBody::Binder { binder, .. } if binder.name.starts_with('*')),
    )
}

/// What a walk replaced, by handle, depth, and the signatures around it.
#[derive(Default)]
struct Memo {
    params: HMap<(ParamKey, u32, u32), ParamKey>,
    types: HMap<(TypeHandle, u32, u32), TypeHandle>,
}

/// The binders a declaration hides: its own, unless its depth tells it, and
/// an origin's number.
fn declared_binders(decl: &DeclExtra) -> impl Iterator<Item = ScopedBinder> {
    let (owner, slot) = decl.id();
    let own = signature_depth(owner)
        .is_none()
        .then(|| ScopedBinder::Param {
            owner: owner.to_string(),
            slot,
        });
    let origin = match decl {
        DeclExtra::Origin { origin, .. } => Some(ScopedBinder::Origin(*origin)),
        _ => None,
    };
    own.into_iter().chain(origin)
}

/// Whether `argument` is a pack's visible binder's value, the field-less
/// `ParameterList` or `TypeList`.
pub fn is_pack_value(ctx: &Context, argument: &PayloadTyArg) -> bool {
    let PayloadTyArg::Val(key) = argument else {
        return false;
    };
    matches!(ParamAttr(*key).value(ctx), Some(PayloadValue::Struct { name, fields })
        if fields.is_empty()
            && (name == LangItem::ParameterList.linked() || name == LangItem::TypeList.linked()))
}

/// The position a constant element index is.
fn element_index(value: &PayloadValue) -> Option<i64> {
    match value {
        PayloadValue::Int(index) | PayloadValue::Index(index) => Some(*index),
        PayloadValue::IntLiteral(digits) => int_literal(digits).ok()?.to_i64(),
        _ => None,
    }
}

fn unsupported(error: &pliron::result::Error) -> ParamError {
    ParamError::Unsupported(error.to_string())
}
