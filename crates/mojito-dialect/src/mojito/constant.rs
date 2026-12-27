//! Gaps of the constant family: what a [`Const`](crate::value::Const) keeps
//! beyond the `kgen` constant ops' slots ([`crate::kgen::constant`]), and the
//! two constant forms upstream has no op for.
//!
//! - [`ConstFormAttr`] says which `Const` form a `kgen.param_constant` value
//!   stands for where the value alone reads as another: `Const` spells one
//!   value several ways (`Const::Int` and `Const::Value` of an `Int`,
//!   `Const::Value` and `Const::Param` of a constant expression), where
//!   upstream's one attribute is the value. It also keeps a compile-time
//!   string list's own meta-type, where the value is typed at the `Array` the
//!   list materializes as.
//! - [`SourceSitesAttr`] is a `kgen.source_loc`'s call-site chain, which
//!   upstream reads off the op's `callsite` location.
//! - `mojito.store_to_mem` ([`StoreToMemOp`]) moves a run-time register
//!   into compile-time memory. Upstream's `#interp.store_to_mem` is an
//!   attribute over a compile-time value, materialized by a
//!   `kgen.param.constant`.
//! - `mojito.literal_materialize` ([`LiteralMaterializeOp`]) converts a
//!   literal register to its scalar. Upstream converts the literal type's
//!   parameter, `#pop.int_literal_convert` or `float_literal_convert`, in a
//!   `kgen.param.constant`, and reads no register.

use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, format, op_interface_impl,
    pliron_attr, pliron_op,
};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_common::token::SourceSpan;

use super::OptionalName;
use crate::effects::{Effects, MemoryEffectsInterface, side_effects};
use crate::fold::{FoldAdaptor, FoldInterface, FoldResult, rules};
use crate::hlcf::ops::new_op;
use crate::kgen::param::domain::{LiteralKind, known_dtype, literal_slot};
use crate::kgen::pog::OptionalType;
use crate::kgen::types::{SimdDtypeSlot, SimdType};
use crate::lit::types::{RefType, StructType};
use crate::location::{Locate, SourcePoint};
use crate::pop::types::{FloatLiteralType, IntLiteralType};
use crate::types::{dyn_cast, isa};

pliron::dict_key!(
    /// The key of a `kgen.param_constant`'s [`ConstFormAttr`].
    ATTR_KEY_MOJITO_CONST_FORM,
    "mojito_const_form"
);
pliron::dict_key!(
    /// The key of a `kgen.source_loc`'s inline count's [`ConstFormAttr`].
    ATTR_KEY_MOJITO_INLINE_COUNT_FORM,
    "mojito_inline_count_form"
);
pliron::dict_key!(
    /// The key of a `kgen.source_loc`'s [`SourceSitesAttr`].
    ATTR_KEY_MOJITO_SOURCE_SITES,
    "mojito_source_sites"
);
pliron::dict_key!(
    /// The key of a `kgen.source_loc`'s count of the frames inlining added to
    /// it, an `i64` `IntegerAttr`: upstream's inliner counts the op's
    /// `inlineCount` down by each, which the count here does not carry.
    ATTR_KEY_MOJITO_INLINED_FRAMES,
    "mojito_inlined_frames"
);
pliron::dict_key!(
    /// The key of a `kgen.call`'s own site, a one-site [`SourceSitesAttr`],
    /// in a module placed for the lowering: the site a `kgen.source_loc`
    /// the call's splice brings gains, which upstream reads from the call's
    /// own location and a module in the emitter's form gives its result's span.
    ATTR_KEY_MOJITO_CALL_SITE,
    "mojito_call_site"
);

/// `mojito.const_form<…>`: the `Const` form a constant value stands for,
/// present only where the value alone reads as another form
/// ([`crate::kgen::constant::import_constant`]).
#[pliron_attr(name = "mojito.const_form", format = "`<` $0 `>`", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ConstFormAttr(pub PayloadConstForm);

