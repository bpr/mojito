//! Copies and moves lowered to calls of their constructor.
//!
//! Upstream's copy/move insertion leaves, at each point a value is copied
//! or moved, a plain call of its type's `__copyinit__` or `__moveinit__`
//! initializing fresh storage, which the elaborator and every later pass
//! see as any call. A `var.use copy`, a `var.use move`, and a `value.copy`
//! name that constructor but stay a use, which each backend runs by a copy
//! or move path of its own; a `value.move`, which only a body lowered
//! before the elaborator holds, is the call of the constructor it names
//! with the moved register. Where a use names its constructor, and the
//! constructor takes the value as its one parameter after `out self`, the
//! use is the call: a copy of a slot passes a reference to it (`ref.make`),
//! a copy of a value read through a reference passes the reference, and a
//! copy of a value loaded from a place with nothing written since passes a
//! reference to the place, as upstream's `copy: Self` takes the source's
//! `!lit.ref` (the handle a `ref` binding holds, for a value read through
//! one); a reference binding the place goes through then ends after
//! the call rather than at the load. Any other register copy passes its
//! register. A move forwards the slot, which ends it and hands its storage
//! to the callee as Mojo's owned argument convention does, and passes it
//! as the constructor's `deinit` argument.
//! The call passes the value's struct arguments as the constructor's
//! compile-time arguments, which its declaration restates, as a
//! construction does.
//! A use naming none, a symbolic type's until the elaborator names its
//! instance's, stays a use, which the backends copy or move by type. So
//! does the read of a variadic collector a call spreads (`show(*args)`),
//! which the elaborator expands into the pack's element places; once
//! `lower-lit` makes a moved one a `value.move`, it is the call.
//!
//! A copy or move that runs no code in any instance of its type is the
//! value itself ([`forward_trivial_lifecycles`]), as upstream's copy and
//! move insertion leaves a trivially copyable or movable value.

use super::{
    FuncRef, MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration, MirInstr, MirOp,
    MirPlace, Reg, UseMode, VarId, addressed_operand, fresh_register, instruction_regions_mut,
};
use mojito_types::types::{ParamDecl, Ty, TyArg, TyKind};
use std::collections::{HashMap, HashSet};

/// A function's declaration, by the function's name.
pub type FunctionDeclarations<'d> = dyn Fn(&str) -> Option<&'d MirFunctionDeclaration> + 'd;

/// Lower every copy and move of `function` naming its constructor to a
/// call of that constructor.
///
/// Regions are lowered too. The constructor's declaration, which
/// `declarations` answers, decides how the call passes the value: a read
/// of the source and the call, or the call alone for a register copy.
/// A copy of a value loaded through a `ref` binding passes the handle it
/// holds.
/// `applied` says whether the constructors the uses name are generators,
/// as in parametric MIR, whose call carries the copied type's arguments
/// for the struct parameters it restates, or instances, as the elaborator
/// names them, whose call carries none: an instance is its generator
/// already applied.
pub fn lower_copies_and_moves(
    function: &mut MirFunction,
    declarations: &FunctionDeclarations<'_>,
    applied: bool,
) {
    let mut blocks = std::mem::take(&mut function.body);
    lower_blocks(&mut blocks, function, declarations, applied);
    function.body = blocks;
}

/// Erase every `value.move` of `function` naming no constructor, regions
/// included, reading its result as its operand.
///
/// A value whose type names no `__moveinit__` moves by its bits, which
/// the loaded register already holds, as upstream's elaborated trivial
/// move is the value itself.
pub fn forward_unnamed_moves(function: &mut MirFunction) {
    _ = forward_where(function, &|instruction, _| {
        matches!(
            instruction,
            MirInstr::MoveValue {
                constructor: None,
                ..
            }
        )
    });
}

