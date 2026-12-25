//! The destroy and the copy of storage whose type names no lifecycle
//! member yet runs code (`Variant` storage), written in place as the
//! members its parts run.
//!
//! [`mojito_ir::storage_parts`] decides what they run, and the elaborator
//! writes each site here once its instance names its members. The ops are
//! those upstream's library code makes: `_DefaultVariantStorage.__deinit__`
//! tests the discriminant against each alternative and destroys the active
//! payload through its pointer ([`destroy_storage`]), and its
//! `__init__(copy=)` copies the active payload under the same tests
//! ([`copy_storage`]). The gap is the bundled `Variant`'s intrinsic storage
//! (R3206).

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::{OneOpdInterface, OneResultInterface};
use pliron::context::{Context, Ptr};
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_ir::storage_parts::{DestroyedPart, Destruction};
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind};

use crate::hlcf::ops::{IfOp, YieldOp};
use crate::import::pointer_conversion;
use crate::kgen::call::{CallOp, CallParamOp, RaiseEdgeInterface};
use crate::kgen::memory::{GepIndex, StructGepOp};
use crate::kgen::variant::VariantIsOp;
use crate::location::value_location;
use crate::mojito::lifecycle::ValueCopyOp;
use crate::mojito::variant::VariantCopyOp;
use crate::pop::memory::LoadOp;
use crate::pop::variant::VariantBitcastOp;
use crate::rewriter::PatternRewriter;
use crate::transforms::lifecycle_calls::{member_symbol, plain_gap};
use crate::types::import_type;

/// Write the destroy `call`, of storage of type `element` through the
/// reference it passes, as the `destruction` its parts run, and erase it.
///
/// `call` is a `kgen.call_param` of `Deinitable.__deinit__`'s witness whose
/// result nothing reads. Each destructor call made is given beside the
/// instance it names, in order.
///
/// # Errors
///
/// When the call passes no reference, or a type does not import.
pub fn destroy_storage(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    call: CallParamOp,
    (element, destruction): (&Ty, &Destruction),
) -> Result<Vec<(CallOp, SymbolRef)>> {
    let site = call.get_operation();
    let Some(reference) = call
        .call_operands(ctx)
        .and_then(|operands| operands.leading)
    else {
        return pliron::input_err_noloc!("a destroy witness call without its reference");
    };
    let mut parts = PartWriter {
        rewriter,
        site,
        span: Location::Unknown,
        calls: Vec::new(),
    };
    if *destruction != Destruction::Nothing {
        let pointer = pointer_to(ctx, element)?;
        let address = pointer_conversion(ctx, reference, pointer);
        let address = parts.define(ctx, Place::Site, address);
        parts.destroy(ctx, Place::Site, address, (element, destruction))?;
    }
    let calls = parts.calls;
    Operation::erase(site, ctx);
    Ok(calls)
}

/// Write `copy`, of `Variant` storage, as a `kgen.variant.is` switch and
/// erase it.
///
/// Its arm per alternative copies its payload by the entry of
/// `constructors`, the last alternative taking the fall-through, which
/// upstream's loop over the alternatives leaves unreachable. Each value made
/// takes the span of the copy's result.
///
/// # Errors
///
/// When a type does not import.
pub fn copy_storage(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    copy: ValueCopyOp,
    constructors: &[Option<SymbolRef>],
) -> Result<()> {
    let site = copy.get_operation();
    let result = copy.get_result(ctx);
    let switch = CopySwitch {
        storage: copy.get_operand(ctx),
        ty: result.get_type(ctx),
        constructors,
    };
    let mut parts = PartWriter {
        span: value_location(ctx, result),
        rewriter,
        site,
        calls: Vec::new(),
    };
    let copied = parts.copy_from(ctx, Place::Site, &switch, 0)?;
    parts.rewriter.replace_result(ctx, site, result, copied);
    copied.insert_before(ctx, site);
    Operation::erase(site, ctx);
    Ok(())
}