/// A `Const` form a value alone does not say.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadConstForm {
    /// `Const::Value` of a value a closed form spells too (an `Int`, a
    /// `Bool`, a function symbol, …).
    Value,
    /// `Const::Param` of a constant expression.
    Param,
    /// `Const::FunctionInstance`, with the spelled receiver whose struct
    /// instance the function is a member of: upstream's symbol reference
    /// names the struct's specialization and the method's together.
    FunctionInstance(OptionalType),
    /// `Const::Param` of a compile-time string list (a reflected
    /// `field_names()`), with the list's own meta-type. The value is typed
    /// at the `Array` it materializes as, as upstream's `field_names()`
    /// answers an `Array` value (R900).
    NameList(TypeHandle),
}

/// `mojito.source_sites<[…]>`: a `kgen.source_loc`'s call-site chain.
///
/// The chain is innermost first, each site with the point it reports.
/// Upstream's chain is the op's `callsite(callee at caller)` location, whose
/// `FileLineColLoc`s are the points; a Pliron op's location here is its result
/// register's span, as every op's is.
#[pliron_attr(
    name = "mojito.source_sites",
    format = "`<[` vec($0, CharSpace(`,`)) `]>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct SourceSitesAttr(pub Vec<PayloadSite>);

impl SourceSitesAttr {
    /// The chain `sites`, each at the point `locate` places it.
    pub fn import(sites: &[SourceSpan], locate: Locate<'_>) -> Self {
        Self(
            sites
                .iter()
                .map(|site| PayloadSite {
                    point: PayloadPoint::import(locate(site)),
                    path: site.source.as_deref().map_or(OptionalName::Absent, |path| {
                        OptionalName::Some(path.to_string())
                    }),
                    start: site.span.0 as u64,
                    end: site.span.1 as u64,
                })
                .collect(),
        )
    }

    /// Give `made`, a call the elaboration makes in place of `op`, the site
    /// `op` keeps as its own (`mojito_call_site`), if any, as an op made at
    /// another takes its location.
    pub fn pass_call_site(ctx: &Context, op: Ptr<Operation>, made: Ptr<Operation>) {
        let site = op
            .deref(ctx)
            .attributes
            .get::<Self>(&ATTR_KEY_MOJITO_CALL_SITE)
            .cloned();
        if let Some(site) = site {
            made.deref_mut(ctx)
                .attributes
                .set(ATTR_KEY_MOJITO_CALL_SITE.clone(), site);
        }
    }

    /// The chain, its points dropped; `None` when an offset does not fit the
    /// host.
    pub fn export(&self) -> Option<Vec<SourceSpan>> {
        self.0
            .iter()
            .map(|site| {
                let path = match &site.path {
                    OptionalName::Some(path) => Some(path.clone()),
                    OptionalName::Absent => None,
                };
                Some(SourceSpan::new(
                    path,
                    (
                        usize::try_from(site.start).ok()?,
                        usize::try_from(site.end).ok()?,
                    ),
                ))
            })
            .collect()
    }
}

/// One call site: its file, when the span names one, its byte offsets, and the
/// point it reports.
#[format("`<` $path `, ` $start `, ` $end `, ` $point `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadSite {
    pub path: OptionalName,
    pub start: u64,
    pub end: u64,
    pub point: PayloadPoint,
}

/// The point a call site reports ([`SourcePoint`]), or that no source text
/// places it.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadPoint {
    Unplaced,
    #[format("`<` $line `, ` $column `, ` $file `>`")]
    At {
        line: i64,
        column: i64,
        file: String,
    },
}

impl PayloadPoint {
    /// The payload of `point`.
    pub fn import(point: Option<SourcePoint>) -> Self {
        point.map_or(Self::Unplaced, |SourcePoint { line, column, file }| {
            Self::At { line, column, file }
        })
    }

    /// The point the site reports, [`SourcePoint::unknown`] when none
    /// places it.
    pub fn reported(&self) -> SourcePoint {
        match self {
            Self::Unplaced => SourcePoint::unknown(),
            Self::At { line, column, file } => SourcePoint {
                line: *line,
                column: *column,
                file: file.clone(),
            },
        }
    }
}

/// `mojito.store_to_mem`: move operand 0 into compile-time memory and yield a
/// `!lit.ref` to it.
#[pliron_op(
    name = "mojito.store_to_mem",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct StoreToMemOp;

