//! An initializer's witness call, written as the bound type's own
//! construction.
//!
//! Upstream builds `T()`, `Ts[i]()`, `FT()`, and `T(copy=x)` as a
//! `kgen.call_param` of the initializer's `#kgen.get_witness`, which takes
//! no receiver ([`MirInstr::CallParam`]), and folds the witness when
//! substitution closes its type, wherever substitution happens. Mojito
//! substitutes in two places, the elaborator's instance and
//! `inline-parametric`'s binding of an inlined call, and both fold the call
//! by [`mojito_ir::construction`]'s rule: a scalar's zero, a struct's call
//! of the member its conformance records for the requirement, a built-in's
//! value copy, or a struct's call of its copy initializer. The elaborator's
//! fold writes that construction as the instructions here.

use crate::mir::{
    FuncRef, MirBlock, MirDeclarations, MirFunction, MirInstr, MirWitness, Reg, addressed_operand,
    instruction_regions_mut,
};
pub use mojito_ir::construction::TypeConstructionError;
use mojito_ir::construction::{
    InitializerConstruction, copy_construction, initializer_construction,
};
use mojito_types::types::{Ty, TyKind};
use std::collections::HashMap;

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

/// The construction an initializer witness call builds once `types`
/// closes its type, `None` while the call stays.
///
/// The call is of `witness` into `dest`, passing `args`, folded by the rule
/// the dialects share ([`mojito_ir::construction::initializer_construction`]).
/// The read of an addressed `copy=` source takes the next register
/// `registers` counts.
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
    let construction =
        initializer_construction(&ty, &witness.requirement, args.len(), declarations)?;
    Ok(construction
        .map(|construction| registers.read_through(constructed(dest, construction, args))))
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
/// ([`mojito_ir::construction::copy_construction`]) passing the source at its one
/// `copy` slot, which passes the struct's arguments as its `instantiated_args`; a struct whose
/// copy is its trivial fieldwise copy records none, and copies by
/// [`MirInstr::CopyValue`].
pub fn struct_copy(dest: Reg, ty: &Ty, source: Reg, declarations: &MirDeclarations) -> MirInstr {
    constructed(dest, copy_construction(ty, declarations), &[source])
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

/// The instruction building `construction` into `dest` from the operands
/// `args`.
fn constructed(dest: Reg, construction: InitializerConstruction<'_>, args: &[Reg]) -> MirInstr {
    match (construction, args) {
        (InitializerConstruction::Zero(k), _) => MirInstr::Const { dest, k },
        (InitializerConstruction::Copy, &[value, ..]) => MirInstr::CopyValue {
            dest,
            value,
            constructor: None,
        },
        (InitializerConstruction::Copy, []) => {
            MirInstr::Unsupported("a copy construction of no source".to_string())
        }
        (
            InitializerConstruction::Call {
                initializer,
                arguments,
            },
            args,
        ) => MirInstr::Call {
            dest,
            func: FuncRef::named(initializer),
            raises: None,
            args: args.to_vec(),
            capture_accesses: Vec::new(),
            param_arg_regs: Vec::new(),
            receiver: None,
            instantiated_args: arguments,
            spread: None,
            result: None,
        },
    }
}
