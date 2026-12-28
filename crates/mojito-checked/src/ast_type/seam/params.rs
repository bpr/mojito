//! Parameter expressions and compile-time values: the way back of
//! `import_param`, `import_meta`, and `import_value`.

use mojito_dialect::kgen::param::value::{
    PayloadCell, PayloadLane, PayloadMemory, PayloadValue, float_literal, int_literal,
};
use mojito_dialect::kgen::param::{
    ParamKey, PayloadHole, PayloadNode, PayloadPackPredicate, PayloadPackQuery, PayloadSlot,
};
use mojito_dialect::kgen::types::{ParamListType, TypeType};
use mojito_dialect::lit::types::TraitType;
use mojito_dialect::mojito::{MetaListType, MetaTupleType};
use mojito_dialect::types::{dyn_cast, isa};
use mojito_types::ct::{CtValue, FuncSymbolRef, GeneratorValue};
use mojito_types::param_expr::{
    HoleKind, MetaTy, PackQuery, ParamContext, ParamExpr, ParamKind, Spelling,
};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::PackPredicateRef;
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use super::Seam;

impl Seam<'_> {
    pub(super) fn exported_param(&self, key: ParamKey) -> Result<ParamExpr> {
        if let Some(expr) = self.params.borrow().get(&key) {
            return Ok(expr.clone());
        }
        let expr = self.decoded(key)?;
        self.params.borrow_mut().insert(key, expr.clone());
        Ok(expr)
    }

    pub(super) fn exported_params(&self, keys: &[ParamKey]) -> Result<Vec<ParamExpr>> {
        keys.iter().map(|key| self.exported_param(*key)).collect()
    }

    pub(super) fn pack_predicate(predicate: &PayloadPackPredicate) -> PackPredicateRef {
        match predicate {
            PayloadPackPredicate::Trivial(lifecycle) => {
                PackPredicateRef::Trivial(lifecycle.lifecycle())
            }
            PayloadPackPredicate::Alias(name) => PackPredicateRef::Alias(name.clone()),
        }
    }

    fn decoded(&self, key: ParamKey) -> Result<ParamExpr> {
        let payload = key.get(self.ctx);
        let meta = self.meta(payload.ty)?;
        let child = |key: &ParamKey| self.exported_param(*key);
        let kind = match &payload.node {
            PayloadNode::Constant(value) => ParamKind::Constant(self.value(value)?),
            PayloadNode::DeclRef(binder) => ParamKind::DeclRef(binder.reference()?),
            PayloadNode::IndexRef { depth, index } => ParamKind::IndexRef {
                depth: *depth,
                index: *index,
            },
            PayloadNode::Op { op, operands } => ParamKind::Op {
                op: op.0,
                operands: self.exported_params(operands)?,
            },
            PayloadNode::Identical(left, right) => {
                ParamKind::Identical(child(left)?, child(right)?)
            }
            PayloadNode::Conforms {
                subject,
                trait_name,
            } => ParamKind::Conforms {
                subject: child(subject)?,
                trait_name: trait_name.clone(),
            },
            PayloadNode::Trivial { lifecycle, subject } => ParamKind::Trivial {
                lifecycle: lifecycle.lifecycle(),
                subject: child(subject)?,
            },
            PayloadNode::TypeShape(ty) => ParamKind::TypeShape(self.exported(*ty)?),
            PayloadNode::Origin(origin) => ParamKind::Origin(self.exported_origin(*origin)?),
            PayloadNode::Select { elements, index } => ParamKind::Select {
                elements: elements
                    .iter()
                    .map(|ty| self.exported(*ty))
                    .collect::<Result<_>>()?,
                index: child(index)?,
            },
            PayloadNode::ListGet { list, index } => ParamKind::ListGet {
                list: child(list)?,
                index: child(index)?,
            },
            PayloadNode::Field { base, name } => ParamKind::Field {
                base: child(base)?,
                name: name.clone(),
            },
            PayloadNode::Reflect { subject, query } => ParamKind::Reflect {
                subject: child(subject)?,
                query: query.query(),
            },
            PayloadNode::TypeMember {
                subject,
                name,
                args,
            } => ParamKind::TypeMember {
                subject: child(subject)?,
                name: name.clone(),
                args: self.exported_params(args)?,
            },
            PayloadNode::PackQuery { pack, query } => ParamKind::PackQuery {
                pack: child(pack)?,
                query: self.pack_query(query)?,
            },
            PayloadNode::Apply { function, args } => ParamKind::Apply {
                function: SymbolRef::new(function.as_str()),
                args: self.exported_params(args)?,
            },
            PayloadNode::ListTabulate { count, element } => ParamKind::ListTabulate {
                count: child(count)?,
                element: child(element)?,
            },
            PayloadNode::ListConcat { lists } => ParamKind::ListConcat {
                lists: self.exported_params(lists)?,
            },
            PayloadNode::ListLiteral { elements } => ParamKind::ListLiteral {
                elements: self.exported_params(elements)?,
            },
            PayloadNode::BindParams { generator, args } => ParamKind::BindParams {
                generator: child(generator)?,
                args: args
                    .iter()
                    .map(|slot| match slot {
                        PayloadSlot::Bound(arg) => child(arg).map(Some),
                        PayloadSlot::Unbound => Ok(None),
                    })
                    .collect::<Result<_>>()?,
            },
            PayloadNode::StructValue { fields, spelling } => ParamKind::StructValue {
                fields: fields
                    .iter()
                    .map(|field| Ok((field.name.clone(), child(&field.value)?)))
                    .collect::<Result<_>>()?,
                spelling: Spelling(child(spelling)?),
            },
            PayloadNode::Unsolved => ParamKind::Unsolved,
            PayloadNode::Hole { kind, token } => ParamKind::Hole {
                kind: match kind {
                    PayloadHole::Unknown => HoleKind::Unknown,
                    PayloadHole::Unbound => HoleKind::Unbound,
                },
                token: *token,
            },
        };
        Ok(ParamContext::shared().decode(meta, kind))
    }

    fn meta(&self, ty: TypeHandle) -> Result<MetaTy> {
        let list = |tys: &[TypeHandle]| {
            tys.iter()
                .map(|ty| self.meta(*ty))
                .collect::<Result<Vec<_>>>()
        };
        let meta = if isa::<TypeType>(self.ctx, ty) {
            MetaTy::Type
        } else if isa::<TraitType>(self.ctx, ty) {
            MetaTy::Trait(self.exported(ty)?)
        } else if let Some(held) = dyn_cast::<ParamListType>(self.ctx, ty) {
            MetaTy::ParamList(Box::new(self.meta(held.0)?))
        } else if let Some(held) = dyn_cast::<MetaTupleType>(self.ctx, ty) {
            MetaTy::Tuple(list(&held.0)?)
        } else if let Some(held) = dyn_cast::<MetaListType>(self.ctx, ty) {
            MetaTy::List(list(&held.0)?)
        } else {
            // A trait-valued binder's type (`+Self.Trait`) types a selected
            // type, which no canonical `Value` holds.
            let exported = self.exported(ty)?;
            MetaTy::trait_typed(exported.clone()).unwrap_or(MetaTy::Value(exported))
        };
        Ok(meta)
    }

    pub(super) fn value(&self, value: &PayloadValue) -> Result<CtValue> {
        let list = |values: &[PayloadValue]| {
            values
                .iter()
                .map(|value| self.value(value))
                .collect::<Result<Vec<_>>>()
        };
        let ty = |handle: TypeHandle| self.exported(handle);
        Ok(match value {
            PayloadValue::Int(value) => CtValue::Int(*value),
            PayloadValue::UInt(value) => CtValue::UInt(*value),
            PayloadValue::Index(value) => CtValue::Index(*value),
            PayloadValue::Float(bits) => CtValue::Float(*bits),
            PayloadValue::IntLiteral(digits) => CtValue::IntLiteral(int_literal(digits)?),
            PayloadValue::FloatLiteral(text) => CtValue::FloatLiteral(float_literal(text)?),
            PayloadValue::Bool(value) => CtValue::Bool(*value),
            PayloadValue::None => CtValue::None,
            PayloadValue::Str(text) => CtValue::Str(text.clone()),
            PayloadValue::Tuple(values) => CtValue::Tuple(list(values)?),
            PayloadValue::List(values) => CtValue::List(list(values)?),
            PayloadValue::Dtype(dtype) => CtValue::Dtype(dtype.0),
            PayloadValue::Simd { dtype, lanes } => CtValue::Simd {
                dtype: dtype.0,
                lanes: lanes.iter().map(PayloadLane::lane).collect(),
            },
            PayloadValue::Struct { name, fields } => CtValue::Struct {
                name: SymbolRef::new(name.as_str()),
                fields: fields
                    .iter()
                    .map(|field| Ok((field.name.clone(), self.value(&field.value)?)))
                    .collect::<Result<_>>()?,
            },
            PayloadValue::Variant {
                alternatives,
                index,
                payload,
            } => CtValue::Variant {
                alternatives: alternatives
                    .iter()
                    .map(|handle| ty(*handle))
                    .collect::<Result<_>>()?,
                index: match usize::try_from(*index) {
                    Ok(index) => index,
                    Err(_) => return input_err_noloc!("variant index {index} is beyond usize"),
                },
                payload: match payload.as_slice() {
                    [] => None,
                    [value] => Some(Box::new(self.value(value)?)),
                    _ => return input_err_noloc!("a variant holds at most one payload"),
                },
            },
            PayloadValue::Pointer { memory, offset } => CtValue::Pointer {
                memory: match memory {
                    PayloadMemory::Dangling => None,
                    PayloadMemory::Slots(cells) => Some(
                        cells
                            .iter()
                            .map(|cell| match cell {
                                PayloadCell::Written(value) => self.value(value).map(Some),
                                PayloadCell::Empty => Ok(None),
                            })
                            .collect::<Result<_>>()?,
                    ),
                },
                offset: *offset,
            },
            PayloadValue::StoreToMem(referent) => match referent.as_slice() {
                [referent] => CtValue::StoreToMem(Box::new(self.value(referent)?)),
                _ => return input_err_noloc!("a stored reference holds exactly one referent"),
            },
            PayloadValue::Type(handle) => CtValue::Type(ty(*handle)?),
            PayloadValue::Trait(traits) => CtValue::Trait(traits.clone()),
            PayloadValue::KgenString(text) => CtValue::KgenString(text.clone()),
            PayloadValue::PopIntLiteral(digits) => CtValue::PopIntLiteral(int_literal(digits)?),
            PayloadValue::PopFloatLiteral(text) => CtValue::PopFloatLiteral(float_literal(text)?),
            PayloadValue::MlirAttr(text) => CtValue::MlirAttr(text.clone()),
            PayloadValue::KgenTarget(target) => CtValue::KgenTarget(Box::new(target.target())),
            PayloadValue::PopArray { element, elements } => CtValue::PopArray {
                element: ty(*element)?,
                elements: list(elements)?,
            },
            PayloadValue::Generator { ty: handle, body } => {
                let generator = ty(*handle)?;
                let Some(generator) = generator.as_generator() else {
                    return input_err_noloc!(
                        "a generator constant's type `{generator}` is no generator"
                    );
                };
                CtValue::Generator(Box::new(GeneratorValue {
                    params: generator.params.clone(),
                    body: self.exported_param(*body)?,
                }))
            }
            PayloadValue::FuncSymbol { symbol, arguments } => CtValue::FuncSymbol(FuncSymbolRef {
                symbol: SymbolRef::new(symbol.as_str()),
                arguments: self.exported_arguments(arguments)?,
            }),
            PayloadValue::RemovedArg => CtValue::RemovedArg,
        })
    }

    fn pack_query(&self, query: &PayloadPackQuery) -> Result<PackQuery> {
        Ok(match query {
            PayloadPackQuery::Length => PackQuery::Length,
            PayloadPackQuery::Conforms(name) => PackQuery::Conforms(name.clone()),
            PayloadPackQuery::Predicate { predicate, all } => PackQuery::Predicate {
                predicate: Self::pack_predicate(predicate),
                all: *all,
            },
            PayloadPackQuery::Contains(element) => {
                PackQuery::Contains(self.exported_param(*element)?)
            }
            PayloadPackQuery::IndexOf(element) => {
                PackQuery::IndexOf(self.exported_param(*element)?)
            }
        })
    }
}