impl StoreToMemOp {
    /// The store of `value`, yielding a `result`.
    pub fn new(ctx: &mut Context, value: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![value], 0)
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for StoreToMemOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::WRITES
    }
}

/// Compile-time memory is written, so the op is not dead when its result
/// is.
#[op_interface_impl]
impl SideEffects for StoreToMemOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        true
    }
}

impl Verify for StoreToMemOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let stored = self.get_operand(ctx).get_type(ctx);
        let result = self.get_result(ctx).get_type(ctx);
        match dyn_cast::<RefType>(ctx, result) {
            Some(reference) if reference.referent == stored => Ok(()),
            Some(reference) => verify_err!(
                self.loc(ctx),
                "`mojito.store_to_mem` of a {} yields a reference to {}",
                stored.disp(ctx),
                reference.referent.disp(ctx)
            ),
            None => verify_err!(
                self.loc(ctx),
                "`mojito.store_to_mem` yields a `!lit.ref`, not {}",
                result.disp(ctx)
            ),
        }
    }
}

/// `mojito.literal_materialize`: convert the numeric literal operand 0 to its
/// `!kgen.simd` result, its target the result's type.
#[pliron_op(
    name = "mojito.literal_materialize",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct LiteralMaterializeOp;

impl LiteralMaterializeOp {
    /// The conversion of `literal` to `target`.
    pub fn new(ctx: &mut Context, literal: Value, target: TypeHandle) -> Self {
        new_op(ctx, vec![target], vec![literal], 0)
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for LiteralMaterializeOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::PURE
    }
}

#[op_interface_impl]
impl SideEffects for LiteralMaterializeOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// `#pop.int_literal_convert` or `float_literal_convert` of a constant
/// literal.
#[op_interface_impl]
impl FoldInterface for LiteralMaterializeOp {
    fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
        let literal = adaptor.operand(ctx, self.get_operand(ctx))?;
        let result = self.get_result(ctx);
        rules::literal_materialize(ctx, &literal, &adaptor.ty(ctx, result)?)
            .map(|k| FoldResult::constant(ctx, k, result))
    }
}

/// The op converts a numeric literal to a `!kgen.simd` storage whose lane
/// holds one: a float literal converts to no integer lane, and a lane that
/// is still a parameter takes either.
impl Verify for LiteralMaterializeOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let target = self.get_result(ctx).get_type(ctx);
        let Some(storage) = dyn_cast::<SimdType>(ctx, target) else {
            return verify_err!(
                self.loc(ctx),
                "`mojito.literal_materialize` targets a `!kgen.simd` storage, not {}",
                target.disp(ctx)
            );
        };
        let literal = self.get_operand(ctx).get_type(ctx);
        if !is_numeric_literal(ctx, literal) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.literal_materialize` converts an `IntLiteral` or a `FloatLiteral`, not {}",
                literal.disp(ctx)
            );
        }
        let held = literal_slot(ctx, literal).filter(|_| storage.dtype != SimdDtypeSlot::Address);
        let converts = match held {
            Some((LiteralKind::Int, _)) => true,
            Some((LiteralKind::Float, _)) => known_dtype(ctx, &storage).is_none_or(Dtype::is_float),
            Some((LiteralKind::String, _)) | None => false,
        };
        if !converts {
            return verify_err!(
                self.loc(ctx),
                "`mojito.literal_materialize` converts a {} to a {}, whose lane cannot hold one",
                literal.disp(ctx),
                target.disp(ctx)
            );
        }
        Ok(())
    }
}

/// Whether `ty` is a numeric literal's type: the `IntLiteral` and
/// `FloatLiteral` structs, or their attributes' `!pop` types.
fn is_numeric_literal(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<StructType>(ctx, ty).is_some_and(|literal| {
        [LangItem::IntLiteral, LangItem::FloatLiteral]
            .iter()
            .any(|item| literal.symbol == item.linked())
    }) || isa::<IntLiteralType>(ctx, ty)
        || isa::<FloatLiteralType>(ctx, ty)
}
