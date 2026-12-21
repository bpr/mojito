//! Upstream KGEN's struct value ops (`KGENOps.td`).
//!
//! They are `kgen.struct.create`, `kgen.struct.extract`,
//! `kgen.struct.concat`, and `kgen.struct.load_indirect`, spelled
//! `kgen.struct_create`, `kgen.struct_extract`, `kgen.struct_concat`, and
//! `kgen.struct_load_indirect` as Pliron's op names are identifiers.
//!
//! A literal struct is upstream's `!kgen.struct`, or, as a gap, a
//! `!lit.ref_pack`, read as the struct of its element references, which
//! `LowerLIT` makes a `!kgen.struct` of pointers ([`literal_struct`]). A
//! `kgen.struct_create` also builds a nominal `!lit.struct`, which
//! upstream lowers to its fields' `!kgen.struct` first
//! (`docs/notes/hlcf-dialect.md` §Aggregates). A template's struct over a
//! pack or a list still open is judged by the instance that closes it. A
//! nominal creation is judged against the `lit.struct_decl` its type
//! names, by the module's symbol-use verification
//! ([`verify_struct_creations`]).

use std::collections::HashMap;

use crate::mojito::IndexType;
use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
    SingleBlockRegionInterface,
};
use pliron::builtin::ops::ModuleOp;
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_ast::ast::InfixOp;
use mojito_checked::declarations::ImportedDeclarations;
use mojito_checked::declarations::struct_instance_in;
use mojito_mir::mir::fold as rules;
use mojito_mir::mir::verify::types_compatible;
use mojito_types::types::{
    Ty, TyKind, has_host_scalar_value, list_spread, literal_struct_elements, pack_spread,
    pointer_struct_pointees, storage_value_ty,
};

use super::constant::{
    Constant, ConstantAttr, constant_of, export_constant, replace_constant, set_constant,
};
use super::memory::ATTR_KEY_INDEX;
use super::types::{PointerType, StructType};
use crate::effects::{MemoryEffectsInterface, side_effects};
use crate::export::{ScalarForm, scalar_form};
use crate::fold::{FoldAdaptor, FoldInterface, FoldResult, Held, defined_by};
use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::new_op;
use crate::lit::structs::{StructDeclOp, StructFieldOp};
use crate::lit::types::{RefPackType, RefType, StructType as NominalStructType};
use crate::mojito::aggregate::{ATTR_KEY_MOJITO_INDEX_FORM, FieldGetOp};
use crate::mojito::lifecycle::ValueCopyOp;
use crate::pop::memory::accessible_as;
use crate::types::{ExportContext, export_type, import_type, read};

/// The elements of a literal struct type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiteralStruct {
    /// A `!kgen.struct`'s elements.
    Struct(Vec<TypeHandle>),
    /// A `!lit.ref_pack`'s referents, each element a reference to one.
    RefPack(Vec<TypeHandle>),
}

impl LiteralStruct {
    /// The types the struct holds: a `!kgen.struct`'s elements, or a
    /// reference pack's referents.
    pub fn types(&self) -> &[TypeHandle] {
        match self {
            Self::Struct(types) | Self::RefPack(types) => types,
        }
    }

    /// Whether `found` is element `index`'s value: the element, or a
    /// `!lit.ref` to the referent of a reference pack's.
    fn holds(&self, ctx: &Context, index: usize, found: TypeHandle) -> bool {
        let Some(element) = self.types().get(index) else {
            return false;
        };
        match self {
            Self::Struct(_) => accessible_as(ctx, found, *element),
            Self::RefPack(_) => read::<RefType>(ctx, found)
                .is_some_and(|reference| accessible_as(ctx, reference.referent, *element)),
        }
    }
}

/// The elements of `ty` when it is a literal struct.
pub fn literal_struct(ctx: &Context, ty: TypeHandle) -> Option<LiteralStruct> {
    read::<StructType>(ctx, ty)
        .map(|StructType(elements)| LiteralStruct::Struct(elements))
        .or_else(|| read::<RefPackType>(ctx, ty).map(|pack| LiteralStruct::RefPack(pack.elements)))
}

