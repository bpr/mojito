//! The parameter expressions that are attribute classes of their own, each
//! under upstream's name for it (`KGENAttrs.td`).
//!
//! A class holds its fields and the type of its value. It is built by its
//! folding `get`, and its handle is a [`ParamKey`].

use std::fmt;

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, attr_interface_impl, pliron_attr,
};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_ast::lang_items::LangItem;

use super::domain::{is_list, is_list_among, spelled};
use super::error::ParamError;
use super::generator::is_closed;
use super::list::{elements, is_index, listed};
use super::order::{Term, binder, form, number, param, params, same_type};
use super::{ParamKey, PayloadBinder};
use crate::display::{PackList, PrinterContext, write_applied, write_parameters};
use crate::kgen::attr_interfaces::{ParameterAttr, SubElementReplacer, replace_type};
use crate::kgen::types::ParamListType;
use crate::named_types;
use crate::types::{dyn_cast, isa};

/// `#kgen.param.decl.ref`: a reference to a declared parameter.
///
/// The parameter is named by its declaration and its slot there, with its
/// source spelling, where upstream names it by the spelling alone.
#[pliron_attr(name = "kgen.param_decl_ref", format = "$binder ` : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamDeclRefAttr {
    pub binder: PayloadBinder,
    pub ty: TypeHandle,
}

impl ParamDeclRefAttr {
    /// The reference to the parameter `binder` of the type `ty`. One to a
    /// pack's list is spelled without the variadic star, so every reference
    /// to one binder prints alike whichever spelling built it.
    pub fn get(ctx: &Context, mut binder: PayloadBinder, ty: TypeHandle) -> ParamKey {
        if isa::<ParamListType>(ctx, ty)
            && let Some(name) = binder.name.strip_prefix('*')
        {
            binder.name = name.to_string();
        }
        ParamKey::new(ctx, Self { binder, ty })
    }
}

impl Verify for ParamDeclRefAttr {
    fn verify(&self, _: &Context) -> Result<()> {
        let PayloadBinder { owner, slot, name } = &self.binder;
        if owner.is_empty() {
            return input_err_noloc!("a reference to the parameter `{name}` names no declaration");
        }
        if name.is_empty() {
            return input_err_noloc!("a reference to parameter {slot} of `{owner}` names none");
        }
        Ok(())
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamDeclRefAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamDeclRefAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        let binder = self.binder.clone();
        ParamKey::new(ctx, Self { binder, ty })
    }

    fn is_closed(&self, _: &Context) -> bool {
        false
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        replace_type(ctx, key, walk)
    }

    fn rank(&self, _: &Context) -> u8 {
        1
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![binder(&self.binder)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        _: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        f.write_str(&self.binder.name)
    }
}

/// `#kgen.param.index.ref`: a reference to parameter `index` of the signature
/// `depth` out from the nearest one around it.
#[pliron_attr(
    name = "kgen.param_index_ref",
    format = "`<` $depth `, ` $index `> : ` $ty",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamIndexRefAttr {
    pub depth: u32,
    pub index: u32,
    pub ty: TypeHandle,
}

impl ParamIndexRefAttr {
    /// The reference to parameter `index` of the signature `depth` out.
    pub fn get(ctx: &Context, depth: u32, index: u32, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { depth, index, ty })
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamIndexRefAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamIndexRefAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        Self::get(ctx, self.depth, self.index, ty)
    }

    fn is_closed(&self, _: &Context) -> bool {
        false
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        replace_type(ctx, key, walk)
    }

    fn rank(&self, _: &Context) -> u8 {
        2
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![number(self.depth), number(self.index)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        _: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        write!(f, "${}.{}", self.depth, self.index)
    }
}

/// `#kgen.unknown`: a parameter inference has not solved.
#[pliron_attr(name = "kgen.unknown", format = "`: ` $ty", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct UnknownAttr {
    pub ty: TypeHandle,
}

impl UnknownAttr {
    /// The unknown value of the type `ty`, which a later argument decides.
    pub fn get(ctx: &Context, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { ty })
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for UnknownAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for UnknownAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        Self::get(ctx, ty)
    }

    fn is_closed(&self, _: &Context) -> bool {
        false
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        replace_type(ctx, key, walk)
    }

    fn rank(&self, _: &Context) -> u8 {
        22
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        Vec::new()
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        _: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        f.write_str("?")
    }
}

/// `#kgen.param_list`: a list of the parameters `values`, of which one at
/// least is no constant.
///
/// A list whose elements are all constant is one constant, where upstream has
/// this class for it too.
#[pliron_attr(
    name = "kgen.param_list",
    format = "`<` vec($values, CharSpace(`,`)) `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamListAttr {
    pub values: Vec<ParamKey>,
    pub ty: TypeHandle,
}

