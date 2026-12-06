//! Loading: the VM's `FunctionIRBytecode`. Each function is
//! loaded once, before it runs, fixing what upstream's interpreter fixes
//! when it compiles a function: each register's offset in the frame's
//! register block (at the native layout), each variable slot's storage
//! layout, each call's callee index and how it binds each operand, each
//! place's byte offsets, and each op decoded into the [`Op`] the engine
//! runs. An op the engine does not run loads as [`Op::Unsupported`], which
//! traps only when control reaches it.

use super::host::Callee;
use super::lanes::Shape;
use super::place::{Place, RefPlaces};
use crate::runtime::ERROR_MESSAGE_FIELD;
use mojito_ast::ast::{InfixOp, PrefixOp};
use mojito_hir::hir::VarId;
use mojito_mir::mir::text::instruction_mnemonic;
use mojito_mir::mir::{
    Const, MirBlock, MirFunction, MirInstr, MirPlace, MirProgram, Raises, Reg, UseMode,
};
use mojito_native_core::layout::{Layout, LayoutCx};
use mojito_native_core::materialize::Image;
use mojito_types::ct::{CtLane, CtValue};
use mojito_types::llvm_intrinsic::LlvmIntrinsic;
use mojito_types::mlir::{AtomicOp, Lane, PopOp, SimdReduction};
use mojito_types::types::{Ty, TyKind};
use std::cell::{Cell, RefCell};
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
    /// Whether each register is of a type with no native layout (a
    /// `!kgen.target`, a `!kgen.deferred`), which the frame's attribute
    /// table holds, as upstream's interpreter holds an attribute.
    pub(super) attributes: Vec<bool>,
    /// The register block's size in bytes.
    pub(super) block_size: usize,
    /// Each variable slot's storage layout, or why it has none.
    pub(super) variables: Vec<Result<Layout, String>>,
    /// The frame's stack allocation: every slot with a layout at its
    /// offset, as the slots' `pop.stack_allocation`s are laid out in one
    /// native frame, then the storage of each `pop.stack_allocation` op.
    /// A call binding a slot to its caller's storage ([`Binding::Address`])
    /// leaves the slot's own bytes unused.
    pub(super) frame: FrameLayout,
    /// Each `pop.stack_allocation` op's storage, by its result register:
    /// its index among the frame's addresses (after every slot's), and its
    /// size, or why it has no layout.
    allocations: HashMap<u32, Result<(usize, usize), String>>,
    /// Every op of the body, region by region in preorder.
    pub(super) ops: Vec<Op>,
    /// A raising function's error slot: what a `lit.error_return` hands
    /// its caller.
    pub(super) error: Option<ErrorSlot>,
    /// The error slots a raise writes an `Error` (or a `String`, which a
    /// raise converts to one) into, which the lifecycle log traces: the
    /// function's own, and each `try`'s.
    pub(super) traces: HashMap<VarId, Trace>,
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

/// A raising function's error slot, and how an error it raises out of
/// the program reads.
#[derive(Debug)]
pub(super) struct ErrorSlot {
    pub(super) var: VarId,
    pub(super) report: Report,
}

/// How the lifecycle log reads a traced error slot: the offset of the
/// message `String` in the error it holds, and whether a `try` catches
/// into it, as Pliron's trace lane logs a raise and a catch.
#[derive(Debug, Clone, Copy)]
pub(super) struct Trace {
    pub(super) message: u64,
    pub(super) catch: bool,
}

/// How an error escaping the program reads in its `unhandled error:`
/// report, as the native runtime's `mjrt_unhandled_error` prints it.
#[derive(Debug)]
pub(super) enum Report {
    /// An `Error`: the `String` message at this offset, in any of its
    /// forms.
    Message(u64),
    /// A struct with no fields (`StopIteration`), read as its `Name()`.
    Named(String),
    /// An error with no message: what keeps it from one.
    Unreported(String),
}

/// A raising call's raise edge: the `Bool` register a raise sets, and the
/// variable slot it writes its error into, and that slot's size.
#[derive(Debug, Clone, Copy)]
pub(super) struct Edge {
    pub(super) flag: Slot,
    pub(super) error: VarId,
    pub(super) size: usize,
    /// The trace of the `try` slot the edge catches into, when traced.
    pub(super) catch: Option<Trace>,
}