/// `kgen.struct.create`: a struct of its result type from one value per
/// element, in order. It is `Pure`.
#[pliron_op(
    name = "kgen.struct_create",
    format,
    interfaces = [NRegionsInterface<0>, NResultsInterface<1>, OneResultInterface]
)]
pub struct StructCreateOp;

impl StructCreateOp {
    /// The `result` built of `elements`.
    pub fn new(ctx: &mut Context, elements: Vec<Value>, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], elements, 0)
    }

    /// The comparison of two host scalars a `Bool` `dest` is created of,
    /// when nothing else reads it: an inlined `__bool__` of an `Int` is the
    /// `Bool` created of its `pop.cmp ne` mask. A creation a field read takes
    /// apart stays, since that read is the mask itself (a `pop.select`'s
    /// condition).
    fn host_comparison(
        self,
        ctx: &Context,
        adaptor: &FoldAdaptor<'_>,
        fields: &[Value],
        dest: &Ty,
    ) -> Option<Value> {
        let &[comparison] = fields else {
            return None;
        };
        if !dest.is_bool() || comparison.num_uses(ctx) != 1 {
            return None;
        }
        let op = comparison.defining_op()?;
        let ScalarForm::Binary(
            InfixOp::Eq | InfixOp::Ne | InfixOp::Lt | InfixOp::Le | InfixOp::Gt | InfixOp::Ge,
        ) = scalar_form(ctx, op)?
        else {
            return None;
        };
        let compared = adaptor.ty(ctx, op.deref(ctx).get_operand(0))?;
        let taken_apart = self
            .get_result(ctx)
            .uses(ctx)
            .iter()
            .any(|using| Operation::is_op::<FieldGetOp>(using.user_op(), ctx));
        (has_host_scalar_value(storage_value_ty(&compared).kind()) && !taken_apart)
            .then_some(comparison)
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for StructCreateOp {
    fn core_mnemonic(&self) -> &'static str {
        "struct.create"
    }
}

#[op_interface_impl]
impl SideEffects for StructCreateOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        side_effects(self.effects())
    }
}

/// `StructCreateOp::fold`: the constant its constant fields are, or the
/// container every field was read from in order (`foldTrivialStructCopy`).
/// As a gap, a `Bool` of a host scalar's comparison is the comparison,
/// which defines its `Bool` directly.
#[op_interface_impl]
impl FoldInterface for StructCreateOp {
    fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
        let fields: Vec<Value> = self.get_operation().deref(ctx).operands().collect();
        let dest = adaptor.ty(ctx, self.get_result(ctx))?;
        if let Some(fields) = adaptor.constants(ctx, &fields) {
            let fields = fields.iter().map(Held::operand).map(Some);
            if let Some(k) = rules::struct_create(fields, &dest, adaptor.declarations()) {
                return Some(FoldResult::Constant(k));
            }
        }
        self.host_comparison(ctx, adaptor, &fields, &dest)
            .map(FoldResult::RetypedOperand)
            .or_else(|| copied_container(ctx, adaptor, &fields, &dest).map(FoldResult::Operand))
    }
}

/// Upstream's `TypesMatchWith`: one operand per element of a closed
/// literal struct, each typed as its element (a reference to its referent
/// in a reference pack). A nominal `!lit.struct`'s fields are its
/// declaration's, which [`verify_struct_creations`] resolves.
impl Verify for StructCreateOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let result = self.result_type(ctx);
        let Some(literal) = literal_struct(ctx, result) else {
            if read::<NominalStructType>(ctx, result).is_some() {
                return Ok(());
            }
            return verify_err!(
                self.loc(ctx),
                "`kgen.struct_create` yields a `!kgen.struct`, a `!lit.ref_pack`, or a `!lit.struct`, not {}",
                result.disp(ctx)
            );
        };
        if is_open(ctx, literal.types()) {
            return Ok(());
        }
        let operands: Vec<_> = self.get_operation().deref(ctx).operands().collect();
        if operands.len() != literal.types().len() {
            return verify_err!(
                self.loc(ctx),
                "`kgen.struct_create` passes {} operands for {} elements",
                operands.len(),
                literal.types().len()
            );
        }
        for (index, operand) in operands.iter().enumerate() {
            let found = operand.get_type(ctx);
            if !literal.holds(ctx, index, found) {
                return verify_err!(
                    self.loc(ctx),
                    "`kgen.struct_create`'s operand {index} is a {}, not element {index} of {}",
                    found.disp(ctx),
                    result.disp(ctx)
                );
            }
        }
        Ok(())
    }
}