/// Erase every `value.copy` and `value.move` of `function` naming no
/// constructor that runs no code in any instance of its type, regions
/// included, reading its result as its operand.
///
/// Upstream's copy and move insertion leaves a trivially copyable or
/// movable value itself, calling no member. A copy is the value where its
/// type's copy runs no code ([`MirDeclarations::copy_runs_no_code`],
/// upstream's `IsTriviallyCopyable`), decided only where the struct's row
/// holds at its arguments, so a symbolic struct qualifies only when every
/// instance does. A move is the value where no instance of its type names
/// a `__moveinit__`: a type with no symbolic part, a struct whose member
/// table records none, and compiler-private tuple, pack, `Variant`, or
/// `!pop.array` storage, which moves by its bits in every instance. What
/// stays is a copy or move of a type parameter's value, or of a type an
/// instance decides, which the elaborator names per instance. Returns how
/// many went.
pub fn forward_trivial_lifecycles(
    function: &mut MirFunction,
    declarations: &MirDeclarations,
) -> usize {
    forward_where(function, &|instruction, reg_types| {
        let (site, dest, value) = match instruction {
            MirInstr::CopyValue {
                dest,
                value,
                constructor: None,
            } => (LifecycleSite::Copy, dest, value),
            MirInstr::MoveValue {
                dest,
                value,
                constructor: None,
            } => (LifecycleSite::Move, dest, value),
            _ => return false,
        };
        reg_types
            .get(&dest.0)
            .zip(reg_types.get(&value.0))
            .is_some_and(|(dest, value)| forwards_trivially(site, (dest, value), declarations))
    })
}

/// Whether a copy or move naming no constructor is the value itself
/// ([`forward_trivial_lifecycles`]).
///
/// Its result's type `dest` and its operand's type `value` agree, and it
/// runs no code in any instance: a copy's type copies by its bits
/// (`copy_runs_no_code`), a move's moves by them in every instance.
pub fn forwards_trivially(
    site: LifecycleSite,
    (dest, value): (&Ty, &Ty),
    declarations: &MirDeclarations,
) -> bool {
    dest == value
        && match site {
            LifecycleSite::Copy => declarations.copy_runs_no_code(dest),
            LifecycleSite::Move => moves_by_bits_in_every_instance(dest, declarations),
        }
}

/// The struct arguments a call of the copy or move constructor `symbol`
/// passes for the value of type `ty` it copies or moves.
///
/// They are the parameters its declaration restates, as a construction
/// passes them; none for an instance constructor (`applied` false), which
/// restates none.
///
/// `None` for a constructor whose declaration `declarations` does not
/// answer, which raises or takes anything but the one value after `out
/// self`, or for a `ty` applying fewer arguments than it restates: a site
/// naming such a constructor stays a use.
pub fn constructor_call_arguments(
    symbol: &str,
    declarations: &FunctionDeclarations<'_>,
    ty: &Ty,
    applied: bool,
) -> Option<Vec<TyArg>> {
    let declaration = declarations(symbol)?;
    let struct_arguments = if applied {
        restated_arguments(&declaration.param_decls, ty)?
    } else {
        Vec::new()
    };
    constructs_from_one_value(symbol, declaration).then_some(struct_arguments)
}

/// Which lifecycle site [`forwards_trivially`] judges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleSite {
    /// A `value.copy`.
    Copy,
    /// A `value.move`.
    Move,
}

/// Erase each trivial `value.copy` of the instance `function`.
///
/// Each copy naming no constructor whose type's copy `copy_runs_no_code`
/// judges to run no code, regions included, goes, its result read as its
/// operand, as upstream's elaborated trivial copy is the value itself.
/// Returns how many went.
pub fn forward_trivial_copies(
    function: &mut MirFunction,
    copy_runs_no_code: &dyn Fn(&Ty) -> bool,
) -> usize {
    forward_where(function, &|instruction, reg_types| match instruction {
        MirInstr::CopyValue {
            dest,
            value,
            constructor: None,
        } => reg_types
            .get(&dest.0)
            .filter(|ty| reg_types.get(&value.0) == Some(*ty))
            .is_some_and(copy_runs_no_code),
        _ => false,
    })
}

/// Whether the constructor `symbol`, declared by `declaration`, takes the
/// value it copies or moves as its one parameter after `out self`,
/// raising nothing, so a copy or move naming it is its call.
pub fn constructs_from_one_value(symbol: &str, declaration: &MirFunctionDeclaration) -> bool {
    super::returns_out_self(symbol, declaration)
        && !declaration.raises
        && declaration.variadic.is_none()
        && declaration.kw_variadic.is_none()
        && declaration.param_names.len() == 1
}

