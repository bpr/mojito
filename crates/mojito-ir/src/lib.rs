//! What the dialects ask of the native layout, below them until the layout
//! itself is theirs: whether upstream's `LowerArgConventions` keeps an owned
//! argument in memory ([`owned_in_memory`]), and the struct fields a layout is
//! computed over ([`struct_field_index`], [`struct_field_index_reaching`],
//! [`reached_struct_fields`]).

use mojito_checked::declarations::Declarations;
use mojito_types::types::{Ty, TyKind};
use std::collections::HashSet;

/// Whether an owned (`var`) argument of type `ty` stays behind its address
/// once upstream's `LowerArgConventions` has lowered it.
///
/// Upstream's caller passes every owned argument `owned_in_mem`, and
/// `LowerArgConventions` lowers it to a register only for a
/// register-passable type whose store size on the target is at most
/// `MEM_TO_REG_SIZE_LIMIT`. So it does for a memory-only type, and for a
/// register-passable one over that size, where `lowerPointerType` keeps
/// the `owned_in_mem` pointer the caller's temporary passes. A collector's
/// pack is upstream's `VariadicPack`, a register-passable struct of one
/// `!lit.ref.pack`, so it is passed as its value.
///
/// The size is the native layout's on the one supported target triple. A
/// register-passable type no layout closes (a type parameter bound by
/// `RegisterPassable`, before elaboration) is passed as its value until an
/// instance closes it.
#[must_use]
pub fn owned_in_memory(ty: &Ty, declarations: &Declarations) -> bool {
    if matches!(
        ty.kind(),
        TyKind::Ref(_) | TyKind::VariadicPack(_) | TyKind::RuntimePack(_)
    ) || mojito_types::types::variadic_pack_owned(ty.kind()).is_some()
    {
        return false;
    }
    if !declarations.register_passable(ty) {
        return true;
    }
    let target = mojito_native_core::target::NativeTarget::new(
        mojito_native_core::target::Triple::X86_64UnknownLinuxGnu,
    );
    let structs = struct_field_index_reaching(declarations, ty);
    mojito_native_core::layout::LayoutCx {
        target: &target,
        structs: &structs,
    }
    .layout_of(ty)
    .is_ok_and(|layout| layout.size > MEM_TO_REG_SIZE_LIMIT)
}

/// The native layout's struct-field index: each declared struct's field
/// types, by its name.
pub fn struct_field_index(
    declarations: &Declarations,
) -> mojito_native_core::layout::StructFieldIndex {
    let mut index = mojito_native_core::layout::StructFieldIndex::default();
    for declaration in &declarations.structs {
        index.insert(
            declaration.name.clone(),
            declaration
                .fields
                .iter()
                .map(|(_, ty)| ty.clone())
                .collect(),
        );
    }
    index
}

/// [`struct_field_index`] over the structs `ty` reaches, each looked up in
/// `declarations`.
pub fn struct_field_index_reaching(
    declarations: &Declarations,
    ty: &Ty,
) -> mojito_native_core::layout::StructFieldIndex {
    let mut index = mojito_native_core::layout::StructFieldIndex::default();
    for (name, fields) in reached_struct_fields(ty, |name| {
        declarations.structure(name).map(|declaration| {
            declaration
                .fields
                .iter()
                .map(|(_, ty)| ty.clone())
                .collect()
        })
    }) {
        index.insert(name, fields);
    }
    index
}

/// Each struct `ty` reaches through its own structure and its structs'
/// field types, beside those field types as `fields` gives them. A struct
/// `fields` does not know ends the walk there.
pub fn reached_struct_fields(
    ty: &Ty,
    mut fields: impl FnMut(&str) -> Option<Vec<Ty>>,
) -> Vec<(String, Vec<Ty>)> {
    let mut reached = Vec::new();
    let mut seen = HashSet::new();
    let mut pending = vec![ty.clone()];
    while let Some(ty) = pending.pop() {
        let named = std::cell::RefCell::new(Vec::new());
        mojito_types::types::mentions(&ty, &|nested| {
            if let Some((name, _)) = nested.kind().as_non_simd_struct() {
                named.borrow_mut().push(name.to_string());
            }
            false
        });
        for name in named.into_inner() {
            if seen.insert(name.clone())
                && let Some(types) = fields(&name)
            {
                pending.extend(types.iter().cloned());
                reached.push((name, types));
            }
        }
    }
    reached
}

/// The store size, in bytes, up to which upstream's `LowerArgConventions`
/// passes an owned argument in a register: its `mem-to-reg-size-limit`
/// option (`maxInlineSize`).
const MEM_TO_REG_SIZE_LIMIT: u64 = 256;