/// `kgen.struct.extract`: element `index` of its literal struct operand.
/// The index is upstream's `index`-typed attribute, a closed constant or a
/// parameter expression a template's instance closes; MIR's constant form
/// beyond the value is the `mojito_index_form` gap. It is `Pure`.
#[pliron_op(
    name = "kgen.struct_extract",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct StructExtractOp;

impl StructExtractOp {
    /// Element `index` of `container`, typed `result`.
    pub fn new(ctx: &mut Context, container: Value, index: Constant, result: TypeHandle) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![container], 0);
        set_constant(
            ctx,
            op.get_operation(),
            &ATTR_KEY_INDEX,
            &ATTR_KEY_MOJITO_INDEX_FORM,
            index,
        );
        op
    }

    /// The element index and its form gap.
    pub fn index(&self, ctx: &Context) -> Option<Constant> {
        constant_of(
            ctx,
            self.get_operation(),
            &ATTR_KEY_INDEX,
            &ATTR_KEY_MOJITO_INDEX_FORM,
        )
    }

    /// Replace the element index, as an instance closes it.
    pub fn set_index(&self, ctx: &Context, index: Constant) {
        replace_constant(
            ctx,
            self.get_operation(),
            &ATTR_KEY_INDEX,
            &ATTR_KEY_MOJITO_INDEX_FORM,
            index,
        );
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for StructExtractOp {
    fn core_mnemonic(&self) -> &'static str {
        "struct.extract"
    }
}

#[op_interface_impl]
impl SideEffects for StructExtractOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        side_effects(self.effects())
    }
}

/// `StructExtractOp::fold`: the element of a created literal struct. A copy
/// of a reference pack, or of the struct of pointers it lowers to, holds its
/// references.
#[op_interface_impl]
impl FoldInterface for StructExtractOp {
    fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
        let index = adaptor
            .attribute(ctx, &self.index(ctx)?)?
            .index_attribute()?;
        let mut container = self.get_operand(ctx);
        while let Some(copy) = defined_by::<ValueCopyOp>(ctx, container) {
            container = copy.get_operand(ctx);
            let ty = adaptor.ty(ctx, container)?;
            if !matches!(ty.kind(), TyKind::LitRefPack { .. })
                && pointer_struct_pointees(&ty).is_none()
            {
                return None;
            }
        }
        let created = defined_by::<StructCreateOp>(ctx, container)?;
        literal_struct_elements(&adaptor.ty(ctx, container)?)?;
        let created = created.get_operation().deref(ctx);
        let element = created.operands().nth(usize::try_from(index).ok()?)?;
        adaptor.forward(ctx, element)
    }
}

/// Upstream's verifier: the operand is a literal struct, the index an
/// `index` (or MIR's `Int`) ([`index_value`]), and a known
/// index into a closed struct is in bounds and yields its element (a
/// reference to its referent, through a reference pack, as MIR's
/// `verify_struct_extract` compares references by referent).
impl Verify for StructExtractOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let container = self.get_operand(ctx).get_type(ctx);
        let Some(literal) = literal_struct(ctx, container) else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.struct_extract` expects a `!kgen.struct` or a `!lit.ref_pack` operand, not {}",
                container.disp(ctx)
            );
        };
        let Some(at) = index_value(self, ctx, self.index(ctx))? else {
            return Ok(());
        };
        if is_open(ctx, literal.types()) {
            return Ok(());
        }
        let count = literal.types().len();
        let Some(at) = usize::try_from(at).ok().filter(|at| *at < count) else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.struct_extract`'s index {at} is out of bounds for struct with {count} elements"
            );
        };
        let result = self.result_type(ctx);
        if !literal.holds(ctx, at, result) {
            return verify_err!(
                self.loc(ctx),
                "`kgen.struct_extract`'s result {} is not element {at} of {}",
                result.disp(ctx),
                container.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `kgen.struct.concat`: the struct of its operands' elements, in order.
/// It is `Pure`.
#[pliron_op(
    name = "kgen.struct_concat",
    format,
    interfaces = [NRegionsInterface<0>, NResultsInterface<1>, OneResultInterface]
)]
pub struct StructConcatOp;