impl Verify for ParamListAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(list) = dyn_cast::<ParamListType>(ctx, self.ty) else {
            return input_err_noloc!(
                "a parameter list has type `{}`, not a list's",
                spelled(ctx, self.ty)
            );
        };
        for (position, value) in self.values.iter().enumerate() {
            let ty = value.ty(ctx);
            if !(same_type(ctx, ty, list.0) || is_list_among(ctx, ty, list.0)) {
                return input_err_noloc!(
                    "element {position} of a parameter list has type `{}`, not `{}`",
                    spelled(ctx, ty),
                    spelled(ctx, list.0)
                );
            }
        }
        Ok(())
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamListAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamListAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        let values = self.values.clone();
        ParamKey::new(ctx, Self { values, ty })
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        self.values.clone()
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        self.values.iter().all(|value| is_closed(ctx, *value))
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let values = replaced_each(&self.values, walk)?;
        let ty = walk.declared(self.ty)?;
        if values == self.values && ty == self.ty {
            return Ok(key);
        }
        match dyn_cast::<ParamListType>(ctx, ty) {
            Some(list) => Self::get(ctx, values, list.0),
            None => Ok(ParamKey::new(ctx, Self { values, ty })),
        }
    }

    fn rank(&self, _: &Context) -> u8 {
        21
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![params(&self.values)]
    }

    /// A list shows as the tuple of its elements, as a constant one does.
    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        f.write_str("(")?;
        write_parameters(f, printer, &self.values)?;
        f.write_str(")")
    }
}

/// `#kgen.param_list.size`: the length of a parameter list, an `Int` where
/// upstream's is an `index`.
#[pliron_attr(name = "kgen.param_list_size", format = "`<` $param_list `>`")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamListSizeAttr {
    pub param_list: ParamKey,
}

impl Verify for ParamListSizeAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let ty = self.param_list.ty(ctx);
        if isa::<ParamListType>(ctx, ty) {
            return Ok(());
        }
        input_err_noloc!(
            "a parameter list's size is read from type `{}`, not a list's",
            spelled(ctx, ty)
        )
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamListSizeAttr {
    fn get_type(&self, ctx: &Context) -> TypeHandle {
        named_types::int(ctx)
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamListSizeAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    /// The type is the class's own.
    fn retyped(&self, ctx: &Context, _: TypeHandle) -> ParamKey {
        self.key(ctx)
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        vec![self.param_list]
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        is_closed(ctx, self.param_list)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let param_list = walk.param(self.param_list)?;
        if param_list == self.param_list {
            Ok(key)
        } else {
            Self::get(ctx, param_list)
        }
    }

    fn rank(&self, _: &Context) -> u8 {
        11
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![param(self.param_list), form(0, [])]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        let name = LangItem::TypeList.name();
        write!(f, "{name}[{}]().length", PackList(printer, self.param_list))
    }
}

/// `#kgen.param_list.get`: the element at `index` of a parameter list.
#[pliron_attr(
    name = "kgen.param_list_get",
    format = "`<` $param_list `, ` $index `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamListGetAttr {
    pub param_list: ParamKey,
    pub index: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for ParamListGetAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let list = self.param_list.ty(ctx);
        if !is_list(ctx, list) {
            return input_err_noloc!(
                "an element is read from type `{}`, not a parameter list's",
                spelled(ctx, list)
            );
        }
        // A constant list's type is the tuple of its elements' types.
        if let Some(list) = dyn_cast::<ParamListType>(ctx, list)
            && !same_type(ctx, self.ty, list.0)
        {
            return input_err_noloc!(
                "an element of a parameter list has type `{}`, not the list's `{}`",
                spelled(ctx, self.ty),
                spelled(ctx, list.0)
            );
        }
        if !is_index(ctx, self.index) {
            return input_err_noloc!(
                "a parameter list's index has type `{}`, not `Int`",
                spelled(ctx, self.index.ty(ctx))
            );
        }
        Ok(())
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamListGetAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamListGetAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { ty, ..self.clone() })
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        vec![self.param_list, self.index]
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        is_closed(ctx, self.param_list) && is_closed(ctx, self.index)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let replaced = (walk.param(self.param_list)?, walk.param(self.index)?);
        let ty = walk.declared(self.ty)?;
        if replaced == (self.param_list, self.index) && ty == self.ty {
            return Ok(key);
        }
        let (param_list, index) = replaced;
        Self::get(ctx, param_list, index, Some(ty), walk.evaluation_context())
    }

    fn rank(&self, _: &Context) -> u8 {
        9
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![param(self.param_list), param(self.index)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        match listed(printer.ctx, self.param_list) {
            Some(types) => write_applied(f, printer, "type_sequence", &types)?,
            None => write!(f, "{}", printer.source(self.param_list))?,
        }
        write!(f, "[{}]", printer.source(self.index))
    }
}