/// Which copies and moves [`forward_where`] erases, judged with the
/// body's register types.
type Forwarded<'f> = dyn Fn(&MirInstr, &HashMap<u32, Ty>) -> bool + 'f;

/// Erase each `value.copy` or `value.move` of `function` that `forwarded`
/// holds of, regions included, reading its result as its operand, and
/// return how many went.
fn forward_where(function: &mut MirFunction, forwarded: &Forwarded<'_>) -> usize {
    let mut moved = HashMap::new();
    erase_forwarded(
        &mut function.body,
        &function.reg_types,
        forwarded,
        &mut moved,
    );
    if moved.is_empty() {
        return 0;
    }
    let operand = |mut reg: Reg| {
        while let Some(value) = moved.get(&reg.0) {
            reg = *value;
        }
        reg
    };
    let moved: HashMap<u32, Reg> = moved
        .keys()
        .map(|&dest| (dest, operand(Reg(dest))))
        .collect();
    super::replace_register_reads(&mut function.body, &moved);
    for dest in moved.keys() {
        function.reg_types.remove(dest);
    }
    moved.len()
}

fn lower_blocks(
    block: &mut MirBlock,
    function: &mut MirFunction,
    declarations: &FunctionDeclarations<'_>,
    applied: bool,
) {
    let spread: HashSet<u32> = block
        .instrs
        .iter()
        .filter_map(|instruction| match &**instruction {
            MirInstr::Call {
                args,
                spread: Some(position),
                ..
            }
            | MirInstr::MethodCall {
                args,
                spread: Some(position),
                ..
            }
            | MirInstr::CallParam {
                args,
                spread: Some(position),
                ..
            } => args.get(*position).map(|register| register.0),
            _ => None,
        })
        .collect();
    let mut lowered = Vec::with_capacity(block.instrs.len());
    let mut read_through = HashMap::new();
    let mut loaded = HashMap::new();
    for mut instruction in std::mem::take(&mut block.instrs) {
        for region in instruction_regions_mut(&mut instruction) {
            lower_blocks(region, function, declarations, applied);
        }
        let kept = matches!(&*instruction,
            MirInstr::UseVar { dest, .. } if spread.contains(&dest.0));
        let sources = Sources {
            read_through: &read_through,
            loaded: &loaded,
            applied,
        };
        let call = (!kept)
            .then(|| call_of(&instruction, function, declarations, &sources))
            .flatten();
        match &*instruction {
            MirInstr::ReadRef { dest, reference }
            | MirInstr::PopLoad {
                dest,
                pointer: reference,
            } if function
                .reg_types
                .get(&reference.0)
                .zip(function.reg_types.get(&dest.0))
                .is_some_and(|(reference, value)| {
                    addressed_operand(reference, value).is_some()
                }) =>
            {
                read_through.insert(dest.0, *reference);
            }
            MirInstr::LoadPlace { dest, place } => {
                loaded.insert(dest.0, (place.clone(), lowered.len()));
            }
            // A lowered load from storage the copy can lend.
            MirInstr::PopLoad { dest, pointer }
                if function
                    .reg_types
                    .get(&pointer.0)
                    .and_then(kgen_pointee)
                    .zip(function.reg_types.get(&dest.0))
                    .is_some_and(|(element, value)| {
                        mojito_types::types::lit_lowered_type(element)
                            == mojito_types::types::lit_lowered_type(value)
                    }) =>
            {
                read_through.insert(dest.0, *pointer);
            }
            // The end of a slot that runs no destructor keeps the places
            // loaded from it: a copy of one ends the slot after the call
            // instead ([`end_after_call`]).
            MirInstr::DropVar {
                var,
                destructor: None,
            } if !writes_nothing(&instruction, function) => {
                read_through.clear();
                loaded.retain(|_, (place, _)| place.root == *var);
            }
            instruction if !writes_nothing(instruction, function) => {
                read_through.clear();
                loaded.clear();
            }
            _ => {}
        }
        match call {
            Some(Lowered::Read(read, call)) => {
                lowered.extend(instruction.replacing(read.into_iter().chain([call])));
            }
            Some(Lowered::Loaded(load, binding, reference, call)) => {
                let ended = end_after_call(&mut lowered, load, binding);
                lowered.extend(instruction.replacing([reference, call]));
                lowered.extend(ended);
            }
            None => lowered.push(instruction),
        }
    }
    block.instrs = lowered;
}

