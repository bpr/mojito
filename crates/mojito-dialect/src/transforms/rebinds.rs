//! An instance's `kgen.rebind`s judged and erased, as upstream's
//! `processRebindOp` (`Elaborator.cpp:235`) erases each.
//!
//! Once an instance's types are concrete, each rebind's operand and
//! result types must agree, and its result is then its operand.
//!
//! The rules, in order:
//!
//! - Every rebind is judged first, in body order; the first whose types
//!   disagree fails the instance ([`Undischarged::Mismatch`]). A rebind of
//!   two `!lit.ref`s or two `!kgen.pointer`s is judged by their referents
//!   ([`rebound_types`]).
//! - The rebind of an address whose pointees `LowerLIT` types apart is the
//!   `pop.pointer_bitcast` of that address, and that of a reference whose
//!   referents it types apart the bitcast of the reference's address, as
//!   the pin's rebind of the `!kgen.pointer`s `LowerLIT` lowers both to is.
//! - Every other rebind is an alias of its operand. A chain's root that
//!   only its rebinds read, all at one type, takes that type, and so does
//!   the value a `mojito.value_copy` copied into it when only the copy reads
//!   it. A retyped root a `kgen.struct_create` defines passes each element
//!   reference as its `!kgen.pointer`, as `LowerLIT` lowers a
//!   `lit.ref.pack.create`.
//!
//!   A retyped root a `pop.load` defines through an address whose pointee
//!   `LowerLIT` types apart reads through that address bitcast to its new
//!   type.
//!
//!   A root read at more than one type keeps its own, and a rebind of it
//!   to a type `LowerLIT` types apart reads it back from a temporary at
//!   that type.
//!
//! A rebind of a constant other ops read is a shape no program reaches: it
//! is refused by name ([`Undischarged::Refused`]).

use std::collections::{HashMap, HashSet};

use pliron::builtin::op_interfaces::OneResultInterface;
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::printable::Printable;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::{DefiningEntity, Value};

use mojito_ir::type_facts::{accessible_as, rebound_types};
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind};

use crate::import::pointer_conversion;
use crate::kgen::aggregate::StructCreateOp;
use crate::kgen::comptime::RebindOp;
use crate::kgen::constant::{Constant, ParamConstantOp, export_constant, import_constant};
use crate::kgen::ops::FuncOp;
use crate::mojito::lifecycle::ValueCopyOp;
use crate::pop::memory::{
    LoadOp, PointerBitcastOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp,
    StackAllocationOp, StoreOp,
};
use crate::rewriter::{PatternRewriter, nested_ops};
use crate::types::{ExportContext, export_type, import_type};

/// Why an instance's rebinds were not discharged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Undischarged {
    /// The first rebind in body order whose input and result types
    /// disagree, as the judge compares them.
    Mismatch(Ty, Ty),
    /// A shape no program reaches, or a type that does not export: what it
    /// is.
    Refused(String),
}

