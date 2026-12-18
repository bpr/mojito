//! An initializer's witness call, written as the bound type's own
//! construction.
//!
//! Upstream builds `T()`, `Ts[i]()`, `FT()`, and `T(copy=x)` as a
//! `kgen.call_param` of the initializer's `#kgen.get_witness`, which takes
//! no receiver ([`MirInstr::CallParam`]), and folds the witness when
//! substitution closes its type, wherever substitution happens. Mojito
//! substitutes in two places, the elaborator's instance and
//! `inline-parametric`'s binding of an inlined call, and both fold the call
//! here: a scalar's zero, a struct's call of the member its conformance
//! records for the requirement, a built-in's value copy, or a struct's call
//! of its copy initializer.

use crate::mir::{
    Const, FuncRef, MirBlock, MirDeclarations, MirFunction, MirInstr, MirWitness, Reg,
    addressed_operand, instruction_regions_mut,
};
use mojito_types::types::{ParamDecl, Ty, TyArg, TyKind};
use std::collections::HashMap;
use std::fmt;

/// The bindings an initializer witness's type closes under.
pub trait ConstructionTypes {
    type Error: From<TypeConstructionError>;
    /// `ty` closed under the bindings.
    ///
    /// # Errors
    ///
    /// When the bindings cannot close `ty`.
    fn close(&self, ty: &Ty) -> Result<Ty, Self::Error>;
}

/// The register table of the function a construction rewrite runs in,
/// which allocates the read an addressed `copy=` source needs.
pub struct RegisterTable<'a> {
    pub n_regs: &'a mut u32,
    pub reg_types: &'a mut HashMap<u32, Ty>,
    /// Whether the function's memory is lowered, so the read is a
    /// `pop.load` rather than the `ref.read` MIR lowering writes, which
    /// copy elision reads before `lower-lit`.
    pub lowered: bool,
}

impl RegisterTable<'_> {
    /// `copy` as the instructions that run it: a [`MirInstr::CopyValue`]
    /// of an addressed `copy=` source, which lowering passes as the
    /// reference its copy initializer's `read copy: Self` takes, copies the
    /// value a read through it reads; any other instruction stands alone.
    pub fn read_through(&mut self, copy: MirInstr) -> Vec<MirInstr> {
        let MirInstr::CopyValue {
            dest,
            value,
            constructor,
        } = copy
        else {
            return vec![copy];
        };
        let (value, read) = self.value_of(value, dest);
        read.into_iter()
            .chain([MirInstr::CopyValue {
                dest,
                value,
                constructor,
            }])
            .collect()
    }

    /// Read `source` through, where the construction's operand is
    /// `ref<P>` against the value `P` its copy into `dest` reads
    /// ([`addressed_operand`]): the fresh register and the read defining
    /// it, or `source` alone when it passes the value itself.
    fn value_of(&mut self, source: Reg, dest: Reg) -> (Reg, Option<MirInstr>) {
        let Some(referent) = self
            .reg_types
            .get(&source.0)
            .zip(self.reg_types.get(&dest.0))
            .and_then(|(operand, value)| addressed_operand(operand, value))
            .map(|reference| reference.referent.clone())
        else {
            return (source, None);
        };
        let loaded = Reg(*self.n_regs);
        *self.n_regs += 1;
        self.reg_types.insert(loaded.0, referent);
        let read = if self.lowered {
            MirInstr::PopLoad {
                dest: loaded,
                pointer: source,
            }
        } else {
            MirInstr::ReadRef {
                dest: loaded,
                reference: source,
            }
        };
        (loaded, Some(read))
    }
}

/// A construction its bound type cannot build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeConstructionError {
    /// A default construction of a type that has no default.
    NotAStruct(Ty),
}

impl fmt::Display for TypeConstructionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAStruct(ty) => write!(f, "default-constructing `{ty}`, which is no struct"),
        }
    }
}

impl std::error::Error for TypeConstructionError {}