/// The call of the constructor `instruction` names, when it names one
/// taking the value as its one parameter, with how its source is read: a
/// slot's reference or forward, or a loaded place's reference, before the
/// call. A copied register `sources` maps, read through a reference or
/// loaded from a place with nothing written since, passes that reference
/// or the place's.
fn call_of(
    instruction: &MirInstr,
    function: &mut MirFunction,
    declarations: &FunctionDeclarations<'_>,
    sources: &Sources<'_>,
) -> Option<Lowered> {
    match instruction {
        MirInstr::UseVar {
            dest,
            var,
            mode: mode @ (UseMode::Copy | UseMode::Move),
            constructor: Some(constructor),
        } => {
            let argument = constructor_argument(
                constructor,
                declarations,
                function.var_tys.get(var)?,
                sources.applied,
            )?;
            let ty = function.var_tys.get(var)?.clone();
            let (source, read) = if *mode == UseMode::Copy {
                let place = MirPlace::root(*var, Some(ty));
                let handle = crate::mir::mir_place_handle_ty(
                    &place,
                    function.binds_reference(*var),
                    Some(mojito_types::origin::Mutability::Immutable),
                )?;
                let source = source_register(function, *dest, *var, handle);
                (
                    source,
                    MirInstr::MakeRef {
                        dest: source,
                        place,
                    },
                )
            } else {
                let source = source_register(function, *dest, *var, ty);
                (
                    source,
                    MirInstr::UseVar {
                        dest: source,
                        var: *var,
                        mode: UseMode::Forward,
                        constructor: None,
                    },
                )
            };
            Some(Lowered::Read(
                Some(read),
                constructor_call(*dest, constructor, source, argument),
            ))
        }
        // A register move hands the register to the constructor's
        // `deinit` argument, which owns it.
        MirInstr::MoveValue {
            dest,
            value,
            constructor: Some(constructor),
        } => {
            let argument = constructor_argument(
                constructor,
                declarations,
                function.reg_types.get(&value.0)?,
                sources.applied,
            )?;
            Some(Lowered::Read(
                None,
                constructor_call(*dest, constructor, *value, argument),
            ))
        }
        MirInstr::CopyValue {
            dest,
            value,
            constructor: Some(constructor),
        } => {
            let argument = constructor_argument(
                constructor,
                declarations,
                function.reg_types.get(&value.0)?,
                sources.applied,
            )?;
            if let Some((place, load)) = sources.loaded.get(&value.0)
                && let Some(storage) = place.ty.clone()
            {
                let binds_root = function.binds_reference(place.root);
                let stored_handle = crate::mir::place_holds_reference(place, binds_root);
                let value_ty = if stored_handle {
                    crate::mir::place_value_ty(place, binds_root)
                } else {
                    Some(&storage)
                };
                if value_ty.is_some() && value_ty == function.reg_types.get(&value.0) {
                    let span = function.spans.0.get(&dest.0).map(|(span, _)| span.clone());
                    // A value read through a `ref` binding is copied from
                    // the handle the binding holds, which a load typed as
                    // the handle keeps; any other place lends its own.
                    let (source, reference) = if stored_handle {
                        let source = fresh_register(function, storage, span.as_ref());
                        let load = MirInstr::LoadPlace {
                            dest: source,
                            place: place.clone(),
                        };
                        (source, load)
                    } else {
                        let handle = crate::mir::mir_place_handle_ty(
                            place,
                            binds_root,
                            Some(mojito_types::origin::Mutability::Immutable),
                        )?;
                        let source = fresh_register(function, handle, span.as_ref());
                        let make = MirInstr::MakeRef {
                            dest: source,
                            place: place.clone(),
                        };
                        (source, make)
                    };
                    return Some(Lowered::Loaded(
                        *load,
                        place.root,
                        reference,
                        constructor_call(*dest, constructor, source, argument),
                    ));
                }
            }
            let Some(&through) = sources.read_through.get(&value.0) else {
                return Some(Lowered::Read(
                    None,
                    constructor_call(*dest, constructor, *value, argument),
                ));
            };
            // A load from a `!kgen.pointer` lends its storage through an
            // untracked reference, upstream's `!lit.ref` the pointer is.
            let pointee = function
                .reg_types
                .get(&through.0)
                .and_then(kgen_pointee)
                .cloned();
            let Some(referent) = pointee else {
                return Some(Lowered::Read(
                    None,
                    constructor_call(*dest, constructor, through, argument),
                ));
            };
            let span = function.spans.0.get(&dest.0).map(|(span, _)| span.clone());
            let reference = fresh_register(
                function,
                TyKind::Ref(mojito_types::origin::RefTy {
                    referent,
                    origin: mojito_types::origin::Origin::Untracked { mutable: false },
                    mutability: mojito_types::origin::Mutability::Immutable,
                    address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
                })
                .into(),
                span.as_ref(),
            );
            Some(Lowered::Read(
                Some(MirInstr::PointerConvert {
                    dest: reference,
                    value: through,
                }),
                constructor_call(*dest, constructor, reference, argument),
            ))
        }
        _ => None,
    }
}

