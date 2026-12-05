//! Loading: the byte engine's `FunctionIRBytecode`. Each function is
//! loaded once, before it runs, fixing what upstream's interpreter fixes
//! when it compiles a function: each register's offset in the frame's
//! register block (at the native layout), each variable slot's storage
//! layout, each call's callee index and how it binds each operand, each
//! place's byte offsets, and each op decoded into the [`Op`] the engine
//! runs. An op the engine does not run yet loads as [`Op::Unsupported`],
//! which traps only when control reaches it.

use super::lanes::Shape;
use super::place::{Place, RefPlaces};
use mojito_ast::ast::{InfixOp, PrefixOp};
use mojito_hir::hir::VarId;
use mojito_mir::mir::text::instruction_mnemonic;
use mojito_mir::mir::{
    Const, MirBlock, MirFunction, MirInstr, MirPlace, MirProgram, Raises, Reg, UseMode,
};
use mojito_native_core::layout::{Layout, LayoutCx};
use mojito_types::ct::{CtLane, CtValue};
use mojito_types::mlir::{AtomicOp, Lane, PopOp};
use mojito_types::types::{Ty, TyKind};
use std::cell::RefCell;
use std::collections::HashMap;

/// A concrete program as the engine runs it: each function loaded, by the
/// index its calls name it by.
pub(super) struct LoadedProgram {
    pub(super) functions: Vec<LoadedFunction>,
    /// How each function binds each of its parameter slots, by index.
    bindings: Vec<Vec<Binding>>,
    index: HashMap<String, usize>,
}

impl LoadedProgram {
    /// Load every function of `mir`, laying registers out by `layout`.
    pub(super) fn load(mir: &MirProgram, layout: LayoutCx<'_>) -> Self {
        let index = mir
            .functions
            .iter()
            .enumerate()
            .map(|(at, (name, _))| (name.clone(), at))
            .collect();
        let bindings = mir
            .functions
            .iter()
            .map(|(name, function)| parameter_bindings(name, function, mir))
            .collect();
        let mut loaded = Self {
            functions: Vec::with_capacity(mir.functions.len()),
            bindings,
            index,
        };
        let functions = mir
            .functions
            .iter()
            .enumerate()
            .map(|(at, (_, function))| {
                Loader {
                    program: &loaded,
                    mir,
                    function,
                    layout,
                    bindings: &loaded.bindings[at],
                    int_consts: int_constants(function),
                    references: RefCell::default(),
                }
                .load()
            })
            .collect();
        loaded.functions = functions;
        loaded
    }

    /// The index of the function `name`.
    pub(super) fn index_of(&self, name: &str) -> Option<usize> {
        self.index.get(name).copied()
    }

    /// How the function `index` binds each of its parameter slots.
    pub(super) fn bindings(&self, index: usize) -> &[Binding] {
        &self.bindings[index]
    }
}

/// How a function's parameter slot is bound when it is called, as
/// upstream's argument conventions bind it: the bytes of the operand
/// copied into fresh storage, the caller's storage its operand addresses,
/// or an initializer's `out self` storage, fresh and uninitialized, whose
/// bytes the call returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Binding {
    Value,
    Address,
    Out,
}

/// One loaded function.
pub(super) struct LoadedFunction {
    /// Each register's place in the register block, or `None` for a
    /// register whose type has no native layout, which no op the engine
    /// runs reads or writes.
    pub(super) registers: Vec<Option<Slot>>,
    /// The register block's size in bytes.
    pub(super) block_size: usize,
    /// Each variable slot's storage layout, or why it has none.
    pub(super) variables: Vec<Result<Layout, String>>,
    /// The frame's stack allocation: every slot with a layout at its
    /// offset, as the slots' `pop.stack_allocation`s are laid out in one
    /// native frame. A call binding a slot to its caller's storage
    /// ([`Binding::Address`]) leaves the slot's own bytes unused.
    pub(super) frame: FrameLayout,
    /// Every op of the body, region by region in preorder.
    pub(super) ops: Vec<Op>,
    /// The index in `ops` of each block's first op, by the block's address
    /// in the program the function was loaded from.
    blocks: HashMap<*const MirBlock, usize>,
}

impl LoadedFunction {
    /// The index in `ops` of `block`'s first op.
    pub(super) fn block_base(&self, block: &MirBlock) -> Option<usize> {
        self.blocks.get(&std::ptr::from_ref(block)).copied()
    }
}

/// A frame's stack allocation: its size and alignment, and each variable
/// slot's offset in it.
#[derive(Debug, Default)]
pub(super) struct FrameLayout {
    pub(super) size: u64,
    pub(super) align: u64,
    pub(super) offsets: Vec<Option<u64>>,
}

/// A register's bytes in its frame's register block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Slot {
    pub(super) offset: usize,
    pub(super) size: usize,
}

