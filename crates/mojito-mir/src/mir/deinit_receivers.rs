//! A `deinit` call's receiver as the operand the call consumes.
//!
//! Upstream's destructor call consumes the dead value: a memory-only one's
//! address, which a mutable reference to its storage carries
//! ([`consumed_place_handle`]), and a register-passable one's owned value
//! moved out of its storage. MIR text before schema 1.200 names the
//! consumed storage by the call's receiver place instead, which the reader
//! upgrades ([`upgrade_deinit_receivers`]).

use super::legacy_places::{LegacyCursor, LegacyOperandTables};
use super::{MirBlock, MirFunction, MirInstr, MirPlace, fresh_register, instruction_regions_mut};
use mojito_types::types::{Ty, TyKind};

/// Pass the receiver of every `deinit`-receiver call of `functions` that
/// names its consumed storage by its receiver place, as MIR text before
/// schema 1.200 does and the reader keeps in `legacy`, as the operand
/// upstream's call consumes.
///
/// A memory-only receiver becomes a mutable `ref.make` of the storage, and
/// a register-passable one the owned value moved out of it
/// ([`MirInstr::take_place`]). The load defining the receiver becomes that
/// operand; where none precedes the call in its block, a fresh one does.
pub fn upgrade_deinit_receivers(
    functions: &mut [(String, MirFunction)],
    declarations: &super::MirDeclarations,
    legacy: &LegacyOperandTables,
) {
    for (index, (_, function)) in functions.iter_mut().enumerate() {
        let mut body = std::mem::take(&mut function.body);
        upgrade_deinit_receivers_in(&mut body, function, declarations, &mut legacy.cursor(index));
        function.body = body;
    }
}

/// The type of the mutable reference a `deinit` call consumes `place`,
/// of type `ty`, through; `binds_root` says whether its root is a `ref`
/// binding.
pub fn consumed_place_handle(place: &MirPlace, binds_root: bool, ty: Ty) -> Ty {
    super::mir_place_handle_ty(
        place,
        binds_root,
        Some(mojito_types::origin::Mutability::Mutable),
    )
    .unwrap_or_else(|| {
        TyKind::Ref(mojito_types::origin::RefTy {
            referent: ty,
            origin: mojito_types::origin::Origin::Untracked { mutable: true },
            mutability: mojito_types::origin::Mutability::Mutable,
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        })
        .into()
    })
}

/// [`upgrade_deinit_receivers`] over `block` and its regions.
fn upgrade_deinit_receivers_in(
    block: &mut MirBlock,
    function: &mut MirFunction,
    declarations: &super::MirDeclarations,
    cursor: &mut LegacyCursor<'_>,
) {
    let mut index = 0;
    while index < block.instrs.len() {
        for region in instruction_regions_mut(&mut block.instrs[index]) {
            upgrade_deinit_receivers_in(region, function, declarations, cursor);
        }
        let instruction = &block.instrs[index];
        let place = cursor
            .visit(instruction)
            .filter(|_| instruction.deinit_receiver())
            .and_then(|places| places.receiver.clone());
        let (Some(place), MirInstr::MethodCall { recv, .. }) = (place, &instruction.instr) else {
            index += 1;
            continue;
        };
        let register = *recv;
        let ty = place
            .ty
            .clone()
            .or_else(|| function.reg_types.get(&register.0).cloned());
        let register_passable = ty
            .as_ref()
            .is_some_and(|ty| declarations.register_passable(ty));
        let loaded = block.instrs[..index].iter().rposition(|instruction| {
            matches!(
                &**instruction,
                MirInstr::LoadPlace { dest, place: read }
                    if *dest == register
                        && super::call_addresses::same_storage(read, &place)
                        && read.through == place.through
            )
        });
        let receiver = match (loaded, register_passable) {
            (Some(at), true) => {
                *block.instrs[at] = MirInstr::take_place(register, place);
                register
            }
            (Some(at), false) => {
                let handle = consumed_place_handle(
                    &place,
                    function.binds_reference(place.root),
                    ty.unwrap_or_else(Ty::error),
                );
                function.reg_types.insert(register.0, handle);
                *block.instrs[at] = MirInstr::MakeRef {
                    dest: register,
                    place,
                };
                register
            }
            (None, true) => {
                let taken = fresh_register(function, ty.unwrap_or_else(Ty::error), None);
                block
                    .instrs
                    .insert(index, MirInstr::take_place(taken, place).into());
                index += 1;
                taken
            }
            (None, false) => {
                let handle = consumed_place_handle(
                    &place,
                    function.binds_reference(place.root),
                    ty.unwrap_or_else(Ty::error),
                );
                let address = fresh_register(function, handle, None);
                block.instrs.insert(
                    index,
                    MirInstr::MakeRef {
                        dest: address,
                        place,
                    }
                    .into(),
                );
                index += 1;
                address
            }
        };
        if let MirInstr::MethodCall { recv, .. } = &mut *block.instrs[index] {
            *recv = receiver;
        }
        index += 1;
    }
}