/// `#kgen.param_list.tabulate`: the list of `count` elements, each `element`
/// at its index.
///
/// The element is in a scope of its own, whose one parameter is the index.
/// Upstream's class holds a generator over that parameter.
#[pliron_attr(
    name = "kgen.param_list_tabulate",
    format = "`<` $count `, ` $element `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamListTabulateAttr {
    pub count: ParamKey,
    pub element: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for ParamListTabulateAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if !is_index(ctx, self.count) {
            return input_err_noloc!(
                "a tabulation's count has type `{}`, not `Int`",
                spelled(ctx, self.count.ty(ctx))
            );
        }
        let element = self.element.ty(ctx);
        let fits = dyn_cast::<ParamListType>(ctx, self.ty)
            .is_some_and(|list| same_type(ctx, element, list.0));
        if !fits {
            return input_err_noloc!(
                "a tabulation of elements of type `{}` has type `{}`",
                spelled(ctx, element),
                spelled(ctx, self.ty)
            );
        }
        Ok(())
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamListTabulateAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamListTabulateAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { ty, ..self.clone() })
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        vec![self.count, self.element]
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        is_closed(ctx, self.count) && is_closed(ctx, self.element)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let (count, element) = (walk.param(self.count)?, walk.scoped_param(self.element)?);
        if (count, element) == (self.count, self.element) {
            Ok(key)
        } else {
            Self::get(ctx, count, element, walk.evaluation_context())
        }
    }

    fn rank(&self, _: &Context) -> u8 {
        15
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![param(self.count), param(self.element)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        let (count, element) = (printer.source(self.count), printer.source(self.element));
        write!(f, "param_list.tabulate({count}, [idx] {element})")
    }
}

/// `#kgen.param_list.concat`: the elements of each list of the list
/// `param_lists`, in order.
#[pliron_attr(
    name = "kgen.param_list_concat",
    format = "`<` $param_lists `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamListConcatAttr {
    pub param_lists: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for ParamListConcatAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let ty = self.param_lists.ty(ctx);
        let joined = dyn_cast::<ParamListType>(ctx, ty)
            .map(|lists| lists.0)
            .filter(|list| isa::<ParamListType>(ctx, *list));
        let Some(joined) = joined else {
            return input_err_noloc!(
                "a concatenation joins a value of type `{}`, not a list of lists",
                spelled(ctx, ty)
            );
        };
        if !same_type(ctx, self.ty, joined) {
            return input_err_noloc!(
                "a concatenation of lists of type `{}` has type `{}`",
                spelled(ctx, joined),
                spelled(ctx, self.ty)
            );
        }
        Ok(())
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamListConcatAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamListConcatAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    /// The list of lists has the list type `ty` for its elements'.
    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        let lists = ParamListType::get(ctx, ty).into();
        let param_lists = self.param_lists.retyped(ctx, lists);
        ParamKey::new(ctx, Self { param_lists, ty })
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        vec![self.param_lists]
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        is_closed(ctx, self.param_lists)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        // Each list is replaced where it stands: a constant one keeps the type
        // it has there, which a constant list of lists would not hold.
        if let Some(lists) = self.lists(ctx) {
            let replaced = replaced_each(lists, walk)?;
            return if replaced == *lists {
                Ok(key)
            } else {
                Self::get(ctx, &replaced)
            };
        }
        let param_lists = walk.param(self.param_lists)?;
        if param_lists == self.param_lists {
            return Ok(key);
        }
        let ty = walk.declared(self.ty)?;
        match elements(ctx, param_lists, walk.evaluation_context())? {
            Some(lists) => Self::get(ctx, &lists),
            None => Ok(ParamKey::new(ctx, Self { param_lists, ty })),
        }
    }

    fn rank(&self, _: &Context) -> u8 {
        16
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![param(self.param_lists)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        f.write_str("param_list.concat(")?;
        match self.lists(printer.ctx) {
            Some(lists) => write_parameters(f, printer, lists)?,
            None => write!(f, "*{}", printer.source(self.param_lists))?,
        }
        f.write_str(")")
    }
}

/// Each of `keys` with its parts replaced.
fn replaced_each(
    keys: &[ParamKey],
    walk: &mut dyn SubElementReplacer,
) -> std::result::Result<Vec<ParamKey>, ParamError> {
    keys.iter().map(|key| walk.param(*key)).collect()
}