impl Slot {
    /// The byte range of the block it holds.
    pub(super) const fn range(self) -> std::ops::Range<usize> {
        self.offset..self.offset + self.size
    }
}

/// A register of a lane type, with the lanes it holds.
#[derive(Debug, Clone, Copy)]
pub(super) struct LaneSlot {
    pub(super) slot: Slot,
    pub(super) shape: Shape,
}

/// One decoded op.
#[derive(Debug)]
pub(super) enum Op {
    /// An `if`, `loop`, `match`, or `try`, which the region cursor runs.
    Region,
    /// An op that computes nothing the engine holds: a constant of a
    /// zero-sized register, whose meaning is its type, or one of
    /// `#interp.uninitmem`, which leaves its register unwritten.
    Nothing,
    /// A constant's bytes, encoded when loaded.
    Const { dest: Slot, bytes: Box<[u8]> },
    /// `binary` over lanes, by [`mojito_types::mlir::binary_lane`].
    Binary {
        op: InfixOp,
        a: LaneSlot,
        b: LaneSlot,
        dest: LaneSlot,
        flag: Option<Slot>,
    },
    /// `unary` over lanes, by [`mojito_types::mlir::unary_lane`].
    Unary {
        op: PrefixOp,
        a: LaneSlot,
        dest: LaneSlot,
        flag: Option<Slot>,
    },
    /// A `pop` op over lanes, by the `pop_*_lane` evaluators.
    Pop {
        op: PopOp,
        operands: Vec<LaneSlot>,
        dest: LaneSlot,
    },
    /// An op whose result is its operand's bytes: `pop.dtype.to_ui8` and
    /// `pop.dtype.from_ui8`, the identity on the one-byte code.
    Copy { src: Slot, dest: Slot },
    /// `select`: one operand's bytes, by the `Bool` condition.
    Select {
        condition: Slot,
        on_true: Slot,
        on_false: Slot,
        dest: Slot,
    },
    /// `call` of the function `callee`, each operand bound to its
    /// parameter slot as the callee binds it. `ends` names the variable
    /// whose value the call consumes (a move through its `__moveinit__`),
    /// which holds none once the call returns.
    Call {
        callee: usize,
        operands: Vec<Operand>,
        dest: Option<Slot>,
        flag: Option<Slot>,
        ends: Option<(VarId, usize)>,
    },
    /// `var.declare`: the slot's storage holds no value from here on.
    VarDeclare { var: VarId, size: usize },
    /// `var.store`: the register's bytes stored into the slot.
    VarStore { var: VarId, src: Slot },
    /// `var.use` of the value: a load of the slot, checked when the value
    /// is a scalar, which a move or forward ends.
    VarLoad {
        var: VarId,
        dest: Slot,
        checked: bool,
        ends: bool,
    },
    /// `var.use` borrowing the slot: its address.
    VarAddress { var: VarId, dest: Slot },
    /// `place.load` and `place.move`: a load at the place's address, which
    /// a move ends.
    PlaceLoad {
        place: Place,
        dest: Slot,
        checked: bool,
        ends: bool,
    },
    /// `place.store` and `place.store_ref`: a store at the place's address.
    PlaceStore { place: Place, src: Slot },
    /// `ref.make`: the place's address.
    PlaceAddress { place: Place, dest: Slot },
    /// `ref.read`: a load through the address the reference holds.
    RefRead {
        reference: Slot,
        dest: Slot,
        checked: bool,
    },
    /// `ref.write`: a store through the address the reference holds.
    RefWrite { reference: Slot, value: Slot },
    /// `store_to_mem`: the register's bytes stored into fresh compile-time
    /// memory, whose address is the result.
    StoreToMem { src: Slot, align: u64, dest: Slot },
    /// `pop.offset` and `array.gep`: an address advanced by `stride` bytes
    /// per element of the signed index `delta`.
    Offset {
        pointer: Slot,
        delta: Slot,
        stride: u64,
        dest: Slot,
    },
    /// An atomic access through the address `reference` holds (none for a
    /// fence) to a value of `value`'s layout.
    Atomic {
        op: AtomicOp,
        reference: Option<Slot>,
        operands: Vec<Slot>,
        value: Option<LaneSlot>,
        dest: Option<Slot>,
        /// A `cmpxchg`'s success flag's offset in its result.
        flag_offset: usize,
    },
    /// `mjrt_alloc(size, align)`: a fresh heap allocation's address.
    Alloc {
        size: LaneSlot,
        align: LaneSlot,
        dest: Slot,
    },
    /// `mjrt_free(ptr)`: the heap allocation ends.
    Free { pointer: Slot },
    /// An op the engine does not run yet, with what it is.
    Unsupported(String),
}

/// One operand of a call, as its parameter slot binds it.
#[derive(Debug, Clone, Copy)]
pub(super) enum Operand {
    /// The bytes of a register.
    Value(Slot),
    /// The address a reference register holds.
    Address(Slot),
    /// The bytes a variable slot holds, `size` of them.
    VarValue(VarId, usize),
    /// A variable slot's address.
    VarAddress(VarId),
    /// Fresh `out self` storage.
    Out,
}