/// Fold each initializer witness call `types` closes into that type's own
/// construction.
///
/// The calls are the receiverless `call.param`s of `blocks` and their
/// regions (`T()`, `Ts[i]()`, `FT()`, `T(copy=x)`); every other
/// instruction is left.
///
/// A nullary initializer's call at a closed type is its default
/// construction: a scalar's zero value, or a struct's (a `SIMD` vector's
/// among them) call of the member its conformance records for the
/// requirement ([`MirDeclarations::witness`]), a user trait's `__init__`
/// as `Defaultable`'s; a struct recording none, as one an untaken `comptime
/// if` arm constructs, keeps the call, which branch selection erases with
/// its arm and the concrete verifier rejects where it is reached.
/// `Copyable`'s initializer (`T(copy=x)`) copies its source through the
/// bound type's copy initializer: a built-in value by the value read, a
/// struct as [`struct_copy`] does. Each call passes the struct's arguments
/// as its `instantiated_args`, as a direct `S()` or `S(copy=x)` does, and
/// is instantiated by the elaborator's call rewriting. A call left open —
/// a witness over a symbolic type, a pack element whose `comptime for`
/// index is not yet unrolled, a copy at a type with no copy initializer
/// here — stays.
///
/// # Errors
///
/// When the closed type cannot be default-constructed.
pub fn construct_type_parameters<C: ConstructionTypes>(
    block: &mut MirBlock,
    types: &C,
    declarations: &MirDeclarations,
    registers: &mut RegisterTable<'_>,
) -> Result<(), C::Error> {
    let mut index = 0;
    while index < block.instrs.len() {
        let built = match &mut *block.instrs[index] {
            MirInstr::CallParam {
                dest,
                callee,
                recv: None,
                args,
                ..
            } => construct_initializer(*dest, callee, args, types, declarations, registers)?,
            instruction => {
                for region in instruction_regions_mut(instruction) {
                    construct_type_parameters(region, types, declarations, registers)?;
                }
                None
            }
        };
        let Some(built) = built else {
            index += 1;
            continue;
        };
        let count = built.len();
        block.splice_for(index..=index, index, built);
        index += count;
    }
    Ok(())
}

/// The construction an initializer witness call builds once `types`
/// closes its type, `None` while the call stays.
///
/// The call is of `witness` into `dest`, passing `args`, as
/// [`construct_type_parameters`] folds it. The read of an addressed
/// `copy=` source takes the next register `registers` counts.
///
/// # Errors
///
/// When the closed type cannot be default-constructed.
pub fn construct_initializer<C: ConstructionTypes>(
    dest: Reg,
    witness: &MirWitness,
    args: &[Reg],
    types: &C,
    declarations: &MirDeclarations,
    registers: &mut RegisterTable<'_>,
) -> Result<Option<Vec<MirInstr>>, C::Error> {
    let Ok(ty) = types.close(&witness.ty) else {
        return Ok(None);
    };
    initializer_construction(dest, &ty, witness, args, declarations, registers).map_err(Into::into)
}

/// The construction through the initializer `witness` into `dest`.
///
/// It is the `call.param` of the witness passing `args` with no receiver,
/// its `out self` the result, as upstream's `kgen.call_param` over
/// `#kgen.get_witness`.
pub fn initializer_witness_call(dest: Reg, witness: MirWitness, args: Vec<Reg>) -> MirInstr {
    MirInstr::CallParam {
        dest,
        callee: Box::new(witness),
        recv: None,
        raises: None,
        reference_result: None,
        result_adapter: None,
        args,
        recv_writes: false,
        receiver_convention: None,
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        param_decls: Vec::new(),
        instantiated_args: Vec::new(),
        spread: None,
    }
}

/// Name the witness of each initializer call `function` read from MIR
/// text older than 1.278.
///
/// Such text's `type.construct` named the type alone: the witness takes
/// the type its destination register holds, a pack element's selection
/// among them, and the trait declaring its requirement among a type
/// parameter's bounds or the traits they refine, `Defaultable` otherwise.
pub fn upgrade_initializer_witnesses(function: &mut MirFunction, declarations: &MirDeclarations) {
    fn upgrade(block: &mut MirBlock, reg_types: &HashMap<u32, Ty>, declarations: &MirDeclarations) {
        for instruction in &mut block.instrs {
            for region in instruction_regions_mut(instruction) {
                upgrade(region, reg_types, declarations);
            }
            let MirInstr::CallParam {
                dest,
                callee,
                recv: None,
                ..
            } = &mut **instruction
            else {
                continue;
            };
            if callee.ty.is_error()
                && let Some(ty) = reg_types.get(&dest.0)
            {
                callee.ty = ty.clone();
            }
            if callee.trait_name.is_empty() {
                let bounds = match callee.ty.kind() {
                    TyKind::Param { bounds, .. } => bounds.as_slice(),
                    _ => &[],
                };
                callee.trait_name = declarations
                    .declaring_trait(bounds, &callee.requirement)
                    .map_or_else(
                        || {
                            mojito_ast::lang_items::LangItem::Defaultable
                                .linked()
                                .to_string()
                        },
                        |(name, _)| name,
                    );
            }
        }
    }
    let mut body = std::mem::take(&mut function.body);
    upgrade(&mut body, &function.reg_types, declarations);
    function.body = body;
}