/// How the constructor `symbol` takes the value of type `ty` it copies or
/// moves: by the one parameter its declaration has after `out self`,
/// positional or keyword-only and passed at its slot either way, beside `ty`'s arguments for the struct
/// parameters the declaration restates. `None` for a constructor whose
/// declaration is not at hand, which raises, or which takes anything else,
/// or for a `ty` that applies fewer arguments than it restates, whose use
/// stays a use. An instance constructor (`applied` false) restates none.
fn constructor_argument(
    symbol: &str,
    declarations: &FunctionDeclarations<'_>,
    ty: &Ty,
    applied: bool,
) -> Option<ConstructorArgument> {
    constructor_call_arguments(symbol, declarations, ty, applied)
        .map(|struct_arguments| ConstructorArgument { struct_arguments })
}

/// The arguments of the value type `ty` for the struct parameters `decls`
/// a constructor restates, a value for every one, origins and their
/// `mut=` values in place, as the instance holds them. A pack struct
/// applied element by element (`Tuple[Int, Bool]`) binds its pack to the
/// list of those types and the pack's visible binder to its `TypeList`
/// ([`mojito_types::types::declared_pack_arguments`]), as its
/// construction does; one restating a value parameter besides its pack
/// takes none here. A pack struct spelled with its pack as one argument
/// (`VariadicPack[mut, origin, Trait, owned, *Ts]`) binds each parameter
/// to its argument in declared order. `None` when `ty` applies too few.
fn restated_arguments(decls: &[ParamDecl], ty: &Ty) -> Option<Vec<TyArg>> {
    let variadic = |decl: &ParamDecl| {
        matches!(
            decl,
            ParamDecl::Type { variadic: true, .. } | ParamDecl::Value { variadic: true, .. }
        )
    };
    let (name, arguments) = ty.kind().as_non_simd_struct()?;
    if mojito_types::types::binds_pack_elementwise(name)
        && decls.iter().any(variadic)
        && !ParamDecl::argument_binders(decls)
            .all(|decl| variadic(decl) || matches!(decl, ParamDecl::Type { .. }))
    {
        return None;
    }
    let arguments = mojito_types::types::declared_pack_arguments(name, decls, arguments);
    (arguments.len() == decls.len()).then(|| {
        arguments
            .iter()
            .map(|argument| match argument {
                // A pack bound to a list computed from packs still open
                // (`Tuple[*Ts.reverse()]`) is that list's value.
                TyArg::Ty(ty) if let Some(list) = mojito_types::types::list_spread(ty) => {
                    TyArg::expr(list.clone())
                }
                argument => argument.clone(),
            })
            .collect()
    })
}

/// The element a `!kgen.pointer` of type `ty` addresses.
fn kgen_pointee(ty: &Ty) -> Option<&Ty> {
    match ty.kind() {
        TyKind::KgenPointer { element, .. } => Some(element),
        _ => None,
    }
}

/// Whether `instruction` only reads, so a referent read or a place loaded
/// before it still holds the value read, as the core table's effects say
/// ([`crate::mir::core::effects`]). Ending a reference binding, whose drop
/// destroys nothing, writes no storage.
fn writes_nothing(instruction: &MirInstr, function: &MirFunction) -> bool {
    if let MirInstr::DropVar {
        var,
        destructor: None,
    } = instruction
    {
        return function.binds_reference(*var);
    }
    crate::mir::core::effects(instruction, &function.reg_types).writes_nothing()
}