/// A frame's stack allocation: its size and alignment, and the offset in
/// it of each variable slot, then of each `pop.stack_allocation` op's
/// storage.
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
    /// zero-sized register, whose meaning is its type.
    Nothing,
    /// `#interp.uninitmem`: its register holds no value.
    Uninit { dest: Slot },
    /// A constant of a type with no native layout, held in the frame's
    /// attribute table, as upstream's interpreter holds an attribute: legal
    /// only under compile-time evaluation.
    Attribute { dest: Reg, value: Box<CtValue> },
    /// A constant's bytes, encoded when loaded.
    Const { dest: Slot, bytes: Box<[u8]> },
    /// A constant the materializer imaged when loaded: its bytes with
    /// their init mask, each relocation resolved over the address space
    /// when it runs (interned text, a function's code, fresh memory).
    Materialize { dest: Slot, image: Box<Image> },
    /// `param_list.address`: the address of a read-only constant
    /// allocation of `align` holding the elements' image, written the first
    /// time the op runs and reused after.
    ConstantAddress {
        dest: Slot,
        image: Box<Image>,
        align: u64,
        address: Cell<u64>,
    },
    /// `closure.make`: the callable `{invoke, env}`, `invoke` the code of
    /// `function` and `env` a record of one address per captured place,
    /// stack storage of the creating frame (null when nothing is
    /// captured).
    MakeClosure {
        dest: Slot,
        function: usize,
        captures: Vec<Place>,
    },
    /// `call.indirect` through the callable in `callee`: the function its
    /// `invoke` names, bound its `out self` when it is an initializer, then
    /// each address its environment holds, then each operand.
    CallIndirect {
        callee: Slot,
        operands: Vec<IndirectOperand>,
        dest: Option<Slot>,
        raises: Option<Edge>,
    },
    /// `external_call` of a libc allowlist callee or a runtime entry point
    /// other than the heap's, over its operands' bytes.
    External {
        callee: Callee,
        args: Vec<Slot>,
        dest: Option<Slot>,
    },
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
    /// An op whose result is its operand's bytes and init mask:
    /// `pop.dtype.to_ui8` and `pop.dtype.from_ui8`, the identity on the
    /// one-byte code, an address retyped, and a `value.copy` naming no
    /// constructor, a copy bit for bit.
    Copy { src: Slot, dest: Slot },
    /// A value built of parts: `struct.create`, `array.create`,
    /// `array.repeat`, and a `variant.make` or `variant.copy` whose
    /// payload is copied bit for bit. Each part is written at its offset
    /// in `dest`, and every other byte (padding, the tail of a narrower
    /// alternative) holds no value.
    Assemble { dest: Slot, parts: Vec<Part> },
    /// `array.replace`: `src`'s bytes with `value`'s at `offset`.
    Replace {
        src: Slot,
        value: Slot,
        offset: usize,
        dest: Slot,
    },
    /// A part of a value: `field.get` of a value, `struct.extract`,
    /// `array.get`, and `variant.take`, `src` being the range of the
    /// operand register the part is at. The part's bytes carry their init
    /// mask, as an extraction of an undefined value is undefined, not a
    /// trap: an op computing with it traps ([`Op::uses`]).
    Extract { src: Slot, dest: Slot },
    /// `variant.get`: the payload, `Extract`ed under a guard that the
    /// `Variant` holds alternative `tag`. `names` are the alternatives'
    /// types, which a mismatch names.
    VariantGet {
        variant: Slot,
        tag: u32,
        payload: Slot,
        dest: Slot,
        names: Box<[String]>,
    },
    /// `variant.is`: whether the `Variant` holds alternative `tag`.
    VariantIs { variant: Slot, tag: u32, dest: Slot },
    /// `variant.tag`: the alternative the `Variant` holds, as an `Int`.
    VariantTag { variant: Slot, dest: Slot },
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
    /// which holds none once the call returns. `variant` is the `Variant`
    /// register whose payload `dest` is, when the call is the constructor
    /// a `variant.make` or `variant.copy` names, and the alternative it
    /// holds: its tag is written before the call.
    Call {
        callee: usize,
        operands: Vec<Operand>,
        dest: Option<Slot>,
        raises: Option<Edge>,
        ends: Option<(VarId, usize)>,
        variant: Option<(Slot, u32)>,
        /// The result register when it holds an attribute
        /// ([`LoadedFunction::attributes`]).
        attribute: Option<Reg>,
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
    /// `ref.read`, `pop.load`, and `field.get` through a reference: a
    /// load `offset` bytes past the address the reference holds.
    RefRead {
        reference: Slot,
        offset: u64,
        dest: Slot,
        checked: bool,
    },
    /// `ref.write` and `pop.store`: a store through the address the
    /// reference holds.
    RefWrite { reference: Slot, value: Slot },
    /// `pop.stack_allocation`: the address of the op's own `size`-byte
    /// storage in the frame, the frame address `site` names, which holds
    /// no value from here on. One op reuses its storage each time it runs,
    /// as a native frame's hoisted `alloca` does.
    StackAllocation {
        site: usize,
        size: usize,
        dest: Slot,
    },
    /// `kgen.struct.gep`, `pop.variant.bitcast`, and
    /// `pop.variant.discr_gep`: the address `offset` bytes past the one
    /// `pointer` holds.
    Gep {
        pointer: Slot,
        offset: u64,
        dest: Slot,
    },
    /// `store_to_mem`: the register's bytes stored into fresh compile-time
    /// memory, whose address is the result. `held` is the type stored,
    /// which a frozen address into the memory reads it at.
    StoreToMem {
        src: Slot,
        align: u64,
        dest: Slot,
        held: Option<Ty>,
    },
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
    /// `element` is the pointee its result is typed at, which a frozen
    /// pointer into the allocation reads it at.
    Alloc {
        size: LaneSlot,
        align: LaneSlot,
        dest: Slot,
        element: Option<Ty>,
    },
    /// `mjrt_free(ptr)`: the heap allocation ends.
    Free { pointer: Slot },
    /// `is_run_in_comptime_interpreter`: whether a compile-time evaluation
    /// runs the frame.
    InComptimeInterpreter { dest: Slot },
    /// `simd.make`: each element's one lane by
    /// [`mojito_types::mlir::splat_lane`], one element in every lane.
    Splat {
        elements: Vec<LaneSlot>,
        dest: LaneSlot,
    },
    /// `simd.cast`: each lane by [`mojito_types::mlir::cast_lane`].
    Cast { a: LaneSlot, dest: LaneSlot },
    /// `simd.bitcast`: the operand's first `bits` bits, which are all it
    /// holds its lanes in, every other bit of `dest` clear.
    Bitcast { src: Slot, bits: usize, dest: Slot },
    /// `simd.shuffle`: lane `i` is lane `mask[i]` of the sources' lanes
    /// laid end to end.
    Shuffle {
        sources: Vec<LaneSlot>,
        mask: Box<[usize]>,
        dest: LaneSlot,
    },
    /// `simd.select`: each lane `on_true`'s where the `bool` `mask`'s lane
    /// is set, else `on_false`'s.
    LaneSelect {
        mask: LaneSlot,
        on_true: LaneSlot,
        on_false: LaneSlot,
        dest: LaneSlot,
    },
    /// `simd.extract`: lane `index` of `value`, which must be one of its
    /// lanes.
    LaneExtract {
        value: LaneSlot,
        index: Slot,
        dest: LaneSlot,
    },
    /// `simd.insert`: `value` with lane `index` the `element`'s one lane.
    LaneInsert {
        value: LaneSlot,
        element: LaneSlot,
        index: Slot,
        dest: LaneSlot,
    },
    /// `simd.reduce`: the and or or of an integer or `bool` vector's
    /// lanes.
    Reduce {
        op: SimdReduction,
        value: LaneSlot,
        dest: LaneSlot,
    },
    /// `llvm.intrinsic`, by [`mojito_types::llvm_intrinsic::evaluate`]:
    /// each result vector at its part of the result register, none for
    /// `NoneType`.
    Intrinsic {
        intrinsic: LlvmIntrinsic,
        operands: Vec<LaneSlot>,
        results: Vec<LaneSlot>,
    },
    /// An op the engine does not run, with what it is.
    Unsupported(String),
}