/// Judge and erase every `kgen.rebind` of `function`, whose types are
/// closed, by `judge`.
///
/// `judge` tells whether a rebind's two types agree. New values are named
/// by `rewriter`, in this order: each reference bitcast's two
/// addresses in body order, then each retyped `pop.load`'s addresses, then
/// each retyped `kgen.struct_create`'s element addresses, then the
/// temporary and the viewed address of each value read back at another type.
///
/// # Errors
///
/// The first mismatch in body order, a shape refused by name, or a type
/// that does not export or import; nothing is rewritten then.
pub fn discharge_rebinds(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    function: Ptr<Operation>,
    params: &ExportContext,
    judge: &dyn Fn(&Ty, &Ty) -> bool,
) -> Result<(), Undischarged> {
    let ops = nested_ops(ctx, function);
    let mut rebinds = Vec::new();
    for &op in &ops {
        let Some(rebind) = Operation::get_op::<RebindOp>(op, ctx) else {
            continue;
        };
        let operation = op.deref(ctx);
        let (value, dest) = (operation.get_operand(0), operation.get_result(0));
        drop(operation);
        let input = exported(ctx, params, value.get_type(ctx))?;
        let result = exported(ctx, params, dest.get_type(ctx))?;
        rebinds.push(Judged {
            op: rebind.get_operation(),
            value,
            dest,
            input,
            result,
        });
    }
    if rebinds.is_empty() {
        return Ok(());
    }
    for rebind in &rebinds {
        let (input, result) = rebound_types(&rebind.input, &rebind.result);
        if !judge(input, result) {
            return Err(Undischarged::Mismatch(input.clone(), result.clone()));
        }
    }
    let mut kinds = Vec::with_capacity(rebinds.len());
    for rebind in &rebinds {
        let constant = rebind
            .value
            .defining_op()
            .is_some_and(|op| Operation::is_op::<ParamConstantOp>(op, ctx));
        if constant && rebind.value.num_uses(ctx) > 1 && rebind.input != rebind.result {
            return Err(Undischarged::Refused(format!(
                "`kgen.rebind` of a constant other ops read, from `{}` to `{}`",
                rebind.input, rebind.result
            )));
        }
        kinds.push(
            if retypes(&rebind.input, &rebind.result, Retyped::Address) {
                Kind::AddressBitcast
            } else if retypes(&rebind.input, &rebind.result, Retyped::Reference) {
                Kind::ReferenceBitcast
            } else {
                Kind::Alias
            },
        );
    }
    let aliases: Vec<&Judged> = rebinds
        .iter()
        .zip(&kinds)
        .filter(|(_, kind)| **kind == Kind::Alias)
        .map(|(rebind, _)| rebind)
        .collect();
    let retyped = retyped_roots(ctx, &ops, &aliases);
    let mut roots = HashMap::with_capacity(retyped.len());
    let mut constants = Vec::new();
    let mut loaded = HashMap::new();
    for (root, handle) in retyped {
        let ty = exported(ctx, params, handle)?;
        if let Some(root) = loaded_root(ctx, params, root, &ty)? {
            loaded.insert(root.load, root);
        }
        if let Some(constant) = root
            .defining_op()
            .and_then(|op| Operation::get_op::<ParamConstantOp>(op, ctx))
        {
            constants.push((constant, retyped_constant(ctx, params, constant, handle)?));
        }
        roots.insert(root, (handle, ty));
    }
    let mut bitcasts = Vec::new();
    for (rebind, kind) in rebinds.iter().zip(&kinds) {
        if *kind != Kind::ReferenceBitcast {
            continue;
        }
        let address = |ty: &Ty| {
            ty.kind()
                .address_parts()
                .map(|(referent, space)| Ty::kgen_pointer(referent.clone(), space))
        };
        if let (Some(from), Some(to)) = (address(&rebind.input), address(&rebind.result)) {
            bitcasts.push((rebind, imported(ctx, &from)?, imported(ctx, &to)?));
        }
    }
    let mut viewed = HashMap::new();
    for rebind in &aliases {
        let kept = !roots.contains_key(&chain_root(&aliases, rebind.value));
        if kept && !accessible_as(&rebind.result, &rebind.input) {
            let pointer = |ty: &Ty| Ty::kgen_pointer(ty.clone(), AddressSpaceSlot::GENERIC);
            let held = imported(ctx, &pointer(&rebind.input))?;
            viewed.insert(rebind.op, (held, imported(ctx, &pointer(&rebind.result))?));
        }
    }
    let mut created = Vec::new();
    for &op in &ops {
        let Some(create) = Operation::get_op::<StructCreateOp>(op, ctx) else {
            continue;
        };
        let root = create.get_result(ctx);
        if let Some((_, ty)) = roots.get(&root)
            && let TyKind::Tuple(elements) = ty.kind()
        {
            let mut fields = Vec::new();
            let operands: Vec<Value> = op.deref(ctx).operands().collect();
            for (index, (field, element)) in operands.iter().zip(elements).enumerate() {
                let reference = matches!(
                    exported(ctx, params, field.get_type(ctx))?.kind(),
                    TyKind::Ref(_)
                );
                if reference && matches!(element.kind(), TyKind::KgenPointer { .. }) {
                    fields.push((index, *field, imported(ctx, element)?));
                }
            }
            created.push((create, root, fields));
        }
    }
    for (rebind, kind) in rebinds.iter().zip(&kinds) {
        if *kind == Kind::AddressBitcast {
            let bitcast = PointerBitcastOp::new(ctx, rebind.value, rebind.dest.get_type(ctx));
            replace_rebind(ctx, rewriter, rebind, bitcast.get_operation());
        }
    }
    for (rebind, from, to) in bitcasts {
        let site = rebind.op;
        let address = pointer_conversion(ctx, rebind.value, from);
        rewriter.define_fresh(ctx, site, address, rebind.dest);
        address.insert_before(ctx, site);
        let address = address.deref(ctx).get_result(0);
        let viewed = PointerBitcastOp::new(ctx, address, to).get_operation();
        rewriter.define_fresh(ctx, site, viewed, rebind.dest);
        viewed.insert_before(ctx, site);
        let viewed = viewed.deref(ctx).get_result(0);
        let back = pointer_conversion(ctx, viewed, rebind.dest.get_type(ctx));
        replace_rebind(ctx, rewriter, rebind, back);
    }
    for op in &ops {
        let Some(root) = loaded.remove(op) else {
            continue;
        };
        let site = root.load;
        let mut address = site.deref(ctx).get_operand(0);
        if let Some(converted) = root.converted {
            let conversion = pointer_conversion(ctx, address, converted);
            rewriter.define_fresh(ctx, site, conversion, root.root);
            conversion.insert_before(ctx, site);
            address = conversion.deref(ctx).get_result(0);
        }
        let viewed = PointerBitcastOp::new(ctx, address, root.viewed).get_operation();
        rewriter.define_fresh(ctx, site, viewed, root.root);
        viewed.insert_before(ctx, site);
        let viewed = viewed.deref(ctx).get_result(0);
        Operation::replace_operand(site, ctx, 0, viewed);
    }
    for (root, (handle, _)) in &roots {
        root.set_type(ctx, *handle);
    }
    for (constant, value) in constants {
        constant.set_constant(ctx, value);
    }
    let entry = Operation::get_op::<FuncOp>(function, ctx).filter(|func| {
        let entry = func.body(ctx);
        roots
            .keys()
            .any(|root| root.defining_entity() == DefiningEntity::Block(entry))
    });
    if let Some(func) = entry {
        func.retype_arguments(ctx).map_err(|error| {
            Undischarged::Refused(format!(
                "a retyped argument does not type the function: {}",
                error.disp(ctx)
            ))
        })?;
    }
    for (create, root, fields) in created {
        let site = create.get_operation();
        for (index, field, element) in fields {
            let address = pointer_conversion(ctx, field, element);
            rewriter.define_fresh(ctx, site, address, root);
            address.insert_before(ctx, site);
            let address = address.deref(ctx).get_result(0);
            Operation::replace_operand(site, ctx, index, address);
        }
    }
    for rebind in aliases {
        let value = rebind.op.deref(ctx).get_operand(0);
        if let Some(pointers) = viewed.remove(&rebind.op) {
            read_back(ctx, rewriter, rebind, value, pointers);
            continue;
        }
        rebind.dest.replace_all_uses_with(ctx, &value);
        Operation::erase(rebind.op, ctx);
    }
    Ok(())
}

