//! The destructors a body runs without naming them.
//!
//! Upstream's destructor insertion leaves a call to the destructor at each
//! point a value dies, so a symbol walk reaches it. A `drop.var`, a
//! `drop.place`, a `drop.reg`, a cleanup-list drop, a storage destroy, and
//! an owned closure capture name the destructor they run on the whole value, which a symbol walk follows, and that
//! destructor's body names its fields'; the rest of what a body tears down
//! names none, and the VM and the native backend find the struct's
//! `__deinit__` from the value's type. This module answers which structs
//! those are: the types a consumed residue or a teardown naming no
//! destructor tears down whole, and every field type such a teardown may
//! reach field by field.

use crate::mir::{MirBlock, MirFunction, MirInstr, MirPlace, instruction_regions};
use mojito_hir::hir::VarId;
pub use mojito_ir::lifecycle_rules::{Destroyed, StructFields, close_over_fields};
use mojito_types::types::Ty;
use std::collections::HashMap;

/// What the body `function` destroys without naming a destructor.
///
/// That is a whole value its drops naming no destructor tear down, the fields of a value it consumes, and, through
/// `fields`, every field of a struct those reach, since a struct without a
/// destructor, or a partly moved one, drops its fields one by one.
/// [`Destroyed::named`] holds the drops naming theirs, whose fields the
/// named destructor's own body reaches.
pub fn destroyed_structs(function: &MirFunction, fields: &StructFields<'_>) -> Destroyed {
    let mut walk = Walk {
        var_tys: &function.var_tys,
        reg_tys: &function.reg_types,
        pending: Vec::new(),
        named: Vec::new(),
    };
    walk.block(&function.body);
    Destroyed {
        named: walk.named,
        ..close_over_fields(walk.pending, fields)
    }
}

/// The types a body's instructions tear down, each beside whether the
/// whole value dies (its destructor may run) or only its fields.
struct Walk<'f> {
    var_tys: &'f HashMap<VarId, Ty>,
    reg_tys: &'f HashMap<u32, Ty>,
    pending: Vec<(Ty, bool)>,
    named: Vec<(Ty, String)>,
}

impl Walk<'_> {
    fn block(&mut self, block: &MirBlock) {
        for instruction in &block.instrs {
            self.instruction(instruction);
            for region in instruction_regions(instruction) {
                self.block(region);
            }
        }
    }

    fn instruction(&mut self, instruction: &MirInstr) {
        match instruction {
            // A drop naming its destructor reaches it by symbol, and its
            // fields through that destructor's body.
            MirInstr::DropVar { var, destructor } => match destructor {
                Some(destructor) => self.named(self.var_tys.get(var), Some(destructor)),
                None => self.var(*var, true),
            },
            MirInstr::Drop { reg, destructor } => match destructor {
                Some(destructor) => self.named(self.reg_tys.get(&reg.0), Some(destructor)),
                None => {
                    if let Some(ty) = self.reg_tys.get(&reg.0) {
                        self.pending.push((ty.clone(), true));
                    }
                }
            },
            MirInstr::ConsumeVar { var } => self.var(*var, false),
            MirInstr::DropPlace { place, destructor } => match destructor {
                Some(destructor) => self.named(place.ty.as_ref(), Some(destructor)),
                None => self.place(place, true),
            },
            MirInstr::PointerStorageDestroy {
                element,
                destructor,
                ..
            } => match destructor {
                Some(destructor) => self.named(Some(element), Some(destructor)),
                None => self.pending.push((element.clone(), true)),
            },
            MirInstr::CallParam { callee, .. } if crate::mir::is_destroy_witness(callee) => {
                self.pending.push((callee.ty.clone(), true));
            }
            _ => {}
        }
    }

    /// A teardown of a value of type `ty` naming `destructor`.
    fn named(&mut self, ty: Option<&Ty>, destructor: Option<&str>) {
        if let (Some(ty), Some(destructor)) = (ty, destructor) {
            self.named.push((ty.clone(), destructor.to_owned()));
        }
    }

    fn var(&mut self, var: VarId, whole: bool) {
        if let Some(ty) = self.var_tys.get(&var) {
            self.pending.push((ty.clone(), whole));
        }
    }

    fn place(&mut self, place: &MirPlace, whole: bool) {
        match place
            .ty
            .as_ref()
            .or_else(|| place.projection_tys.last())
            .or_else(|| place.root_ty.as_ref().filter(|_| place.proj.is_empty()))
        {
            Some(ty) => self.pending.push((ty.clone(), whole)),
            None if place.proj.is_empty() => self.var(place.root, whole),
            None => {}
        }
    }
}