/// One part of an [`Op::Assemble`]d value, at its byte offset.
#[derive(Debug)]
pub(super) struct Part {
    pub(super) offset: usize,
    pub(super) source: Source,
}

/// What an assembled part holds: a register's bytes, or bytes fixed when
/// loaded (a `Variant`'s tag).
#[derive(Debug)]
pub(super) enum Source {
    Register(Slot),
    Bytes(Box<[u8]>),
}

/// One operand of an indirect call: its register, and whether it holds
/// an address, which a by-address parameter binds to the storage it
/// addresses (any other value a by-address parameter binds is copied in).
#[derive(Debug, Clone, Copy)]
pub(super) struct IndirectOperand {
    pub(super) slot: Slot,
    pub(super) address: bool,
}

/// One operand of a call, as its parameter slot binds it.
#[derive(Debug, Clone, Copy)]
pub(super) enum Operand {
    /// The bytes of a register.
    Value(Slot),
    /// The `size` bytes at the address a reference register holds: a
    /// reference handed to a by-value aggregate parameter, which Pliron
    /// passes as the referent's address.
    Referent(Slot, usize),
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
    pub(super) program: &'l LoadedProgram,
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
        let mut attributes = vec![false; self.function.n_regs as usize];
        let mut block_size: usize = 0;
        for (reg, slot) in registers.iter_mut().enumerate() {
            let Some(ty) = self.function.reg_types.get(&(reg as u32)) else {
                continue;
            };
            let Ok(layout) = self.layout.layout_of(ty) else {
                attributes[reg] = !mojito_types::types::is_elaborated_symbolic(ty);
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
        let sites = self.allocation_sites();
        let frame = Self::frame_layout(
            variables
                .iter()
                .chain(sites.iter().map(|(_, layout)| layout)),
        );
        let allocations = sites
            .into_iter()
            .enumerate()
            .map(|(at, (reg, layout))| {
                (
                    reg,
                    layout.map(|layout| (variables.len() + at, layout.size as usize)),
                )
            })
            .collect();
        let mut loaded = LoadedFunction {
            registers,
            attributes,
            block_size,
            variables,
            frame,
            allocations,
            ops: Vec::new(),
            blocks: HashMap::new(),
            error: self.function.error_slot.map(|var| ErrorSlot {
                var,
                report: self.var_type(var).map_or_else(
                    || Report::Unreported(format!("the untyped error slot ${var}")),
                    |ty| self.report(ty),
                ),
            }),
            traces: self.traces(),
        };
        self.load_block(&self.function.body, &mut loaded);
        loaded
    }

    /// The raise edge `raises` of a call: its flag register, and the
    /// variable slot, with storage, its error goes into.
    fn edge(
        &self,
        raises: Option<&Raises>,
        loaded: &LoadedFunction,
    ) -> Result<Option<Edge>, String> {
        raises
            .map(|raises| {
                Ok(Edge {
                    flag: register(raises.flag, loaded)
                        .ok_or_else(|| format!(" of {}", self.described(raises.flag)))?,
                    error: raises.error,
                    size: variable_size(raises.error, loaded)?,
                    catch: loaded
                        .traces
                        .get(&raises.error)
                        .copied()
                        .filter(|trace| trace.catch),
                })
            })
            .transpose()
    }

    /// The traced error slots: the function's own, and each `try`'s,
    /// when it holds an `Error` or a `String`.
    fn traces(&self) -> HashMap<VarId, Trace> {
        let tries = mojito_mir::mir::nested_instructions(&self.function.body)
            .into_iter()
            .filter_map(|instruction| match instruction {
                MirInstr::Try { error, .. } => *error,
                _ => None,
            });
        self.function
            .error_slot
            .into_iter()
            .map(|var| (var, false))
            .chain(tries.map(|var| (var, true)))
            .filter_map(|(var, catch)| {
                let ty = self.var_type(var)?;
                let message = match ty.kind().as_non_simd_struct() {
                    Some(_) if ty.kind().is_error() => {
                        self.field_offset(ty, ERROR_MESSAGE_FIELD).ok()?.0
                    }
                    Some((name, _)) if mojito_symbol::symbol::is_stdlib_string_struct(name) => 0,
                    _ => return None,
                };
                Some((var, Trace { message, catch }))
            })
            .collect()
    }

    /// How an error of `ty` escaping the program reads: an `Error`'s
    /// message, or a field-less struct's name, as the VM displays it.
    fn report(&self, ty: &Ty) -> Report {
        match ty.kind().as_non_simd_struct() {
            Some(_) if ty.kind().is_error() => self
                .field_offset(ty, ERROR_MESSAGE_FIELD)
                .map_or_else(Report::Unreported, |(offset, _)| Report::Message(offset)),
            Some((name, _))
                if self
                    .layout
                    .layout_of(ty)
                    .is_ok_and(|layout| layout.size == 0) =>
            {
                Report::Named(format!("{name}()"))
            }
            _ => Report::Unreported(format!("an error of type `{ty}` with fields")),
        }
    }

    /// Each `pop.stack_allocation` op of the body, by its result register,
    /// with the layout of the value its storage holds.
    fn allocation_sites(&self) -> Vec<(u32, Result<Layout, String>)> {
        mojito_mir::mir::nested_instructions(&self.function.body)
            .into_iter()
            .filter_map(|instruction| match instruction {
                MirInstr::StackAllocation { dest, .. } => Some(*dest),
                _ => None,
            })
            .map(|dest| {
                let layout = match self.reg_type(dest).map(Ty::kind) {
                    Some(TyKind::KgenPointer { element, .. }) => self
                        .layout
                        .layout_of(element)
                        .map_err(|error| format!("a stack allocation of `{element}` ({error:?})")),
                    _ => Err(format!("the stack allocation {}", self.described(dest))),
                };
                (dest.0, layout)
            })
            .collect()
    }

    /// The frame allocation holding each storage of `layouts` with a
    /// layout, in order.
    fn frame_layout<'a>(layouts: impl Iterator<Item = &'a Result<Layout, String>>) -> FrameLayout {
        let mut frame = FrameLayout {
            size: 0,
            align: 1,
            offsets: Vec::new(),
        };
        for layout in layouts {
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
            Op::Unsupported(format!("vm: {}{what}", instruction_mnemonic(instruction)))
        })
    }

    /// The op `instruction` is, or what keeps the engine from running it.
    fn try_decode(&self, instruction: &MirInstr, loaded: &LoadedFunction) -> Result<Op, String> {
        if let Some(op) = self
            .decode_aggregate(instruction, loaded)
            .or_else(|| self.decode_vector(instruction, loaded))
        {
            return op;
        }
        if let Some(op) = self.decode_memory(instruction, loaded)? {
            return Ok(op);
        }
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
                dest,
                k: Const::UninitMem,
            } => Op::Uninit { dest: slot(*dest)? },
            MirInstr::Const {
                dest,
                k: Const::Value(value),
            } if loaded.attributes[dest.0 as usize] => Op::Attribute {
                dest: *dest,
                value: Box::new(value.clone()),
            },
            MirInstr::Const { dest, k } => {
                let dest_slot = slot(*dest)?;
                if dest_slot.size == 0 {
                    Op::Nothing
                } else if let Some(bytes) = self.const_bytes(k, *dest, dest_slot) {
                    Op::Const {
                        dest: dest_slot,
                        bytes,
                    }
                } else {
                    Op::Materialize {
                        dest: dest_slot,
                        image: Box::new(self.materialized(k, *dest)?),
                    }
                }
            }
            // Only a compile-time application still holds one: the driver
            // resolved every run-time op to constants. It answers the pin's
            // parameter-context placeholder.
            MirInstr::SourceLoc { dest, .. } => {
                let ty = self
                    .reg_type(*dest)
                    .ok_or_else(|| format!(" into {}", self.described(*dest)))?;
                let image = mojito_native_core::materialize::materialize(
                    self.layout,
                    &mojito_mir::mir::unknown_source_location(),
                    ty,
                )
                .map_err(|error| format!(" into {} ({error})", self.described(*dest)))?;
                Op::Materialize {
                    dest: slot(*dest)?,
                    image: Box::new(image),
                }
            }
            // A literal's value is its register's type, imaged at the
            // scalar it crosses into.
            MirInstr::MaterializeLiteral { dest, value, .. } => {
                let literal = self
                    .reg_type(*value)
                    .and_then(crate::crossing::literal_vm_to_ct)
                    .ok_or_else(|| format!(" of {}", self.described(*value)))?;
                let ty = self
                    .reg_type(*dest)
                    .ok_or_else(|| format!(" into {}", self.described(*dest)))?;
                let image = mojito_native_core::materialize::materialize(self.layout, &literal, ty)
                    .map_err(|error| format!(" into {} ({error})", self.described(*dest)))?;
                Op::Materialize {
                    dest: slot(*dest)?,
                    image: Box::new(image),
                }
            }
            MirInstr::ParamListAddress { dest, values } => {
                self.decode_param_list_address(*dest, values, slot(*dest)?)?
            }
            MirInstr::MakeClosure {
                dest,
                function,
                captures,
                ..
            } => self.decode_make_closure(*dest, function, captures, loaded)?,
            MirInstr::CallIndirect {
                dest,
                callee,
                raises,
                args,
                ..
            } => Op::CallIndirect {
                callee: slot(*callee)?,
                operands: args
                    .iter()
                    .map(|arg| {
                        Ok(IndirectOperand {
                            slot: slot(*arg)?,
                            address: self.reg_type(*arg).is_some_and(address),
                        })
                    })
                    .collect::<Result<_, String>>()?,
                dest: match self.reg_type(*dest) {
                    Some(ty) if !matches!(ty.kind(), TyKind::Never) => Some(slot(*dest)?),
                    _ => None,
                },
                raises: self.edge(raises.as_ref(), loaded)?,
            },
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
            MirInstr::Pop {
                dest, op, operands, ..
            } if op.is_string_read() => match operands.as_slice() {
                [string] => self.decode_string_read(*op, *string, slot(*dest)?, loaded)?,
                _ => return Err(format!(" `pop.{}` of no one operand", op.mnemonic())),
            },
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
            MirInstr::ExternalCall { dest, symbol, args } => {
                match (symbol.as_str(), args.as_slice()) {
                    ("mjrt_alloc", [size, align]) => Op::Alloc {
                        size: lanes(*size)?,
                        align: lanes(*align)?,
                        dest: slot(*dest)?,
                        element: self
                            .reg_type(*dest)
                            .and_then(|ty| ty.kind().address_parts())
                            .map(|(element, _)| element.clone()),
                    },
                    ("mjrt_free", [pointer]) => Op::Free {
                        pointer: slot(*pointer)?,
                    },
                    (symbol, args) => self.decode_external(symbol, args, *dest, loaded)?,
                }
            }
            _ => return Err(String::new()),
        })
    }

    /// `kgen.struct.gep`, `pop.variant.bitcast`, or
    /// `pop.variant.discr_gep`: its operand's address advanced to the
    /// field's offset in its struct's layout, the payload's in the
    /// variant's, or the tag's at offset 0.
    fn decode_gep(&self, instruction: &MirInstr, loaded: &LoadedFunction) -> Result<Op, String> {
        let slot =
            |reg: Reg| register(reg, loaded).ok_or_else(|| format!(" of {}", self.described(reg)));
        let pointee = |reg: Reg| match self.reg_type(reg).map(Ty::kind) {
            Some(TyKind::KgenPointer { element, .. }) => Ok(element.clone()),
            _ => Err(format!(" of {}", self.described(reg))),
        };
        let (dest, pointer, offset) = match instruction {
            MirInstr::StructGep {
                dest,
                container,
                index,
            } => {
                let ty = pointee(*container)?;
                let fields = self
                    .mir
                    .declarations
                    .struct_gep_fields(&ty)
                    .ok_or_else(|| format!(" of a field of `{ty}`, which declares none"))?;
                let offset = self
                    .layout
                    .struct_layout(&fields)
                    .map_err(|error| format!(" of a field of `{ty}` ({error:?})"))?
                    .offsets
                    .get(*index)
                    .copied()
                    .ok_or_else(|| format!(" of `{ty}`'s absent field {index}"))?;
                (*dest, *container, offset)
            }
            MirInstr::VariantBitcast { dest, variant, .. } => {
                let ty = pointee(*variant)?;
                let TyKind::Variant(alternatives) = ty.kind() else {
                    return Err(format!(" of a Variant payload of `{ty}`"));
                };
                let offset = self
                    .layout
                    .variant_layout(alternatives)
                    .map_err(|error| format!(" of a Variant ({error:?})"))?
                    .payload_offset;
                (*dest, *variant, offset)
            }
            MirInstr::VariantDiscrGep { dest, variant } => (*dest, *variant, 0),
            _ => return Err(String::new()),
        };
        Ok(Op::Gep {
            pointer: slot(pointer)?,
            offset,
            dest: slot(dest)?,
        })
    }

    /// The variable, place, reference, or pointer op `instruction` is,
    /// `None` when it is none of them.
    fn decode_memory(
        &self,
        instruction: &MirInstr,
        loaded: &LoadedFunction,
    ) -> Result<Option<Op>, String> {
        let slot =
            |reg: Reg| register(reg, loaded).ok_or_else(|| format!(" of {}", self.described(reg)));
        Ok(Some(match instruction {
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
                Op::VarStore {
                    var: *var,
                    src: moved(src, self.var_type(*var)),
                }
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
                Op::PlaceStore {
                    place,
                    src: moved(src, Some(&ty)),
                }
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
            MirInstr::ReadRef { dest, reference }
            | MirInstr::PopLoad {
                dest,
                pointer: reference,
            } => Op::RefRead {
                reference: slot(*reference)?,
                offset: 0,
                dest: moved(slot(*dest)?, self.reg_type(*dest)),
                checked: self.reg_type(*dest).is_some_and(scalar),
            },
            MirInstr::WriteRef { reference, value }
            | MirInstr::PopStore {
                value,
                pointer: reference,
            } => Op::RefWrite {
                reference: slot(*reference)?,
                value: moved(slot(*value)?, self.reg_type(*value)),
            },
            MirInstr::StackAllocation { dest, .. } => {
                let (site, size) = loaded
                    .allocations
                    .get(&dest.0)
                    .cloned()
                    .unwrap_or_else(|| {
                        Err(format!("the stack allocation {}", self.described(*dest)))
                    })
                    .map_err(|what| format!(" of {what}"))?;
                Op::StackAllocation {
                    site,
                    size,
                    dest: slot(*dest)?,
                }
            }
            MirInstr::StructGep { .. }
            | MirInstr::VariantBitcast { .. }
            | MirInstr::VariantDiscrGep { .. } => self.decode_gep(instruction, loaded)?,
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
                    held: self.reg_type(*src).cloned(),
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
            _ => return Ok(None),
        }))
    }

    /// The aggregate op `instruction` is, `None` when it is no aggregate
    /// op.
    fn decode_aggregate(
        &self,
        instruction: &MirInstr,
        loaded: &LoadedFunction,
    ) -> Option<Result<Op, String>> {
        let slot =
            |reg: Reg| register(reg, loaded).ok_or_else(|| format!(" of {}", self.described(reg)));
        let decoded = || -> Result<Option<Op>, String> {
            Ok(Some(match instruction {
                MirInstr::GetField { dest, base, field } => {
                    self.decode_get_field(*dest, *base, field, loaded)?
                }
                MirInstr::MakeStruct { dest, fields } => {
                    let ty = self
                        .reg_type(*dest)
                        .ok_or_else(|| format!(" into {}", self.described(*dest)))?;
                    let types = self.aggregate_fields(ty)?;
                    self.assemble(*dest, &types, fields, loaded)?
                }
                MirInstr::MakeArray { dest, elems } => {
                    let (element, size) = self.array_shape(*dest)?;
                    if elems.len() != size {
                        return Err(format!(" of {} elements into {size}", elems.len()));
                    }
                    self.assemble(*dest, &vec![element; size], elems, loaded)?
                }
                MirInstr::ArrayRepeat { dest, value } => {
                    let (element, size) = self.array_shape(*dest)?;
                    self.assemble(*dest, &vec![element; size], &vec![*value; size], loaded)?
                }
                MirInstr::StructExtract { dest, base, index } => {
                    let ty = self
                        .reg_type(*base)
                        .ok_or_else(|| format!(" of {}", self.described(*base)))?;
                    let types = mojito_types::types::literal_struct_elements(ty)
                        .or_else(|| match ty.kind() {
                            TyKind::RuntimePack(elements) => Some(elements.clone()),
                            _ => None,
                        })
                        .ok_or_else(|| format!(" of {}", self.described(*base)))?;
                    let element = index
                        .index_attribute()
                        .and_then(|index| usize::try_from(index).ok())
                        .filter(|index| *index < types.len())
                        .ok_or_else(|| format!(" of the element `{index:?}`"))?;
                    let offsets = self.offsets(&types)?;
                    self.extract(*base, offsets[element], &types[element], *dest, loaded)?
                }
                MirInstr::ArrayGet { dest, array, index } => {
                    let (element, offset) = self.array_element(*array, index)?;
                    self.extract(*array, offset, &element, *dest, loaded)?
                }
                MirInstr::ArrayReplace {
                    dest,
                    array,
                    value,
                    index,
                } => {
                    let (element, offset) = self.array_element(*array, index)?;
                    let (src, dest, value) = (slot(*array)?, slot(*dest)?, slot(*value)?);
                    if src.size != dest.size {
                        return Err(format!(" of {} bytes into {} bytes", src.size, dest.size));
                    }
                    self.same_size(value, &element)?;
                    Op::Replace {
                        src,
                        value,
                        offset: usize::try_from(offset).map_err(|_| " past the address space")?,
                        dest,
                    }
                }
                MirInstr::CopyValue {
                    dest,
                    value,
                    constructor,
                } => match constructor {
                    Some(constructor) => {
                        self.constructor_call(constructor, slot(*value)?, slot(*dest)?, None)?
                    }
                    None => self.copy(*value, *dest, loaded)?,
                },
                MirInstr::MakeVariant {
                    dest,
                    alternatives,
                    index,
                    value,
                    constructor,
                } => self.decode_make_variant(
                    *dest,
                    alternatives,
                    index,
                    *value,
                    constructor.as_deref(),
                    loaded,
                )?,
                MirInstr::VariantIs {
                    dest,
                    variant,
                    index,
                } => {
                    let (_, tag, _) = self.variant_payload(*variant, index)?;
                    Op::VariantIs {
                        variant: slot(*variant)?,
                        tag,
                        dest: slot(*dest)?,
                    }
                }
                MirInstr::VariantTag { dest, variant } => {
                    self.variant_alternatives(*variant)?;
                    let dest = slot(*dest)?;
                    if dest.size != 8 {
                        return Err(format!(" into a {}-byte register", dest.size));
                    }
                    Op::VariantTag {
                        variant: slot(*variant)?,
                        dest,
                    }
                }
                MirInstr::VariantGet {
                    dest,
                    variant,
                    index,
                } => {
                    let (selected, tag, payload_offset) = self.variant_payload(*variant, index)?;
                    let Op::Extract { src: payload, dest } =
                        self.extract(*variant, payload_offset, &selected, *dest, loaded)?
                    else {
                        return Err(String::new());
                    };
                    Op::VariantGet {
                        variant: slot(*variant)?,
                        tag,
                        payload,
                        dest,
                        names: self
                            .variant_alternatives(*variant)?
                            .iter()
                            .map(ToString::to_string)
                            .collect(),
                    }
                }
                MirInstr::VariantTake {
                    dest,
                    variant,
                    index,
                } => {
                    let (selected, _, payload_offset) = self.variant_payload(*variant, index)?;
                    self.extract(*variant, payload_offset, &selected, *dest, loaded)?
                }
                MirInstr::VariantCopy {
                    dest,
                    variant,
                    index,
                    constructor,
                } => {
                    let (selected, tag, payload_offset) = self.variant_payload(*variant, index)?;
                    let source = Slot {
                        offset: slot(*variant)?.offset + payload_offset as usize,
                        size: self.size_of(&selected)?,
                    };
                    self.variant_with(
                        *dest,
                        tag,
                        payload_offset,
                        source,
                        constructor.as_deref(),
                        loaded,
                    )?
                }
                _ => return Ok(None),
            }))
        };
        decoded().transpose()
    }

    /// `field.get`: of a value, the field's bytes at its loaded offset in
    /// the base register; through a reference, a load at that offset past
    /// the address the reference holds.
    fn decode_get_field(
        &self,
        dest: Reg,
        base: Reg,
        field: &str,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let base_ty = self
            .reg_type(base)
            .ok_or_else(|| format!(" of {}", self.described(base)))?;
        let (referent, through) = match base_ty.kind() {
            TyKind::Ref(reference) => (&reference.referent, true),
            _ => (base_ty, false),
        };
        let (offset, field_ty) = self.field_offset(referent, field)?;
        if !through {
            return self.extract(base, offset, &field_ty, dest, loaded);
        }
        let dest_slot =
            register(dest, loaded).ok_or_else(|| format!(" into {}", self.described(dest)))?;
        self.same_size(dest_slot, &field_ty)?;
        Ok(Op::RefRead {
            reference: register(base, loaded)
                .ok_or_else(|| format!(" of {}", self.described(base)))?,
            offset,
            dest: moved(dest_slot, Some(&field_ty)),
            checked: scalar(&field_ty),
        })
    }

    /// `variant.make`: the tag, and the payload moved in bit for bit, or
    /// through the `__moveinit__` the op names.
    fn decode_make_variant(
        &self,
        dest: Reg,
        alternatives: &[Ty],
        index: &mojito_types::types::VariantIndex,
        value: Reg,
        constructor: Option<&str>,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let tag = index
            .known()
            .ok_or_else(|| format!(" of the symbolic Variant alternative `{index}`"))?;
        let selected = alternatives
            .get(tag)
            .ok_or_else(|| format!(" of the absent Variant alternative {tag}"))?;
        let layout = self
            .layout
            .variant_layout(alternatives)
            .map_err(|error| format!(" of a Variant ({error:?})"))?;
        let source =
            register(value, loaded).ok_or_else(|| format!(" of {}", self.described(value)))?;
        self.same_size(source, selected)?;
        // A constructor the program does not define moves bit for bit, as
        // Pliron's `move_reg_into` stores the payload.
        let constructor = constructor.filter(|name| self.program.index_of(name).is_some());
        self.variant_with(
            dest,
            u32::try_from(tag).map_err(|_| " of a Variant tag".to_string())?,
            layout.payload_offset,
            source,
            constructor,
            loaded,
        )
    }

    /// A `Variant` into `dest` holding alternative `tag`, its payload at
    /// `payload_offset` initialized from the register range `source`: bit
    /// for bit, or by the constructor `constructor` names.
    fn variant_with(
        &self,
        dest: Reg,
        tag: u32,
        payload_offset: u64,
        source: Slot,
        constructor: Option<&str>,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let whole =
            register(dest, loaded).ok_or_else(|| format!(" into {}", self.described(dest)))?;
        let offset = usize::try_from(payload_offset).map_err(|_| " past the address space")?;
        if offset + source.size > whole.size {
            return Err(format!(
                " of a {}-byte payload into {}",
                source.size,
                self.described(dest)
            ));
        }
        if let Some(constructor) = constructor {
            let payload = Slot {
                offset: whole.offset + offset,
                size: source.size,
            };
            return self.constructor_call(constructor, source, payload, Some((whole, tag)));
        }
        Ok(Op::Assemble {
            dest: whole,
            parts: vec![
                Part {
                    offset: 0,
                    source: Source::Bytes(Box::new(tag.to_le_bytes())),
                },
                Part {
                    offset,
                    source: Source::Register(source),
                },
            ],
        })
    }

    /// A call of the `__copyinit__` or `__moveinit__` `constructor`
    /// initializing `dest` from the register range `source`, its result
    /// the payload of `variant`'s register when it has one.
    fn constructor_call(
        &self,
        constructor: &str,
        source: Slot,
        dest: Slot,
        variant: Option<(Slot, u32)>,
    ) -> Result<Op, String> {
        let callee = self.program.index_of(constructor).ok_or_else(|| {
            format!(" through `{constructor}`, which the program does not define")
        })?;
        match self.program.bindings(callee) {
            // A by-address `read` or `deinit` source is bound to a copy of
            // the register, as a value handed to a by-address slot is.
            [Binding::Out, Binding::Address | Binding::Value] => Ok(Op::Call {
                callee,
                operands: vec![Operand::Out, Operand::Value(source)],
                dest: Some(dest),
                raises: None,
                ends: None,
                variant,
                attribute: None,
            }),
            _ => Err(format!(" through `{constructor}`, which is no constructor")),
        }
    }

    /// `Op::Extract` of the `ty` value at `offset` in the register `base`
    /// into `dest`.
    fn extract(
        &self,
        base: Reg,
        offset: u64,
        ty: &Ty,
        dest: Reg,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let base_slot =
            register(base, loaded).ok_or_else(|| format!(" of {}", self.described(base)))?;
        let dest_slot =
            register(dest, loaded).ok_or_else(|| format!(" into {}", self.described(dest)))?;
        self.same_size(dest_slot, ty)?;
        let offset = usize::try_from(offset).map_err(|_| " past the address space")?;
        if offset + dest_slot.size > base_slot.size {
            return Err(format!(
                " of a part past the end of {}",
                self.described(base)
            ));
        }
        Ok(Op::Extract {
            src: Slot {
                offset: base_slot.offset + offset,
                size: dest_slot.size,
            },
            dest: dest_slot,
        })
    }

    /// `Op::Assemble` of `dest`, a C struct of `types`, from one register
    /// per element.
    fn assemble(
        &self,
        dest: Reg,
        types: &[Ty],
        parts: &[Reg],
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        if types.len() != parts.len() {
            return Err(format!(
                " of {} parts into {} fields",
                parts.len(),
                types.len()
            ));
        }
        let dest_slot =
            register(dest, loaded).ok_or_else(|| format!(" into {}", self.described(dest)))?;
        self.same_size(
            dest_slot,
            self.reg_type(dest)
                .ok_or_else(|| format!(" into {}", self.described(dest)))?,
        )?;
        let offsets = self.offsets(types)?;
        let parts = parts
            .iter()
            .zip(types)
            .zip(offsets)
            .map(|((part, ty), offset)| {
                let source = register(*part, loaded)
                    .ok_or_else(|| format!(" of {}", self.described(*part)))?;
                self.same_size(source, ty)?;
                Ok(Part {
                    offset: usize::try_from(offset).map_err(|_| " past the address space")?,
                    source: Source::Register(source),
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Op::Assemble {
            dest: dest_slot,
            parts,
        })
    }

    /// The field types of a struct value of `ty`, in declaration order: a
    /// nominal struct's, a `SIMD`'s one storage field, or a literal
    /// struct's or pack's elements.
    fn aggregate_fields(&self, ty: &Ty) -> Result<Vec<Ty>, String> {
        if let Some(storage) = mojito_types::types::simd_storage(ty) {
            return Ok(vec![storage]);
        }
        if let Some(elements) = mojito_types::types::literal_struct_elements(ty) {
            return Ok(elements);
        }
        if let TyKind::RuntimePack(elements) = ty.kind() {
            return Ok(elements.clone());
        }
        self.mir
            .declarations
            .field_types(ty)
            .map(|fields| fields.iter().map(|(_, ty)| ty.clone()).collect())
            .ok_or_else(|| format!(" of `{ty}`, which declares no fields"))
    }

    /// The byte offset of each field of a C struct of `types`.
    fn offsets(&self, types: &[Ty]) -> Result<Vec<u64>, String> {
        self.layout
            .struct_layout(types)
            .map(|layout| layout.offsets)
            .map_err(|error| format!(" of a struct ({error:?})"))
    }

    /// The element type and length of the `!pop.array` register `array`.
    fn array_shape(&self, array: Reg) -> Result<(Ty, usize), String> {
        match self.reg_type(array).map(Ty::kind) {
            Some(TyKind::PopArray { size, element }) => size
                .known()
                .and_then(|size| usize::try_from(size).ok())
                .map(|size| (element.clone(), size))
                .ok_or_else(|| format!(" of the array size `{size}`")),
            _ => Err(format!(" of {}", self.described(array))),
        }
    }

    /// The type and byte offset of element `index` of the `!pop.array`
    /// register `array`.
    fn array_element(&self, array: Reg, index: &Const) -> Result<(Ty, u64), String> {
        let (element, size) = self.array_shape(array)?;
        let index = index
            .index_attribute()
            .and_then(|index| usize::try_from(index).ok())
            .filter(|index| *index < size)
            .ok_or_else(|| format!(" of the element `{index:?}`"))?;
        let stride = self.size_of(&element)?;
        Ok((element, (stride * index) as u64))
    }

    /// The alternatives of the `Variant` register `variant`.
    fn variant_alternatives(&self, variant: Reg) -> Result<&[Ty], String> {
        match self.reg_type(variant).map(Ty::kind) {
            Some(TyKind::Variant(alternatives)) => Ok(alternatives),
            _ => Err(format!(" of {}", self.described(variant))),
        }
    }

    /// Alternative `index` of the `Variant` register `variant`: its type,
    /// its tag, and its payload's offset.
    fn variant_payload(
        &self,
        variant: Reg,
        index: &mojito_types::types::VariantIndex,
    ) -> Result<(Ty, u32, u64), String> {
        let alternatives = self.variant_alternatives(variant)?;
        let tag = index
            .known()
            .ok_or_else(|| format!(" of the symbolic Variant alternative `{index}`"))?;
        let selected = alternatives
            .get(tag)
            .cloned()
            .ok_or_else(|| format!(" of the absent Variant alternative {tag}"))?;
        let layout = self
            .layout
            .variant_layout(alternatives)
            .map_err(|error| format!(" of a Variant ({error:?})"))?;
        Ok((
            selected,
            u32::try_from(tag).map_err(|_| " of a Variant tag".to_string())?,
            layout.payload_offset,
        ))
    }

    /// The size of a value of `ty`.
    fn size_of(&self, ty: &Ty) -> Result<usize, String> {
        self.layout
            .layout_of(ty)
            .map(|layout| layout.size as usize)
            .map_err(|error| format!(" of `{ty}` ({error:?})"))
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
        let parameters = &self.mir.functions[callee].1;
        // A reference handed to a by-value parameter of no reference type
        // binds its referent's bytes, as `lower-arg-conventions` loads it
        // before Pliron lowers the call: the parameter's size, when the
        // operand is such a reference.
        let referent_size = |at: usize, arg: Reg, operand: Slot| {
            let ty = parameters.var_tys.get(&(at as VarId))?;
            let size = self.layout.layout_of(ty).ok()?.size as usize;
            let reference = self.reg_type(arg).is_some_and(address);
            let by_type = self
                .reg_type(arg)
                .is_some_and(|reg| matches!(reg.kind(), TyKind::Ref(_)))
                && !matches!(ty.kind(), TyKind::Ref(_))
                && !address(ty);
            (reference && (size != operand.size || by_type)).then_some(size)
        };
        let mut args = args.iter();
        let operands = bindings
            .iter()
            .enumerate()
            .map(|(at, binding)| {
                Ok(match binding {
                    Binding::Out => Operand::Out,
                    Binding::Value => {
                        let arg = *args.next().unwrap_or(&dest);
                        let operand = slot(arg)?;
                        referent_size(at, arg, operand).map_or(Operand::Value(operand), |size| {
                            Operand::Referent(operand, size)
                        })
                    }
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
        // A `Never` result is never written: its call does not return. An
        // attribute result is held in the frame's attribute table.
        let attribute = loaded.attributes[dest.0 as usize].then_some(dest);
        let dest = match self.reg_type(dest) {
            Some(_) if attribute.is_some() => None,
            Some(ty) if !matches!(ty.kind(), TyKind::Never) => Some(slot(dest)?),
            _ => None,
        };
        Ok(Op::Call {
            callee,
            operands,
            dest,
            raises: self.edge(raises, loaded)?,
            ends: None,
            variant: None,
            attribute,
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
                raises: None,
                ends: mode.moves().then_some((var, size)),
                variant: None,
                attribute: None,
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
            dest: moved(dest_slot, dest_ty),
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
            dest: moved(dest_slot, Some(ty)),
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
    pub(super) fn copy(
        &self,
        value: Reg,
        dest: Reg,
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
    pub(super) fn holds_reference(&self, place: &MirPlace) -> bool {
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

    pub(super) fn reg_type(&self, reg: Reg) -> Option<&Ty> {
        self.function.reg_types.get(&reg.0)
    }

    /// `reg` described by its type, for an unsupported op's report.
    pub(super) fn described(&self, reg: Reg) -> String {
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

/// The register `reg`'s place in `loaded`'s register block, when its type
/// has a layout.
pub(super) fn register(reg: Reg, loaded: &LoadedFunction) -> Option<Slot> {
    loaded.registers.get(reg.0 as usize).copied().flatten()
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

/// The bytes of `slot`, a register of `ty`, that a load or store moves: a
/// `bool` vector's packed lanes, as a native load or store of `<n x i1>`
/// moves its store size, leaving the rest of its layout's bytes as they
/// are; every byte of any other value.
fn moved(slot: Slot, ty: Option<&Ty>) -> Slot {
    match ty.and_then(Shape::of) {
        Some(Shape {
            dtype: mojito_ast::ast::Dtype::Bool,
            width,
        }) if width > 1 => Slot {
            offset: slot.offset,
            size: width.div_ceil(8).min(slot.size),
        },
        _ => slot,
    }
}

/// Whether a value of `ty` is read as a scalar, whose every byte must hold
/// a value: one lane, or an address. A vector's load carries the lanes
/// holding no value as poison, as LLVM's `load` of undefined memory does,
/// so an initializer can insert its lanes one at a time.
fn scalar(ty: &Ty) -> bool {
    Shape::of(ty).is_some_and(|shape| shape.width == 1) || address(ty)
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