/// A `kgen.rebind` and its exported types.
struct Judged {
    op: Ptr<Operation>,
    value: Value,
    dest: Value,
    input: Ty,
    result: Ty,
}

/// What a judged rebind becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Its operand.
    Alias,
    /// The `pop.pointer_bitcast` of its operand.
    AddressBitcast,
    /// The bitcast of its operand's address.
    ReferenceBitcast,
}

/// A retyped chain root a `pop.load` defines, read through a bitcast of
/// its address ([`loaded_root`]).
struct LoadedRoot {
    load: Ptr<Operation>,
    root: Value,
    /// The `!kgen.pointer` the address converts to first, unless it is one.
    converted: Option<TypeHandle>,
    /// The address bitcast to the root's new type.
    viewed: TypeHandle,
}

/// Which pair of types [`retypes`] compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Retyped {
    /// Two `!kgen.pointer`s.
    Address,
    /// Two `!lit.ref`s.
    Reference,
}

/// The type `ty` exports to, or its refusal.
fn exported(ctx: &Context, params: &ExportContext, ty: TypeHandle) -> Result<Ty, Undischarged> {
    export_type(ctx, params, ty).map_err(|error| {
        Undischarged::Refused(format!(
            "a `kgen.rebind`'s type does not export: {}",
            error.disp(ctx)
        ))
    })
}