/// Where a [`PartWriter`] puts an op.
#[derive(Clone, Copy)]
enum Place {
    /// Before the site the ops stand for.
    Site,
    /// At the end of an arm it is filling.
    Arm(Ptr<BasicBlock>),
}

/// What writes the ops standing for `site`, each at its location and each
/// value spanned as `span`.
struct PartWriter<'w, 'a> {
    rewriter: &'w mut PatternRewriter<'a>,
    site: Ptr<Operation>,
    span: Location,
    /// Each destructor call made, beside the instance it names.
    calls: Vec<(CallOp, SymbolRef)>,
}

/// The copy of `storage`, of type `ty`, by the constructor of each of its
/// alternatives.
struct CopySwitch<'c> {
    storage: Value,
    ty: TypeHandle,
    constructors: &'c [Option<SymbolRef>],
}

impl PartWriter<'_, '_> {
    /// Put `op` at `place`, its one result named.
    fn define(&mut self, ctx: &Context, place: Place, op: Ptr<Operation>) -> Value {
        let value = self
            .rewriter
            .define_spanned(ctx, self.site, op, self.span.clone());
        self.insert(ctx, place, op);
        value
    }

    fn insert(&self, ctx: &Context, place: Place, op: Ptr<Operation>) {
        match place {
            Place::Site => op.insert_before(ctx, self.site),
            Place::Arm(arm) => op.insert_at_back(arm, ctx),
        }
    }

    /// Write the `destruction` of the `ty` at the `!kgen.pointer`
    /// `address`, at `place`.
    fn destroy(
        &mut self,
        ctx: &mut Context,
        place: Place,
        address: Value,
        (ty, destruction): (&Ty, &Destruction),
    ) -> Result<()> {
        match destruction {
            Destruction::Nothing => Ok(()),
            Destruction::Call {
                destructor,
                reading,
            } => {
                let reference = import_type(ctx, &mutable_reference(ty))?;
                let reference = pointer_conversion(ctx, address, reference);
                let mut receiver = self.define(ctx, place, reference);
                if *reading {
                    let ty = import_type(ctx, ty)?;
                    let load = LoadOp::new(ctx, receiver, ty).get_operation();
                    receiver = self.define(ctx, place, load);
                }
                let none = import_type(ctx, &Ty::none())?;
                let callee = member_symbol(ctx, destructor.as_str());
                let call = CallOp::new(ctx, callee, plain_gap(), vec![receiver], vec![none]);
                self.define(ctx, place, call.get_operation());
                self.calls.push((call, destructor.clone()));
                Ok(())
            }
            Destruction::Elements(parts) => parts.iter().try_for_each(|part| {
                let pointer = pointer_to(ctx, &part.ty)?;
                let gep = StructGepOp::new(ctx, address, index(part), pointer).get_operation();
                let element = self.define(ctx, place, gep);
                self.destroy(ctx, place, element, (&part.ty, &part.destruction))
            }),
            Destruction::Alternatives(parts) => {
                let storage = import_type(ctx, ty)?;
                let load = LoadOp::new(ctx, address, storage).get_operation();
                let storage = self.define(ctx, place, load);
                parts
                    .iter()
                    .try_for_each(|part| self.destroy_payload(ctx, place, (address, storage), part))
            }
        }
    }

    /// Write the destroy of the payload `part` of the `Variant` `storage`,
    /// read from `address`, under a test that the storage holds it.
    fn destroy_payload(
        &mut self,
        ctx: &mut Context,
        place: Place,
        (address, storage): (Value, Value),
        part: &DestroyedPart,
    ) -> Result<()> {
        let holds = self.holds(ctx, place, storage, index(part))?;
        let test = IfOp::new(ctx, holds, Vec::new(), 0).get_operation();
        self.rewriter.locate_at(ctx, self.site, test);
        self.insert(ctx, place, test);
        let arm = new_arm(ctx, test, 0);
        let pointer = pointer_to(ctx, &part.ty)?;
        let payload = VariantBitcastOp::new(ctx, address, index(part), pointer).get_operation();
        let payload = self.define(ctx, Place::Arm(arm), payload);
        self.destroy(ctx, Place::Arm(arm), payload, (&part.ty, &part.destruction))?;
        self.yield_from(ctx, arm, Vec::new());
        let otherwise = new_arm(ctx, test, 1);
        self.yield_from(ctx, otherwise, Vec::new());
        Ok(())
    }