impl StructConcatOp {
    /// The concatenation of `structs`, typed `result`.
    pub fn new(ctx: &mut Context, structs: Vec<Value>, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], structs, 0)
    }
}

/// Upstream's op is `Pure`; MIR's `kgen.struct.concat` has no core row,
/// as the elaborator expands it.
#[op_interface_impl]
impl SideEffects for StructConcatOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        false
    }
}

/// Upstream's verifier: one or more literal struct operands into a
/// literal struct whose elements, when every list is closed, are theirs
/// in order.
impl Verify for StructConcatOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let result = self.result_type(ctx);
        let Some(concatenated) = literal_struct(ctx, result) else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.struct_concat` yields a `!kgen.struct` or a `!lit.ref_pack`, not {}",
                result.disp(ctx)
            );
        };
        let operands: Vec<_> = self.get_operation().deref(ctx).operands().collect();
        if operands.is_empty() {
            return verify_err!(
                self.loc(ctx),
                "`kgen.struct_concat` concatenates one or more structs"
            );
        }
        let mut open = is_open(ctx, concatenated.types());
        let mut elements = Some(Vec::new());
        for (index, operand) in operands.iter().enumerate() {
            let ty = operand.get_type(ctx);
            let Some(literal) = literal_struct(ctx, ty) else {
                return verify_err!(
                    self.loc(ctx),
                    "`kgen.struct_concat`'s operand {index} is a {}, not a literal struct",
                    ty.disp(ctx)
                );
            };
            open |= is_open(ctx, literal.types());
            elements = elements
                .zip(value_elements(ctx, ty))
                .map(|(mut elements, more)| {
                    elements.extend(more);
                    elements
                });
        }
        let (false, Some(elements), Some(expected)) = (open, elements, value_elements(ctx, result))
        else {
            return Ok(());
        };
        let agree = expected.len() == elements.len()
            && expected
                .iter()
                .zip(&elements)
                .all(|(expected, found)| mojito_mir::mir::verify::accessible_as(found, expected));
        if !agree {
            return verify_err!(
                self.loc(ctx),
                "`kgen.struct_concat`'s result {} is not its operands' elements in order",
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `kgen.struct.load_indirect`: the struct of the values each
/// `!kgen.pointer` of its operand addresses. It is `Pure`, as upstream
/// declares it.
#[pliron_op(
    name = "kgen.struct_load_indirect",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct StructLoadIndirectOp;

impl StructLoadIndirectOp {
    /// The values `pack`'s pointers address, typed `result`.
    pub fn new(ctx: &mut Context, pack: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![pack], 0)
    }
}

/// Upstream's op is `Pure`; MIR's `kgen.struct.load_indirect` has no core
/// row, as the elaborator expands it.
#[op_interface_impl]
impl SideEffects for StructLoadIndirectOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        false
    }
}

/// Upstream's `inferReturnTypes`: a `!kgen.struct` of `!kgen.pointer`s
/// yields the `!kgen.struct` of their elements. A struct over a list
/// still open yields a `!kgen.struct` the instance closes.
impl Verify for StructLoadIndirectOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let pack = self.get_operand(ctx).get_type(ctx);
        let result = self.result_type(ctx);
        let (Some(StructType(pointers)), Some(StructType(loaded))) = (
            read::<StructType>(ctx, pack),
            read::<StructType>(ctx, result),
        ) else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.struct_load_indirect` loads a `!kgen.struct` into a `!kgen.struct`, not {} into {}",
                pack.disp(ctx),
                result.disp(ctx)
            );
        };
        if is_open(ctx, &pointers) {
            return Ok(());
        }
        let Some(pointees) = pointers
            .iter()
            .map(|pointer| read::<PointerType>(ctx, *pointer).map(|pointer| pointer.element))
            .collect::<Option<Vec<_>>>()
        else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.struct_load_indirect`'s operand {} is not a `!kgen.struct` of `!kgen.pointer`s",
                pack.disp(ctx)
            );
        };
        let agree = pointees.len() == loaded.len()
            && pointees
                .iter()
                .zip(&loaded)
                .all(|(pointee, found)| accessible_as(ctx, *found, *pointee));
        if !agree {
            return verify_err!(
                self.loc(ctx),
                "`kgen.struct_load_indirect`'s result {} is not the struct of its operand's pointees",
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

/// The value of `op`'s `index` constant: upstream's `AttrOfType<Index>`
/// (or MIR's `Int`, as `kgen.source_loc`'s count is), `None` while a
/// template's parameter leaves it open.
pub(crate) fn index_value(
    op: &dyn Op,
    ctx: &Context,
    index: Option<Constant>,
) -> Result<Option<i64>> {
    let name = op_name(ctx, op.get_operation());
    let Some(ConstantAttr::Param(attr)) = index.as_ref().map(|index| &index.value) else {
        return verify_err!(op.loc(ctx), "`{name}` carries a `kgen.param_expr` `index`");
    };
    let ty = pliron::builtin::attr_interfaces::TypedAttrInterface::get_type(attr, ctx);
    if !is_index(ctx, ty)? {
        return verify_err!(
            op.loc(ctx),
            "`{name}`'s `index` is an `index`, not {}",
            ty.disp(ctx)
        );
    }
    Ok(index
        .and_then(|index| export_constant(ctx, &ExportContext::default(), &index).ok())
        .and_then(|index| index.index_attribute()))
}

/// Check each `kgen.struct_create` of a nominal `!lit.struct` beneath
/// `module` against the declaration its type names.
///
/// MLIR's symbol-use verification resolves the symbol, and MIR's
/// `verify_struct_creation` judges the creation: one operand per field,
/// and, for a concrete instance, each operand of its field's type
/// (`types_compatible`). The declaration is a closed instance's own or
/// else its template's ([`struct_instance_in`]): a `lit.struct_decl` of
/// the module, or else a struct of the `package` it links, read as MIR's
/// verifier reads it through `Declarations::imported`.
pub fn verify_struct_creations(
    ctx: &Context,
    module: ModuleOp,
    package: Option<&ImportedDeclarations>,
) -> Result<()> {
    let mut declared = HashMap::new();
    for structure in module
        .get_body(ctx, 0)
        .deref(ctx)
        .iter(ctx)
        .filter_map(|op| Operation::get_op::<StructDeclOp>(op, ctx))
    {
        if let Some(symbol) = structure.symbol(ctx) {
            declared
                .entry(symbol)
                .or_insert_with(|| struct_fields(ctx, structure));
        }
    }
    let mut creations = Vec::new();
    nominal_creations(ctx, module.get_operation(), &mut creations);
    creations
        .into_iter()
        .try_for_each(|create| verify_nominal_creation(ctx, create, &declared, package))
}

/// Whether `elements` is a list still open: one pack spread, or one list
/// computed from packs, as MIR's verifier reads one
/// (`mojito_types::types::pack_spread`, `list_spread`).
fn is_open(ctx: &Context, elements: &[TypeHandle]) -> bool {
    let [element] = elements else {
        return false;
    };
    export_type(ctx, &ExportContext::default(), *element).is_ok_and(|element| {
        pack_spread(std::slice::from_ref(&element)).is_some() || list_spread(&element).is_some()
    })
}

/// The values a literal struct of type `ty` holds, as MIR types: a
/// `!kgen.struct`'s elements, or a reference to each referent of a
/// reference pack (`mojito_types::types::literal_struct_elements`).
fn value_elements(ctx: &Context, ty: TypeHandle) -> Option<Vec<Ty>> {
    export_type(ctx, &ExportContext::default(), ty)
        .ok()
        .as_ref()
        .and_then(literal_struct_elements)
}

/// Whether `ty` is upstream's `index`, or MIR's `Int`.
fn is_index(ctx: &Context, ty: TypeHandle) -> Result<bool> {
    Ok(ty.deref(ctx).is::<IndexType>() || ty == import_type(ctx, &Ty::int())?)
}

/// The field types of `structure`, in order.
fn struct_fields(ctx: &Context, structure: StructDeclOp) -> Vec<TypeHandle> {
    structure
        .body(ctx)
        .deref(ctx)
        .iter(ctx)
        .filter_map(|inner| Operation::get_op::<StructFieldOp>(inner, ctx))
        .filter_map(|field| field.field(ctx).map(|(_, ty)| ty))
        .collect()
}

/// Each `kgen.struct_create` of a nominal `!lit.struct` beneath `op`,
/// itself included.
fn nominal_creations(ctx: &Context, op: Ptr<Operation>, out: &mut Vec<StructCreateOp>) {
    if let Some(create) = Operation::get_op::<StructCreateOp>(op, ctx)
        && read::<NominalStructType>(ctx, create.result_type(ctx)).is_some()
    {
        out.push(create);
    }
    for region in op.deref(ctx).regions() {
        for block in region.deref(ctx).iter(ctx) {
            for inner in block.deref(ctx).iter(ctx) {
                nominal_creations(ctx, inner, out);
            }
        }
    }
}

/// The port of MIR's `verify_struct_creation` for the nominal `create`,
/// its module's declarations' fields `declared` by MIR symbol, and its
/// linked `package`'s read when the module declares none.
fn verify_nominal_creation(
    ctx: &Context,
    create: StructCreateOp,
    declared: &HashMap<String, Vec<TypeHandle>>,
    package: Option<&ImportedDeclarations>,
) -> Result<()> {
    let params = ExportContext::default();
    let ty = export_type(ctx, &params, create.result_type(ctx))?;
    let (count, concrete) = if let Some((fields, arguments)) =
        struct_instance_in(&ty, |name| declared.get(name))
    {
        let concrete = arguments
            .is_empty()
            .then(|| {
                fields
                    .iter()
                    .map(|field| export_type(ctx, &params, *field))
                    .collect::<Result<Vec<_>>>()
            })
            .transpose()?;
        (fields.len(), concrete)
    } else if let Some((declaration, arguments)) =
        package.and_then(|package| struct_instance_in(&ty, |name| package.structure(name)))
    {
        let concrete = arguments.is_empty().then(|| {
            declaration
                .fields
                .iter()
                .map(|(_, field)| field.clone())
                .collect()
        });
        (declaration.fields.len(), concrete)
    } else {
        return verify_err!(
            create.loc(ctx),
            "`kgen.struct_create` builds `{ty}`, which neither the module nor a package it links declares"
        );
    };
    let operands: Vec<_> = create.get_operation().deref(ctx).operands().collect();
    if operands.len() != count {
        return verify_err!(
            create.loc(ctx),
            "`kgen.struct_create` passes {} operands for the {count} fields of `{ty}`",
            operands.len()
        );
    }
    let Some(fields) = concrete else {
        return Ok(());
    };
    for (index, (operand, field)) in operands.iter().zip(&fields).enumerate() {
        let found = operand.get_type(ctx);
        if !types_compatible(&export_type(ctx, &params, found)?, field) {
            return verify_err!(
                create.loc(ctx),
                "`kgen.struct_create`'s operand {index} is a {}, not field {index} of `{ty}`",
                found.disp(ctx)
            );
        }
    }
    Ok(())
}

/// The `dest` whose every field, read from it in order, `fields` are.
///
/// A register-passable trivial container is one value however often it is
/// read. Any other folds only when those reads, each read once, are its only
/// readers, since a reader may consume it.
fn copied_container(
    ctx: &Context,
    adaptor: &FoldAdaptor<'_>,
    fields: &[Value],
    dest: &Ty,
) -> Option<Value> {
    let container = defined_by::<FieldGetOp>(ctx, *fields.first()?)?.get_operand(ctx);
    let declarations = adaptor.declarations();
    if adaptor.ty(ctx, container).as_ref() != Some(dest) {
        return None;
    }
    let identity = declarations.copy_is_identity(dest);
    let in_order = fields.iter().enumerate().all(|(index, field)| {
        (identity || field.num_uses(ctx) == 1)
            && defined_by::<FieldGetOp>(ctx, *field).is_some_and(|read| {
                read.get_operand(ctx) == container
                    && read
                        .field(ctx)
                        .and_then(|name| declarations.field_position(dest, &name))
                        == Some(index)
            })
    });
    (in_order && (identity || container.num_uses(ctx) == fields.len())).then_some(container)
}

#[cfg(test)]
mod tests;