/// The value of `constant`, a retyped chain root, at the type `ty` its
/// result now has, as a constant is imported at its register's type.
fn retyped_constant(
    ctx: &Context,
    params: &ExportContext,
    constant: ParamConstantOp,
    ty: TypeHandle,
) -> Result<Constant, Undischarged> {
    let refused = |error: pliron::result::Error| {
        Undischarged::Refused(format!(
            "a retyped `kgen.param_constant` does not hold its value: {}",
            error.disp(ctx)
        ))
    };
    let value = constant.constant(ctx).ok_or_else(|| {
        Undischarged::Refused("a retyped `kgen.param_constant` holds no value".to_string())
    })?;
    let k = export_constant(ctx, params, &value).map_err(refused)?;
    import_constant(ctx, &k, ty).map_err(refused)
}

/// The type `ty` imports to, or its refusal.
fn imported(ctx: &Context, ty: &Ty) -> Result<TypeHandle, Undischarged> {
    import_type(ctx, ty).map_err(|error| {
        Undischarged::Refused(format!("`{ty}` does not import: {}", error.disp(ctx)))
    })
}

/// Give the rebind's result's name, span, and readers to `made`'s one
/// result, put `made` where the rebind stood, and erase the rebind.
fn replace_rebind(
    ctx: &mut Context,
    rewriter: &PatternRewriter<'_>,
    rebind: &Judged,
    made: Ptr<Operation>,
) {
    rewriter.replace_result(ctx, rebind.op, rebind.dest, made);
    made.insert_before(ctx, rebind.op);
    Operation::erase(rebind.op, ctx);
}

/// Put in the rebind's place the load of `value` from a temporary holding
/// it, `pointers` being the temporary's address at the type it is stored at
/// and at the type it is read back at.
fn read_back(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    rebind: &Judged,
    value: Value,
    (held, read): (TypeHandle, TypeHandle),
) {
    let site = rebind.op;
    let allocation = StackAllocationOp::new(ctx, held).get_operation();
    let address = rewriter.define_like(ctx, site, allocation, rebind.dest);
    let start = StackAllocLifetimeStartOp::new(ctx, vec![address]).get_operation();
    rewriter.locate_at(ctx, site, start);
    let store = StoreOp::new(ctx, value, address).get_operation();
    rewriter.locate_at(ctx, site, store);
    let bitcast = PointerBitcastOp::new(ctx, address, read).get_operation();
    let viewed = rewriter.define_like(ctx, site, bitcast, rebind.dest);
    for made in [allocation, start, store, bitcast] {
        made.insert_before(ctx, site);
    }
    let load = LoadOp::new(ctx, viewed, rebind.dest.get_type(ctx)).get_operation();
    replace_rebind(ctx, rewriter, rebind, load);
    let end = StackAllocLifetimeEndOp::new(ctx, vec![address]).get_operation();
    rewriter.locate_at(ctx, load, end);
    end.insert_after(ctx, load);
}

/// The value the chain of `aliases` ending at `value` starts from.
fn chain_root(aliases: &[&Judged], mut value: Value) -> Value {
    while let Some(rebind) = aliases.iter().find(|rebind| rebind.dest == value) {
        value = rebind.value;
    }
    value
}