    /// The op whose result is the copy `switch` makes when its storage
    /// holds an alternative from `first` on, left unlinked: the copy of the
    /// last alternative's payload, or an `hlcf.if` on whether the storage
    /// holds `first`, whose test goes to `place`.
    fn copy_from(
        &mut self,
        ctx: &mut Context,
        place: Place,
        switch: &CopySwitch<'_>,
        first: usize,
    ) -> Result<Ptr<Operation>> {
        let payload_copy = |ctx: &mut Context| {
            let constructor = switch.constructors[first]
                .as_ref()
                .map(|constructor| member_symbol(ctx, constructor.as_str()));
            let index = GepIndex::Known(first as u64);
            VariantCopyOp::new(ctx, switch.storage, index, constructor, switch.ty).get_operation()
        };
        if first + 1 >= switch.constructors.len() {
            return Ok(payload_copy(ctx));
        }
        let holds = self.holds(ctx, place, switch.storage, GepIndex::Known(first as u64))?;
        let test = IfOp::new(ctx, holds, vec![switch.ty], 0).get_operation();
        let arm = new_arm(ctx, test, 0);
        let copied = payload_copy(ctx);
        let copied = self.define(ctx, Place::Arm(arm), copied);
        self.yield_from(ctx, arm, vec![copied]);
        let otherwise = new_arm(ctx, test, 1);
        let rest = self.copy_from(ctx, Place::Arm(otherwise), switch, first + 1)?;
        let rest = self.define(ctx, Place::Arm(otherwise), rest);
        self.yield_from(ctx, otherwise, vec![rest]);
        Ok(test)
    }

    /// Whether the `Variant` `storage` holds alternative `index`.
    fn holds(
        &mut self,
        ctx: &mut Context,
        place: Place,
        storage: Value,
        index: GepIndex,
    ) -> Result<Value> {
        let bool = import_type(ctx, &Ty::bool())?;
        let test = VariantIsOp::new(ctx, storage, index, bool).get_operation();
        Ok(self.define(ctx, place, test))
    }

    /// End `arm` in an `hlcf.yield` of `values`.
    fn yield_from(&self, ctx: &mut Context, arm: Ptr<BasicBlock>, values: Vec<Value>) {
        let exit = self.rewriter.terminator::<YieldOp>(ctx, self.site, values);
        exit.insert_at_back(arm, ctx);
    }
}

/// The block of region `index` of `op`, made empty.
fn new_arm(ctx: &mut Context, op: Ptr<Operation>, index: usize) -> Ptr<BasicBlock> {
    let arm = BasicBlock::new(ctx, None, Vec::new());
    arm.insert_at_back(op.deref(ctx).get_region(index), ctx);
    arm
}

/// The index attribute of `part`.
const fn index(part: &DestroyedPart) -> GepIndex {
    GepIndex::Known(part.index as u64)
}

/// The `!kgen.pointer` type of the address of a `ty`.
fn pointer_to(ctx: &Context, ty: &Ty) -> Result<TypeHandle> {
    import_type(
        ctx,
        &Ty::kgen_pointer(ty.clone(), AddressSpaceSlot::GENERIC),
    )
}

/// An untracked mutable reference to a `ty`, which its destructor consumes.
fn mutable_reference(ty: &Ty) -> Ty {
    TyKind::Ref(RefTy {
        referent: ty.clone(),
        origin: Origin::Untracked { mutable: true },
        mutability: Mutability::Mutable,
        address_space: AddressSpaceSlot::GENERIC,
    })
    .into()
}