/// The loading of one function.
pub(super) struct Loader<'l> {
    program: &'l LoadedProgram,
    pub(super) mir: &'l MirProgram,
    pub(super) function: &'l MirFunction,
    pub(super) layout: LayoutCx<'l>,
    /// How this function binds its own parameter slots.
    pub(super) bindings: &'l [Binding],
    /// The `Int` constants of the function's registers, by register.
    pub(super) int_consts: HashMap<u32, i64>,
    /// The places the function's references address, as loading meets
    /// them in program order.
    pub(super) references: RefCell<RefPlaces>,
}

impl Loader<'_> {
    fn load(&self) -> LoadedFunction {
        let mut registers = vec![None; self.function.n_regs as usize];
        let mut block_size: usize = 0;
        for (reg, slot) in registers.iter_mut().enumerate() {
            let Some(layout) = self
                .function
                .reg_types
                .get(&(reg as u32))
                .and_then(|ty| self.layout.layout_of(ty).ok())
            else {
                continue;
            };
            let offset = block_size.next_multiple_of(layout.align as usize);
            *slot = Some(Slot {
                offset,
                size: layout.size as usize,
            });
            block_size = offset + layout.size as usize;
        }
        let variables: Vec<_> = (0..self.function.n_vars)
            .map(|var| {
                let ty = self.var_type(var as VarId).ok_or_else(|| {
                    format!("the untyped variable slot ${var} of `{}`", self.name())
                })?;
                self.layout
                    .layout_of(ty)
                    .map_err(|error| format!("a variable of type `{ty}` ({error:?})"))
            })
            .collect();
        let frame = Self::frame_layout(&variables);
        let mut loaded = LoadedFunction {
            registers,
            block_size,
            variables,
            frame,
            ops: Vec::new(),
            blocks: HashMap::new(),
        };
        self.load_block(&self.function.body, &mut loaded);
        loaded
    }

    /// The frame allocation holding each slot of `variables` with a
    /// layout.
    fn frame_layout(variables: &[Result<Layout, String>]) -> FrameLayout {
        let mut frame = FrameLayout {
            size: 0,
            align: 1,
            offsets: Vec::with_capacity(variables.len()),
        };
        for layout in variables {
            frame.offsets.push(match layout {
                Ok(layout) => {
                    let offset = frame.size.next_multiple_of(layout.align);
                    frame.size = offset + layout.size;
                    frame.align = frame.align.max(layout.align);
                    Some(offset)
                }
                _ => None,
            });
        }
        frame
    }

    /// Load `block`'s ops in program order, each region op's regions
    /// right after the op, so a reference is decoded after the binding it
    /// reads; a block's ops stay contiguous.
    fn load_block(&self, block: &MirBlock, loaded: &mut LoadedFunction) {
        let base = loaded.ops.len();
        loaded.blocks.insert(std::ptr::from_ref(block), base);
        loaded
            .ops
            .extend(std::iter::repeat_with(|| Op::Nothing).take(block.instrs.len()));
        for (at, instruction) in block.instrs.iter().enumerate() {
            loaded.ops[base + at] = self.decode(instruction, loaded);
            for region in regions(instruction) {
                self.load_block(region, loaded);
            }
        }
    }

    fn decode(&self, instruction: &MirInstr, loaded: &LoadedFunction) -> Op {
        self.try_decode(instruction, loaded).unwrap_or_else(|what| {
            Op::Unsupported(format!(
                "vm-bytes: {}{what}",
                instruction_mnemonic(instruction)
            ))
        })
    }

    /// The op `instruction` is, or what keeps the engine from running it.
    fn try_decode(&self, instruction: &MirInstr, loaded: &LoadedFunction) -> Result<Op, String> {
        let slot = |reg: Reg| {
            loaded
                .registers
                .get(reg.0 as usize)
                .copied()
                .flatten()
                .ok_or_else(|| format!(" of {}", self.described(reg)))
        };
        let lanes = |reg: Reg| -> Result<LaneSlot, String> {
            let shape = self
                .reg_type(reg)
                .and_then(Shape::of)
                .ok_or_else(|| format!(" over {}", self.described(reg)))?;
            Ok(LaneSlot {
                slot: slot(reg)?,
                shape,
            })
        };
        let flag =
            |raises: &Option<Raises>| raises.as_ref().map(|raises| slot(raises.flag)).transpose();
        Ok(match instruction {
            MirInstr::If { .. }
            | MirInstr::Loop { .. }
            | MirInstr::Match { .. }
            | MirInstr::Try { .. } => Op::Region,
            MirInstr::Const {
                k: Const::UninitMem,
                ..
            } => Op::Nothing,
            MirInstr::Const { dest, k } => {
                let dest_slot = slot(*dest)?;
                if dest_slot.size == 0 {
                    Op::Nothing
                } else {
                    let bytes = self
                        .const_bytes(k, *dest, dest_slot)
                        .ok_or_else(|| format!(" into {}", self.described(*dest)))?;
                    Op::Const {
                        dest: dest_slot,
                        bytes,
                    }
                }
            }
            MirInstr::BinOp {
                op,
                dest,
                a,
                b,
                raises,
                ..
            } => Op::Binary {
                op: *op,
                a: lanes(*a)?,
                b: lanes(*b)?,
                dest: lanes(*dest)?,
                flag: flag(raises)?,
            },
            MirInstr::UnOp {
                op,
                dest,
                a,
                raises,
            } => Op::Unary {
                op: *op,
                a: lanes(*a)?,
                dest: lanes(*dest)?,
                flag: flag(raises)?,
            },
            MirInstr::Pop {
                dest, op, operands, ..
            } if op.is_dtype_code() => match operands.as_slice() {
                [src] => Op::Copy {
                    src: slot(*src)?,
                    dest: slot(*dest)?,
                },
                _ => return Err(format!(" `pop.{}` of no one operand", op.mnemonic())),
            },
            MirInstr::Pop {
                dest,
                op: PopOp::PointerToIndex,
                operands,
                ..
            } => match operands.as_slice() {
                [pointer] => self.copy(*pointer, *dest, loaded)?,
                _ => return Err(" `pop.pointer_to_index` of no one operand".to_string()),
            },
            MirInstr::Pop {
                dest,
                op: PopOp::Offset,
                operands,
                ..
            } => match operands.as_slice() {
                [pointer, delta] => Op::Offset {
                    pointer: slot(*pointer)?,
                    delta: self.index_slot(*delta, loaded)?,
                    stride: self.pointee_size(*pointer)?,
                    dest: slot(*dest)?,
                },
                _ => return Err(" `pop.offset` of no pointer and index".to_string()),
            },
            MirInstr::Pop { op, .. } if op.is_string_read() => {
                return Err(format!(" `pop.{}`", op.mnemonic()));
            }
            MirInstr::Pop {
                dest, op, operands, ..
            } => Op::Pop {
                op: *op,
                operands: operands
                    .iter()
                    .map(|operand| lanes(*operand))
                    .collect::<Result<_, _>>()?,
                dest: lanes(*dest)?,
            },
            MirInstr::Select {
                dest,
                condition,
                on_true,
                on_false,
            } => Op::Select {
                condition: slot(*condition)?,
                on_true: slot(*on_true)?,
                on_false: slot(*on_false)?,
                dest: slot(*dest)?,
            },
            MirInstr::Call {
                dest,
                func,
                raises,
                args,
                ..
            } => self.decode_call(&func.0, args, *dest, raises.as_ref(), loaded)?,
            MirInstr::DeclareVar { var } => Op::VarDeclare {
                var: *var,
                size: variable_size(*var, loaded)?,
            },
            MirInstr::DefVar { var, src, .. } => {
                self.record_binding(*var, *src);
                let src = slot(*src)?;
                if src.size != variable_size(*var, loaded)? {
                    return Err(format!(
                        " of {} bytes into {}",
                        src.size,
                        self.described_var(*var)
                    ));
                }
                Op::VarStore { var: *var, src }
            }
            MirInstr::UseVar {
                dest,
                var,
                mode,
                constructor,
            } => self.decode_use_var(*dest, *var, *mode, constructor.as_deref(), loaded)?,
            MirInstr::LoadPlace { dest, place } => {
                let original = place;
                let (mut place, mut ty) = self.place(place, &loaded.registers)?;
                // A load of a whole slot holding an address, into a
                // register typed as its referent, reads through it.
                if let TyKind::Ref(reference) = ty.kind()
                    && self.holds_reference(original)
                    && self
                        .reg_type(*dest)
                        .is_some_and(|loaded| !matches!(loaded.kind(), TyKind::Ref(_)))
                {
                    let referent = reference.referent.clone();
                    place.steps.push(super::place::Step::Deref);
                    ty = referent;
                }
                self.place_load(place, &ty, *dest, false, loaded)?
            }
            MirInstr::MovePlace { dest, place } => {
                let (place, ty) = self.place(place, &loaded.registers)?;
                self.place_load(place, &ty, *dest, true, loaded)?
            }
            MirInstr::Store { place, src } => {
                let (place, ty) = self.place(place, &loaded.registers)?;
                let src = slot(*src)?;
                self.same_size(src, &ty)?;
                Op::PlaceStore { place, src }
            }
            MirInstr::StoreRef { place, reference } => {
                let (place, _) = self.place(place, &loaded.registers)?;
                Op::PlaceStore {
                    place,
                    src: slot(*reference)?,
                }
            }
            MirInstr::MakeRef { dest, place } => {
                let original = place;
                let (mut place, ty) = self.place(place, &loaded.registers)?;
                // A whole slot holding an address re-borrows: the made
                // reference is the address the slot stores.
                let ty = match ty.kind() {
                    TyKind::Ref(reference) if self.holds_reference(original) => {
                        place.steps.push(super::place::Step::Deref);
                        reference.referent.clone()
                    }
                    _ => ty,
                };
                self.record_made_reference(*dest, original, ty);
                Op::PlaceAddress {
                    place,
                    dest: slot(*dest)?,
                }
            }
            MirInstr::ReadRef { dest, reference } => Op::RefRead {
                reference: slot(*reference)?,
                dest: slot(*dest)?,
                checked: self.reg_type(*dest).is_some_and(scalar),
            },
            MirInstr::WriteRef { reference, value } => Op::RefWrite {
                reference: slot(*reference)?,
                value: slot(*value)?,
            },
            MirInstr::StoreToMem { dest, src } => {
                let align = self
                    .reg_type(*src)
                    .and_then(|ty| self.layout.layout_of(ty).ok())
                    .ok_or_else(|| format!(" of {}", self.described(*src)))?
                    .align;
                Op::StoreToMem {
                    src: slot(*src)?,
                    align,
                    dest: slot(*dest)?,
                }
            }
            MirInstr::PointerConvert { dest, value } | MirInstr::PointerBitcast { dest, value } => {
                self.copy(*value, *dest, loaded)?
            }
            MirInstr::ArrayGep { dest, array, index } => {
                let element = self
                    .reg_type(*array)
                    .and_then(|ty| match ty.kind() {
                        TyKind::KgenPointer { element, .. } => match element.kind() {
                            TyKind::PopArray { element, .. } => Some(element.clone()),
                            _ => None,
                        },
                        _ => None,
                    })
                    .ok_or_else(|| format!(" of {}", self.described(*array)))?;
                Op::Offset {
                    pointer: slot(*array)?,
                    delta: self.index_slot(*index, loaded)?,
                    stride: self
                        .layout
                        .layout_of(&element)
                        .map_err(|error| format!(" of a `{element}` element ({error:?})"))?
                        .size,
                    dest: slot(*dest)?,
                }
            }
            MirInstr::Atomic {
                dest,
                op,
                reference,
                operands,
                ..
            } => self.decode_atomic(*op, *dest, *reference, operands, loaded)?,
            MirInstr::ExternalCall { dest, symbol, args } => {
                match (symbol.as_str(), args.as_slice()) {
                    ("mjrt_alloc", [size, align]) => Op::Alloc {
                        size: lanes(*size)?,
                        align: lanes(*align)?,
                        dest: slot(*dest)?,
                    },
                    ("mjrt_free", [pointer]) => Op::Free {
                        pointer: slot(*pointer)?,
                    },
                    (symbol, _) => return Err(format!(" of `{symbol}`")),
                }
            }
            _ => return Err(String::new()),
        })
    }

    /// A direct call, each operand bound as the callee binds its
    /// parameter slot ([`Binding`]): an initializer's `out self` takes no
    /// operand, and every other slot takes the next, a by-address slot's a
    /// reference to the caller's storage.
    fn decode_call(
        &self,
        name: &str,
        args: &[Reg],
        dest: Reg,
        raises: Option<&Raises>,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let callee = self
            .program
            .index_of(name)
            .ok_or_else(|| format!(" of `{name}`, which the program does not define"))?;
        let bindings = self.program.bindings(callee);
        let explicit = bindings
            .iter()
            .filter(|binding| **binding != Binding::Out)
            .count();
        if args.len() != explicit {
            return Err(format!(
                " of `{name}`, binding {} operands to {explicit} parameters",
                args.len()
            ));
        }
        let slot = |reg: Reg| {
            loaded
                .registers
                .get(reg.0 as usize)
                .copied()
                .flatten()
                .ok_or_else(|| format!(" of `{name}`, passing {}", self.described(reg)))
        };
        let mut args = args.iter();
        let operands = bindings
            .iter()
            .map(|binding| {
                Ok(match binding {
                    Binding::Out => Operand::Out,
                    Binding::Value => Operand::Value(slot(*args.next().unwrap_or(&dest))?),
                    // A value register bound to a by-address slot (an
                    // owned memory-only operand, a `deinit` one) is copied
                    // into the callee's storage, which then owns it.
                    Binding::Address => {
                        let arg = *args.next().unwrap_or(&dest);
                        if self.reg_type(arg).is_some_and(address) {
                            Operand::Address(slot(arg)?)
                        } else {
                            Operand::Value(slot(arg)?)
                        }
                    }
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        // A `Never` result is never written: its call does not return.
        let dest = match self.reg_type(dest) {
            Some(ty) if !matches!(ty.kind(), TyKind::Never) => Some(slot(dest)?),
            _ => None,
        };
        let flag = raises.map(|raises| slot(raises.flag)).transpose()?;
        Ok(Op::Call {
            callee,
            operands,
            dest,
            flag,
            ends: None,
        })
    }

    /// `var.use`: a load of the slot, its address for a borrow the
    /// register holds as a reference, or a call of the `__copyinit__` or
    /// `__moveinit__` the use names, binding `out self` and the slot.
    fn decode_use_var(
        &self,
        dest: Reg,
        var: VarId,
        mode: UseMode,
        constructor: Option<&str>,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let dest_slot = loaded
            .registers
            .get(dest.0 as usize)
            .copied()
            .flatten()
            .ok_or_else(|| format!(" into {}", self.described(dest)))?;
        let size = variable_size(var, loaded)?;
        if let Some(constructor) = constructor {
            let callee = self.program.index_of(constructor).ok_or_else(|| {
                format!(" through `{constructor}`, which the program does not define")
            })?;
            let source = match self.program.bindings(callee) {
                [Binding::Out, Binding::Address] => Operand::VarAddress(var),
                [Binding::Out, Binding::Value] => Operand::VarValue(var, size),
                _ => return Err(format!(" through `{constructor}`, which is no constructor")),
            };
            return Ok(Op::Call {
                callee,
                operands: vec![Operand::Out, source],
                dest: Some(dest_slot),
                flag: None,
                ends: mode.moves().then_some((var, size)),
            });
        }
        let dest_ty = self.reg_type(dest);
        if matches!(mode, UseMode::BorrowShared | UseMode::BorrowMut)
            && dest_ty.is_some_and(|ty| matches!(ty.kind(), TyKind::Ref(_)))
        {
            return Ok(Op::VarAddress {
                var,
                dest: dest_slot,
            });
        }
        if dest_slot.size != size {
            return Err(format!(
                " of {} into a {}-byte register",
                self.described_var(var),
                dest_slot.size
            ));
        }
        Ok(Op::VarLoad {
            var,
            dest: dest_slot,
            checked: dest_ty.is_some_and(scalar),
            ends: mode.moves(),
        })
    }

    /// A load at `place`, which designates storage of `ty`, into `dest`.
    fn place_load(
        &self,
        place: Place,
        ty: &Ty,
        dest: Reg,
        ends: bool,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let dest_slot = loaded
            .registers
            .get(dest.0 as usize)
            .copied()
            .flatten()
            .ok_or_else(|| format!(" into {}", self.described(dest)))?;
        self.same_size(dest_slot, ty)?;
        Ok(Op::PlaceLoad {
            place,
            dest: dest_slot,
            checked: scalar(ty),
            ends,
        })
    }

    /// An atomic access: its address register, its operands, and its
    /// result, laid out as the value it accesses.
    fn decode_atomic(
        &self,
        op: AtomicOp,
        dest: Reg,
        reference: Option<Reg>,
        operands: &[Reg],
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let slot = |reg: Reg| {
            loaded
                .registers
                .get(reg.0 as usize)
                .copied()
                .flatten()
                .ok_or_else(|| format!(" of {}", self.described(reg)))
        };
        let value_reg = match op {
            AtomicOp::Load => Some(dest),
            AtomicOp::Fence => None,
            _ => operands.first().copied(),
        };
        let value = value_reg
            .map(|reg| {
                let shape = self.reg_type(reg).and_then(Shape::of);
                Ok::<_, String>((slot(reg)?, shape))
            })
            .transpose()?;
        let lanes = match (op, value) {
            (AtomicOp::Rmw(bin_op), Some((slot, shape)))
                if bin_op != mojito_types::mlir::AtomicBinOp::Xchg =>
            {
                Some(LaneSlot {
                    slot,
                    shape: shape.ok_or_else(|| format!(" of {}", self.described(dest)))?,
                })
            }
            (_, Some((slot, _))) => Some(LaneSlot {
                slot,
                shape: Shape {
                    dtype: mojito_ast::ast::Dtype::UInt8,
                    width: slot.size,
                },
            }),
            (_, None) => None,
        };
        let flag_offset = match (op, self.reg_type(dest).map(Ty::kind)) {
            (AtomicOp::Cmpxchg { .. }, Some(TyKind::Tuple(elements))) => {
                let layout = self
                    .layout
                    .struct_layout(elements)
                    .map_err(|error| format!(" into a `cmpxchg` result ({error:?})"))?;
                usize::try_from(layout.offsets.get(1).copied().unwrap_or(0)).unwrap_or(0)
            }
            (AtomicOp::Cmpxchg { .. }, _) => {
                return Err(format!(" into {}", self.described(dest)));
            }
            _ => 0,
        };
        let dest = match op {
            AtomicOp::Load | AtomicOp::Rmw(_) | AtomicOp::Cmpxchg { .. } => Some(slot(dest)?),
            AtomicOp::Store | AtomicOp::Fence => None,
        };
        Ok(Op::Atomic {
            op,
            reference: reference.map(slot).transpose()?,
            operands: operands
                .iter()
                .map(|reg| slot(*reg))
                .collect::<Result<_, _>>()?,
            value: lanes,
            dest,
            flag_offset,
        })
    }

    /// `value`'s bytes as `dest`'s, which has its layout.
    fn copy(&self, value: Reg, dest: Reg, loaded: &LoadedFunction) -> Result<Op, String> {
        let slot = |reg: Reg| {
            loaded
                .registers
                .get(reg.0 as usize)
                .copied()
                .flatten()
                .ok_or_else(|| format!(" of {}", self.described(reg)))
        };
        let (src, dest) = (slot(value)?, slot(dest)?);
        if src.size != dest.size {
            return Err(format!(" of {} bytes into {} bytes", src.size, dest.size));
        }
        Ok(Op::Copy { src, dest })
    }

    /// The register of a signed index, an `Int` or `index` one.
    fn index_slot(&self, reg: Reg, loaded: &LoadedFunction) -> Result<Slot, String> {
        loaded
            .registers
            .get(reg.0 as usize)
            .copied()
            .flatten()
            .filter(|slot| slot.size == 8)
            .ok_or_else(|| format!(" indexed by {}", self.described(reg)))
    }

    /// The element size of the pointer register `pointer`.
    fn pointee_size(&self, pointer: Reg) -> Result<u64, String> {
        let element = self
            .reg_type(pointer)
            .and_then(|ty| {
                ty.kind()
                    .address_parts()
                    .map(|(element, _)| element.clone())
            })
            .ok_or_else(|| format!(" of {}", self.described(pointer)))?;
        self.layout
            .layout_of(&element)
            .map(|layout| layout.size)
            .map_err(|error| format!(" of a `{element}` element ({error:?})"))
    }

    /// Whether `slot` holds a value of `ty`'s size.
    fn same_size(&self, slot: Slot, ty: &Ty) -> Result<(), String> {
        let layout = self
            .layout
            .layout_of(ty)
            .map_err(|error| format!(" of `{ty}` ({error:?})"))?;
        if layout.size as usize == slot.size {
            Ok(())
        } else {
            Err(format!(
                " of `{ty}` ({} bytes) through a {}-byte register",
                layout.size, slot.size
            ))
        }
    }

    /// Whether `place` is a whole slot holding an address by declaration.
    fn holds_reference(&self, place: &MirPlace) -> bool {
        mojito_mir::mir::place_holds_reference(place, self.function.binds_address(place.root))
    }

    fn var_type(&self, var: VarId) -> Option<&Ty> {
        self.function.var_tys.get(&var)
    }

    fn name(&self) -> &str {
        self.mir
            .functions
            .iter()
            .find(|(_, function)| std::ptr::eq(function, self.function))
            .map_or("", |(name, _)| name)
    }

    /// The variable slot `var` described by its type.
    fn described_var(&self, var: VarId) -> String {
        self.var_type(var).map_or_else(
            || format!("the untyped variable slot ${var}"),
            |ty| format!("a `{ty}` variable"),
        )
    }

    /// The bytes of the constant `k` held in `dest`, at its layout, when
    /// it is a scalar or a dtype code.
    fn const_bytes(&self, k: &Const, dest: Reg, slot: Slot) -> Option<Box<[u8]>> {
        if let Const::Dtype(dtype) = k {
            return (slot.size == 1).then(|| Box::from([dtype.code()]));
        }
        if let Const::Value(CtValue::Dtype(dtype)) = k {
            return (slot.size == 1).then(|| Box::from([dtype.code()]));
        }
        let shape = self.reg_type(dest).and_then(Shape::of)?;
        let lane = match k {
            Const::Int(value) => Lane::Int(i128::from(*value)),
            Const::Float(value) => Lane::Float(*value),
            Const::Bool(value) => Lane::Bool(*value),
            Const::Value(value) => return value_bytes(value, shape, slot),
            _ => return None,
        };
        let lane = fit(lane, shape)?;
        Some(shape.bytes(&vec![lane; shape.width], slot.size).into())
    }

    fn reg_type(&self, reg: Reg) -> Option<&Ty> {
        self.function.reg_types.get(&reg.0)
    }

    /// `reg` described by its type, for an unsupported op's report.
    fn described(&self, reg: Reg) -> String {
        self.reg_type(reg).map_or_else(
            || format!("the untyped register %r{}", reg.0),
            |ty| format!("`{ty}`"),
        )
    }
}

/// How the function `name` binds each of its parameter slots: an
/// initializer's receiver is its `out self` storage, a `mut` or `ref`
/// parameter and a `read` one of a memory-only type are the caller's
/// storage ([`mojito_mir::mir::address_parameters`]), and any other is the
/// operand's value.
fn parameter_bindings(name: &str, function: &MirFunction, mir: &MirProgram) -> Vec<Binding> {
    let by_address = mojito_mir::mir::address_parameters(function, &mir.declarations);
    let out_self = mojito_symbol::symbol::is_initializer_symbol(name);
    (0..function.n_params)
        .map(|slot| {
            if slot == 0 && out_self {
                Binding::Out
            } else if function.ref_params.get(slot).copied().unwrap_or(false)
                || by_address.get(slot).copied().unwrap_or(false)
            {
                Binding::Address
            } else {
                Binding::Value
            }
        })
        .collect()
}

/// The size of the variable slot `var`'s storage.
fn variable_size(var: VarId, loaded: &LoadedFunction) -> Result<usize, String> {
    loaded
        .variables
        .get(var as usize)
        .ok_or_else(|| format!(" of the absent variable slot ${var}"))?
        .as_ref()
        .map(|layout| layout.size as usize)
        .map_err(|what| format!(" of {what}"))
}

/// Whether a value of `ty` is read as a scalar, whose every byte must hold
/// a value: lanes, or an address.
fn scalar(ty: &Ty) -> bool {
    Shape::of(ty).is_some() || address(ty)
}

/// Whether a value of `ty` is an address: a reference or a pointer.
fn address(ty: &Ty) -> bool {
    ty.kind().address_parts().is_some()
}

/// The `Int` constants `function`'s registers hold, by register.
fn int_constants(function: &MirFunction) -> HashMap<u32, i64> {
    fn visit(block: &MirBlock, constants: &mut HashMap<u32, i64>) {
        for instruction in &block.instrs {
            if let MirInstr::Const {
                dest,
                k: Const::Int(value) | Const::Value(CtValue::Int(value)),
            } = instruction
            {
                constants.insert(dest.0, *value);
            }
            for region in regions(instruction) {
                visit(region, constants);
            }
        }
    }
    let mut constants = HashMap::new();
    visit(&function.body, &mut constants);
    constants
}

/// The regions of the region op `instruction`, in the order the cursor
/// names them.
fn regions(instruction: &MirInstr) -> Vec<&MirBlock> {
    match instruction {
        MirInstr::If {
            then,
            elifs,
            orelse,
            ..
        } => std::iter::once(&**then)
            .chain(elifs.iter().flat_map(|elif| [&elif.cond, &elif.then]))
            .chain(std::iter::once(&**orelse))
            .collect(),
        MirInstr::Loop { body, .. } => vec![body],
        MirInstr::Match { cases, orelse, .. } => cases
            .iter()
            .map(|case| &case.body)
            .chain(std::iter::once(&**orelse))
            .collect(),
        MirInstr::Try {
            body,
            handler,
            orelse,
            ..
        } => std::iter::once(&**body)
            .chain(handler.as_deref())
            .chain(orelse.as_deref())
            .collect(),
        _ => Vec::new(),
    }
}

/// The bytes of the closed scalar or vector `value` in `shape`.
fn value_bytes(value: &CtValue, shape: Shape, slot: Slot) -> Option<Box<[u8]>> {
    let lanes: Vec<Lane> = match value {
        CtValue::Int(value) | CtValue::Index(value) => vec![Lane::Int(i128::from(*value))],
        CtValue::UInt(value) => vec![Lane::Int(i128::from(*value))],
        CtValue::Float(bits) => vec![Lane::Float(f64::from_bits(*bits))],
        CtValue::Bool(value) => vec![Lane::Bool(*value)],
        CtValue::Simd { lanes, .. } => lanes
            .iter()
            .map(|lane| match lane {
                CtLane::Int(value) => Lane::Int(*value),
                CtLane::Float(bits) => Lane::Float(f64::from_bits(*bits)),
                CtLane::Bool(value) => Lane::Bool(*value),
            })
            .collect(),
        _ => return None,
    };
    let lanes = match lanes.as_slice() {
        [lane] => vec![*lane; shape.width],
        _ if lanes.len() == shape.width => lanes,
        _ => return None,
    };
    let lanes = lanes
        .into_iter()
        .map(|lane| fit(lane, shape))
        .collect::<Option<Vec<_>>>()?;
    Some(shape.bytes(&lanes, slot.size).into())
}

/// `lane` as a lane of `shape`'s dtype, when it is one of its kind: an
/// integer wraps to its width, and a float rounds to its format.
fn fit(lane: Lane, shape: Shape) -> Option<Lane> {
    let dtype = shape.dtype;
    match lane {
        Lane::Int(value) if dtype == mojito_ast::ast::Dtype::Bool => Some(Lane::Bool(value != 0)),
        Lane::Int(value) if !dtype.is_float() => {
            Some(Lane::Int(mojito_types::ct::wrap_lane(dtype, value)))
        }
        Lane::Float(value) if dtype.is_float() => Some(Lane::Float(dtype.round_lane(value))),
        Lane::Bool(value) if dtype == mojito_ast::ast::Dtype::Bool => Some(Lane::Bool(value)),
        _ => None,
    }
}