/// The copy construction (`S(copy=source)`) of the struct `ty` into `dest`.
///
/// It is a call of the copy initializer the struct's member table records
/// ([`MirDeclarations::copy_initializer`]) passing the source at its one
/// `copy` slot, which passes the struct's arguments as its `instantiated_args`; a struct whose
/// copy is its trivial fieldwise copy records none, and copies by
/// [`MirInstr::CopyValue`].
pub fn struct_copy(dest: Reg, ty: &Ty, source: Reg, declarations: &MirDeclarations) -> MirInstr {
    let Some(initializer) = declarations.copy_initializer(ty) else {
        return MirInstr::CopyValue {
            dest,
            value: source,
            constructor: None,
        };
    };
    initializer_call(
        dest,
        initializer,
        struct_arguments(ty, initializer, declarations),
        vec![source],
    )
}

/// A `SIMD` built as its initializers build it: `op`, a `pop` op writing
/// the `!kgen.simd` register `storage`, then the struct `dest` created over
/// that storage (`struct.create`).
pub fn storage_construction(dest: Reg, storage: Reg, op: MirInstr) -> [MirInstr; 2] {
    [
        op,
        MirInstr::MakeStruct {
            dest,
            fields: vec![storage],
        },
    ]
}

/// The construction an initializer witness call `witness` into `dest`
/// builds at the closed type `ty`, its operands `args`: `None` while the
/// call stays.
fn initializer_construction(
    dest: Reg,
    ty: &Ty,
    witness: &MirWitness,
    args: &[Reg],
    declarations: &MirDeclarations,
    registers: &mut RegisterTable<'_>,
) -> Result<Option<Vec<MirInstr>>, TypeConstructionError> {
    if witness.requirement.as_str() != crate::mir::TraitDeclaration::copy_initializer().dispatch {
        return if mojito_types::types::is_symbolic(ty) {
            Ok(None)
        } else {
            default_construction(dest, ty, witness.requirement.as_str(), declarations)
        };
    }
    let [source] = args else {
        return Ok(None);
    };
    let copy = match ty.kind() {
        kind if mojito_types::types::builtin_copy_is_value_read(kind) => MirInstr::CopyValue {
            dest,
            value: *source,
            constructor: None,
        },
        TyKind::Struct(..) => struct_copy(dest, ty, *source, declarations),
        _ => return Ok(None),
    };
    Ok(Some(registers.read_through(copy)))
}

/// The default construction of the concrete `ty` into `dest` through the
/// nullary initializer `requirement`: `None` for a struct recording no
/// witness of it.
fn default_construction(
    dest: Reg,
    ty: &Ty,
    requirement: &str,
    declarations: &MirDeclarations,
) -> Result<Option<Vec<MirInstr>>, TypeConstructionError> {
    let zero = match ty.kind() {
        kind if kind.is_int() || kind.is_uint() => Some(Const::Int(0)),
        kind if kind.is_bool() => Some(Const::Bool(false)),
        kind if kind.is_float64() => Some(Const::Float(0.0)),
        TyKind::None => Some(Const::None),
        _ => None,
    };
    if let Some(k) = zero {
        return Ok(Some(vec![MirInstr::Const { dest, k }]));
    }
    match ty.kind() {
        TyKind::Struct(..) => Ok(declarations.witness(ty, requirement).map(|initializer| {
            vec![initializer_call(
                dest,
                initializer,
                struct_arguments(ty, initializer, declarations),
                Vec::new(),
            )]
        })),
        _ => Err(TypeConstructionError::NotAStruct(ty.clone())),
    }
}

/// The compile-time arguments a call of the struct `ty`'s `initializer`
/// binds its whole declared list by: the type's arguments, one per
/// parameter ([`ParamDecl::constructor_call_arguments`]), a lone pack the type
/// spells element by element (`Tuple[Int, Bool]`) passed whole as a direct
/// call passes it.
fn struct_arguments(ty: &Ty, initializer: &str, declarations: &MirDeclarations) -> Vec<TyArg> {
    let TyKind::Struct(name, arguments) = ty.kind() else {
        return Vec::new();
    };
    let arguments = declarations
        .structure(mojito_types::types::struct_template(name))
        .and_then(|declaration| {
            mojito_types::types::lone_pack_arguments(&declaration.argument_view(), arguments)
        })
        .unwrap_or_else(|| arguments.clone());
    declarations.function(initializer).map_or_else(
        || arguments.clone(),
        |declaration| ParamDecl::constructor_call_arguments(&declaration.param_decls, &arguments),
    )
}

/// A call of the struct initializer `initializer` passing `args` in its
/// layout, binding the struct's parameters by `instantiated_args`.
fn initializer_call(
    dest: Reg,
    initializer: &str,
    instantiated_args: Vec<TyArg>,
    args: Vec<Reg>,
) -> MirInstr {
    MirInstr::Call {
        dest,
        func: FuncRef::named(initializer),
        raises: None,
        args,
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        receiver: None,
        instantiated_args,
        spread: None,
        result: None,
    }
}