/// A fresh register of type `ty` holding the slot `var`, or a reference to
/// it, for the use `dest`, located where the use was and read from the slot.
fn source_register(function: &mut MirFunction, dest: Reg, var: VarId, ty: Ty) -> Reg {
    let span = function.spans.0.get(&dest.0).map(|(span, _)| span.clone());
    let source = fresh_register(function, ty, span.as_ref());
    if let Some((_, origin)) = function.spans.0.get_mut(&source.0) {
        *origin = Some(var);
    }
    source
}

/// The call of `constructor` initializing `dest` from the register
/// `source`, passed at the constructor's one slot, as a construction
/// `S(copy=x)` or `S(move=x^)` lowers to.
fn constructor_call(
    dest: Reg,
    constructor: &str,
    source: Reg,
    argument: ConstructorArgument,
) -> MirInstr {
    MirInstr::Call {
        dest,
        func: FuncRef::named(constructor),
        raises: None,
        args: vec![source],
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        receiver: None,
        instantiated_args: argument.struct_arguments,
        spread: None,
        result: None,
    }
}

/// The struct arguments a call of a copy or move constructor passes for
/// the parameters the constructor restates.
struct ConstructorArgument {
    struct_arguments: Vec<TyArg>,
}

/// Take out of `lowered`, after the load at `load`, the end of the slot
/// `binding` (a reference binding, or a slot running no destructor), which
/// drop elaboration placed at the load as the slot's last use: the copy's
/// reference to the place in or through it is now that use, so the slot
/// ends after the call.
fn end_after_call(lowered: &mut Vec<MirOp>, load: usize, binding: VarId) -> Vec<MirOp> {
    let (ended, kept): (Vec<_>, Vec<_>) = lowered.split_off(load + 1).into_iter().partition(
        |instruction| matches!(&**instruction, MirInstr::DropVar { var, .. } if *var == binding),
    );
    lowered.extend(kept);
    ended
}

/// What a copied register's source was read from, with nothing written
/// since: the reference a `ref.read` read through, and the place a
/// `place.load` loaded with the load's index among the lowered
/// instructions.
struct Sources<'s> {
    read_through: &'s HashMap<u32, Reg>,
    loaded: &'s HashMap<u32, (MirPlace, usize)>,
    applied: bool,
}

/// A use lowered to its constructor's call: after the source's read, if
/// any, or after a reference to a place loaded at the index given, whose
/// root slot must stay live through the call.
enum Lowered {
    Read(Option<MirInstr>, MirInstr),
    Loaded(usize, VarId, MirInstr, MirInstr),
}

/// Take every `value.copy` or `value.move` `forwarded` holds of out of
/// `block` and its regions, recording its result's operand in `moved`.
fn erase_forwarded(
    block: &mut MirBlock,
    reg_types: &HashMap<u32, Ty>,
    forwarded: &Forwarded<'_>,
    moved: &mut HashMap<u32, Reg>,
) {
    block.instrs.retain_mut(|instruction| {
        if let MirInstr::CopyValue { dest, value, .. } | MirInstr::MoveValue { dest, value, .. } =
            &**instruction
            && forwarded(instruction, reg_types)
        {
            moved.insert(dest.0, *value);
            return false;
        }
        for region in instruction_regions_mut(instruction) {
            erase_forwarded(region, reg_types, forwarded, moved);
        }
        true
    });
}

/// Whether a move of a value of `ty` runs no `__moveinit__` in any
/// instance ([`forward_trivial_lifecycles`]).
fn moves_by_bits_in_every_instance(ty: &Ty, declarations: &MirDeclarations) -> bool {
    match ty.kind() {
        TyKind::Tuple(_)
        | TyKind::RuntimePack(_)
        | TyKind::Variant(_)
        | TyKind::PopArray { .. } => true,
        struct_ty if struct_ty.as_non_simd_struct().is_some() => {
            declarations.struct_member(ty, "__moveinit__").is_none()
        }
        _ => !mojito_types::types::is_symbolic(ty),
    }
}