/// Whether the rebind from `input` to `result` retypes the storage they
/// address: both are `kind`, and their pointees agree only as LLVM
/// translation sees them, not as `LowerLIT` types them (`View[True, o]`
/// and `View[False, o]`).
fn retypes(input: &Ty, result: &Ty, kind: Retyped) -> bool {
    let pointee = |ty: &Ty| match (kind, ty.kind()) {
        (Retyped::Address, TyKind::KgenPointer { element, .. }) => Some(element.clone()),
        (Retyped::Reference, TyKind::Ref(reference)) => Some(reference.referent.clone()),
        _ => None,
    };
    pointee(input)
        .zip(pointee(result))
        .is_some_and(|(input, result)| !accessible_as(&result, &input))
}

/// Each chain root the aliases `aliases` retype, with the type the program
/// reads it at: a root only its rebinds read, every chain read at one type,
/// takes its outermost rebind's type, and passes it to the value a
/// `mojito.value_copy` copied into it when only the copy reads that value.
fn retyped_roots(
    ctx: &Context,
    ops: &[Ptr<Operation>],
    aliases: &[&Judged],
) -> Vec<(Value, TypeHandle)> {
    let reads = |value: Value| value.num_uses(ctx);
    let dests: HashSet<Value> = aliases.iter().map(|rebind| rebind.dest).collect();
    let sole_reader: HashMap<Value, Value> = aliases
        .iter()
        .filter(|rebind| reads(rebind.value) == 1)
        .map(|rebind| (rebind.value, rebind.dest))
        .collect();
    let outermost = |mut value: Value| {
        while let Some(dest) = sole_reader.get(&value) {
            value = *dest;
        }
        value
    };
    let copies: HashMap<Value, Value> = ops
        .iter()
        .filter(|op| Operation::is_op::<ValueCopyOp>(**op, ctx))
        .map(|op| {
            let operation = op.deref(ctx);
            (operation.get_result(0), operation.get_operand(0))
        })
        .collect();
    let mut readers: HashMap<Value, Vec<Value>> = HashMap::new();
    for rebind in aliases {
        readers.entry(rebind.value).or_default().push(rebind.dest);
    }
    let mut retyped = Vec::new();
    let mut seen = HashSet::new();
    for rebind in aliases {
        let root = rebind.value;
        if dests.contains(&root) || !seen.insert(root) {
            continue;
        }
        let read_at: Vec<TypeHandle> = readers[&root]
            .iter()
            .map(|dest| outermost(*dest).get_type(ctx))
            .collect();
        if read_at.len() != reads(root) || read_at.windows(2).any(|pair| pair[0] != pair[1]) {
            continue;
        }
        let ty = read_at[0];
        retyped.extend(
            std::iter::successors(Some(root), |value| {
                copies
                    .get(value)
                    .copied()
                    .filter(|copied| reads(*copied) == 1)
            })
            .map(|value| (value, ty)),
        );
    }
    retyped
}

/// The address types a `pop.load` defining `root` reads through once
/// `root` is retyped to `ty`, when its address's pointee is not `ty` as
/// `LowerLIT` types it: the `!kgen.pointer` the address converts to first,
/// unless it is one, and the bitcast of that pointer to `ty`.
fn loaded_root(
    ctx: &Context,
    params: &ExportContext,
    root: Value,
    ty: &Ty,
) -> Result<Option<LoadedRoot>, Undischarged> {
    let Some(load) = root
        .defining_op()
        .filter(|op| Operation::is_op::<LoadOp>(*op, ctx))
    else {
        return Ok(None);
    };
    let address = load.deref(ctx).get_operand(0);
    let pointer = exported(ctx, params, address.get_type(ctx))?;
    let Some((element, space)) = pointer.kind().address_parts() else {
        return Ok(None);
    };
    if accessible_as(ty, element) {
        return Ok(None);
    }
    let converted = match pointer.kind() {
        TyKind::KgenPointer { .. } => None,
        _ => Some(imported(
            ctx,
            &Ty::kgen_pointer(element.clone(), space.clone()),
        )?),
    };
    let viewed = imported(ctx, &Ty::kgen_pointer(ty.clone(), space))?;
    Ok(Some(LoadedRoot {
        load,
        root,
        converted,
        viewed,
    }))
}
