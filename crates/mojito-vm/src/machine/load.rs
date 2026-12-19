//! Loading: the VM's `FunctionIRBytecode`. Each function of lowered MIR
//! is loaded once, before it runs, fixing what upstream's interpreter
//! fixes when it compiles a function: each register's offset in the
//! frame's register block (at the native layout), each
//! `pop.stack_allocation`'s storage in the frame, each call's callee index
//! and how it binds each operand, each GEP's byte offset, and each op
//! decoded into the [`Op`] the engine runs, each block's place and
//! terminator ([`LoadedBlock`]), and each region op's regions
//! ([`RegionOp`]), so the engine runs the function without its MIR. An op
//! the engine does not run loads as [`Op::Unsupported`], which traps only
//! when control reaches it.

use super::host::Callee;
use super::lanes::Shape;
use crate::runtime::ERROR_MESSAGE_FIELD;
use mojito_ast::ast::{InfixOp, PrefixOp};
use mojito_mir::mir::text::instruction_mnemonic;
use mojito_mir::mir::{
    Const, ErrorSlot, LoopLabel, MirBlock, MirDeclarations, MirInstr, MirProgram, MirTerm, Raises,
    Reg, TryLabel,
};
use mojito_native_core::layout::{Layout, LayoutCx, LayoutError};
use mojito_native_core::materialize::Image;
use mojito_types::ct::{CtLane, CtValue};
use mojito_types::llvm_intrinsic::LlvmIntrinsic;
use mojito_types::mlir::{AtomicOp, Lane, PopOp, SimdReduction};
use mojito_types::types::{FieldIndex, VariantIndex};
use mojito_types::types::{Ty, TyKind};
use std::cell::Cell;
use std::collections::HashMap;

/// How a call binds a parameter: [`mojito_mir::mir::ParameterBinding`].
pub(super) use mojito_mir::mir::ParameterBinding as Binding;

/// A concrete program as the engine runs it: each function loaded, by the
/// index its calls name it by, with the declarations its values are laid
/// out and frozen by.
pub(super) struct LoadedProgram {
    pub(super) functions: Vec<LoadedFunction>,
    /// The program's function, struct, and trait declarations: what a
    /// compile-time application's signature and a frozen struct read.
    pub(super) declarations: MirDeclarations,
    /// How each function binds each of its parameters, by index.
    pub(super) bindings: Vec<Vec<Binding>>,
    /// The type of each function's entry registers, by index.
    pub(super) entries: Vec<Vec<Option<Ty>>>,
    pub(super) index: HashMap<String, usize>,
}

impl LoadedProgram {
    /// Load every function of `mir`, lowered MIR, laying registers out by
    /// `layout`.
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
            .map(|(name, function)| {
                mojito_mir::mir::entry_parameter_bindings(name, function, &mir.declarations)
            })
            .collect();
        let entries = mir
            .functions
            .iter()
            .map(|(_, function)| {
                function
                    .entry_regs
                    .iter()
                    .map(|reg| function.reg_types.get(&reg.0).cloned())
                    .collect()
            })
            .collect();
        let mut loaded = Self {
            functions: Vec::with_capacity(mir.functions.len()),
            declarations: mir.declarations.clone(),
            bindings,
            entries,
            index,
        };
        let functions = mir
            .functions
            .iter()
            .map(|(name, function)| {
                Loader {
                    program: &loaded,
                    declarations: &mir.declarations,
                    body: Body {
                        name,
                        n_params: function.n_params,
                        reg_types: &function.reg_types,
                        registers: function.n_regs,
                        entry_regs: &function.entry_regs,
                        error_slot: function.error_slot.and_then(ErrorSlot::address),
                    },
                    layout,
                }
                .load(&function.body)
            })
            .collect();
        loaded.functions = functions;
        loaded
    }

    /// The index of the function `name`.
    pub(super) fn index_of(&self, name: &str) -> Option<usize> {
        self.index.get(name).copied()
    }

    /// How the function `index` binds each of its parameters.
    pub(super) fn bindings(&self, index: usize) -> &[Binding] {
        &self.bindings[index]
    }
}

/// One loaded function.
pub(super) struct LoadedFunction {
    /// The function's name, which a trap names it by.
    pub(super) name: String,
    /// How many parameters a call binds.
    pub(super) n_params: usize,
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
    /// The frame's stack allocation: the storage of each
    /// `pop.stack_allocation` op at its offset, as one native frame lays
    /// them out, then each parameter's storage, which an initializer's
    /// `out self` binds and a value a by-address parameter binds is
    /// copied into.
    pub(super) frame: FrameLayout,
    /// Each `pop.stack_allocation` op's storage, by its result register:
    /// its index among the frame's addresses, and its size, or why it has
    /// no layout.
    pub(super) allocations: HashMap<u32, Result<(usize, usize), String>>,
    /// Each parameter's entry register, and the index among the frame's
    /// addresses and the size of its storage, when it binds an address.
    pub(super) params: Vec<Param>,
    /// Each named allocation's frame address index, name, and type: what
    /// the top-level bindings freeze.
    pub(super) named: Vec<(usize, String, Ty)>,
    /// Every op of the body, region by region in preorder.
    pub(super) ops: Vec<Op>,
    /// Every block of the body, the function's own first, then each
    /// region's in the order its ops are laid out: where its ops start in
    /// `ops`, and its terminator.
    pub(super) blocks: Vec<LoadedBlock>,
    /// A raising function's error slot: what a `lit.error_return` hands
    /// its caller.
    pub(super) error: Option<ErrorStorage>,
    /// The error slots a raise writes an `Error` (or a `String`, which a
    /// raise converts to one) into, which the lifecycle log traces: the
    /// function's own, and each `try`'s, by their allocations' registers.
    pub(super) traces: HashMap<u32, Trace>,
}

impl LoadedFunction {
    /// The size of the frame storage at address index `site`, when it has
    /// a layout.
    pub(super) fn frame_size(&self, site: usize) -> Option<usize> {
        self.allocations
            .values()
            .filter_map(|allocation| allocation.as_ref().ok())
            .find(|(at, _)| *at == site)
            .map(|(_, size)| *size)
    }

    /// Lay a block of `len` ops out contiguously at the end of `ops`, each
    /// [`Op::Nothing`] until it is decoded, its terminator `unreachable`
    /// until it is decoded: the block's id.
    pub(super) fn place_block(&mut self, len: usize) -> BlockId {
        let id = self.blocks.len();
        self.blocks.push(LoadedBlock {
            first: self.ops.len(),
            len,
            term: Term::Unreachable,
        });
        self.ops
            .extend(std::iter::repeat_with(|| Op::Nothing).take(len));
        id
    }

    /// The index in `ops` of each block's first op, in order.
    #[cfg(feature = "dialect")]
    pub(super) fn block_bases(&self) -> Vec<usize> {
        self.blocks.iter().map(|block| block.first).collect()
    }
}

/// A block of a loaded function, by its index among the function's blocks.
pub(super) type BlockId = usize;

/// One block of a loaded function: upstream's `FunctionIRBytecode` keeps
/// each region's ops and its terminator, which the region cursor moves a
/// frame through.
#[derive(Debug, Clone)]
pub(super) struct LoadedBlock {
    /// The index in the function's `ops` of its first op.
    pub(super) first: usize,
    /// How many ops it holds, its terminator aside.
    pub(super) len: usize,
    pub(super) term: Term,
}

/// A block's terminator as the region cursor runs it: where control goes,
/// and the registers whose values it carries there.
#[derive(Debug, Clone)]
pub(super) enum Term {
    /// `hlcf.yield`: leave an `if` arm, defining its results.
    Yield(Vec<Reg>),
    /// `hlcf.if_elifcond_yield`: end an elif's condition region.
    ElifCond { cond: Reg, values: Vec<Reg> },
    /// `hlcf.break`: leave the nearest loop carrying `label`.
    Break {
        label: Option<LoopLabel>,
        values: Vec<Reg>,
    },
    /// `hlcf.continue`: start the next iteration of that loop.
    Continue {
        label: Option<LoopLabel>,
        values: Vec<Reg>,
    },
    /// `hlcf.match_next`: try the next case of the nearest `match`.
    MatchNext(Vec<Reg>),
    /// `hlcf.match_complete`: leave the nearest `match`.
    MatchComplete(Vec<Reg>),
    /// `lit.try_yield`: end a `try` part.
    TryYield(Vec<Reg>),
    /// `hlcf.return` of the register it names.
    Return(Option<Reg>),
    /// `lit.try_raise` into handler `handler` of the `try` labeled `label`.
    TryRaise {
        label: TryLabel,
        handler: u32,
        values: Vec<Reg>,
    },
    /// `lit.error_return`: raise out of the function.
    ErrorReturn,
    /// `hlcf.unreachable`.
    Unreachable,
    /// A terminator the engine does not run, which traps when control
    /// reaches it: the trap's message.
    Unsupported(String),
}

impl Term {
    /// The terminator `term`, a block's of concrete MIR.
    fn of(term: &MirTerm) -> Self {
        match term {
            MirTerm::Return(value) => Self::Return(*value),
            MirTerm::TryYield(values) => Self::TryYield(values.clone()),
            MirTerm::Yield(values) => Self::Yield(values.clone()),
            MirTerm::ElifCond { cond, values } => Self::ElifCond {
                cond: *cond,
                values: values.clone(),
            },
            MirTerm::Break { label, values } => Self::Break {
                label: *label,
                values: values.clone(),
            },
            MirTerm::Continue { label, values } => Self::Continue {
                label: *label,
                values: values.clone(),
            },
            MirTerm::MatchNext(values) => Self::MatchNext(values.clone()),
            MirTerm::MatchComplete(values) => Self::MatchComplete(values.clone()),
            MirTerm::TryRaise {
                label,
                handler,
                values,
            } => Self::TryRaise {
                label: *label,
                handler: *handler,
                values: values.clone(),
            },
            MirTerm::ErrorReturn => Self::ErrorReturn,
            MirTerm::Unreachable => Self::Unreachable,
            MirTerm::ComptimeYield(_)
            | MirTerm::ComptimeBreak(_)
            | MirTerm::ComptimeContinue(_) => {
                Self::unsupported(mojito_mir::mir::text::terminator_mnemonic(term))
            }
        }
    }

    /// The terminator spelled `mnemonic`, which the engine does not run.
    pub(super) fn unsupported(mnemonic: &str) -> Self {
        Self::Unsupported(format!(
            "concrete MIR carries no the region terminator `{mnemonic}`"
        ))
    }
}

/// A region op as the region cursor runs it: its operands, results, and
/// each region's block and arguments.
#[derive(Debug, Clone)]
pub(super) enum RegionOp {
    /// `hlcf.if`.
    If {
        cond: Reg,
        then: BlockId,
        elifs: Vec<Elif>,
        else_args: Vec<Reg>,
        orelse: BlockId,
        results: Vec<Reg>,
    },
    /// `hlcf.loop`.
    Loop {
        label: Option<LoopLabel>,
        operands: Vec<Reg>,
        args: Vec<Reg>,
        body: BlockId,
        results: Vec<Reg>,
    },
    /// `hlcf.match`: each case's arguments and block, then the `else`.
    Match {
        cases: Vec<(Vec<Reg>, BlockId)>,
        else_args: Vec<Reg>,
        orelse: BlockId,
        results: Vec<Reg>,
    },
    /// `lit.try`: its body, each handler's arguments and block, and its
    /// `else`, when it has one.
    Try {
        label: TryLabel,
        body: BlockId,
        handlers: Vec<(Vec<Reg>, BlockId)>,
        else_args: Vec<Reg>,
        orelse: Option<BlockId>,
        results: Vec<Reg>,
    },
}

impl RegionOp {
    /// The op's results.
    pub(super) fn results(&self) -> &[Reg] {
        match self {
            Self::If { results, .. }
            | Self::Loop { results, .. }
            | Self::Match { results, .. }
            | Self::Try { results, .. } => results,
        }
    }
}

/// One elif arm of a [`RegionOp::If`]: its condition region and the arm it
/// selects, each with its arguments.
#[derive(Debug, Clone)]
pub(super) struct Elif {
    pub(super) cond_args: Vec<Reg>,
    pub(super) cond: BlockId,
    pub(super) then_args: Vec<Reg>,
    pub(super) then: BlockId,
}

/// A parameter as its function binds it: its entry register, and its
/// storage's index among the frame's addresses and size, when it binds an
/// address.
#[derive(Debug, Clone, Copy)]
pub(super) struct Param {
    pub(super) register: Option<Slot>,
    pub(super) storage: Option<(usize, usize)>,
}

/// A raising function's error slot: the register holding its
/// allocation's address, its size, and how an error it raises out of the
/// program reads.
#[derive(Debug)]
pub(super) struct ErrorStorage {
    pub(super) address: Slot,
    pub(super) size: usize,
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
/// register holding the address of the error slot it writes its error
/// into, and that slot's size.
#[derive(Debug, Clone, Copy)]
pub(super) struct Edge {
    pub(super) flag: Slot,
    pub(super) error: Slot,
    pub(super) size: usize,
    /// The trace of the `try` slot the edge catches into, when traced.
    pub(super) catch: Option<Trace>,
}

/// A raising op's raise flag, and the register holding the address of
/// the error slot it writes its error into, when it names one.
#[derive(Debug, Clone, Copy)]
pub(super) struct Raise {
    pub(super) flag: Reg,
    pub(super) error: Option<Reg>,
}

impl From<&Raises> for Raise {
    /// The raise edge of a MIR instruction's `raises`.
    fn from(raises: &Raises) -> Self {
        Self {
            flag: raises.flag,
            error: raises.error.address(),
        }
    }
}

/// A frame's stack allocation: its size and alignment, and the offset in
/// it of each `pop.stack_allocation` op's storage, then of each
/// parameter's.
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

impl LaneSlot {
    /// The bytes of its register its lanes occupy: a `bool` vector's
    /// packed bits lead its layout, whose other bytes hold nothing.
    pub(super) fn lanes(self) -> Slot {
        Slot {
            offset: self.slot.offset,
            size: self.shape.lanes_size().min(self.slot.size),
        }
    }
}

/// One decoded op.
#[derive(Debug)]
pub(super) enum Op {
    /// An `if`, `loop`, `match`, or `try`, which the region cursor runs.
    Region(Box<RegionOp>),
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
    /// `pop.global_constant`: the address of a read-only constant
    /// allocation of `align` holding the value's image, written the first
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
        captures: Vec<Slot>,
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
    /// parameter as the callee binds it. `variant` is the `Variant`
    /// register whose payload `dest` is, when the call is the constructor
    /// a `variant.make` or `variant.copy` names, and the alternative it
    /// holds: its tag is written before the call.
    Call {
        callee: usize,
        operands: Vec<Operand>,
        dest: Option<Slot>,
        raises: Option<Edge>,
        variant: Option<(Slot, u32)>,
        /// The result register when it holds an attribute
        /// ([`LoadedFunction::attributes`]).
        attribute: Option<Reg>,
    },
    /// `pop.load`, and `field.get` through a reference: a load `offset`
    /// bytes past the address `pointer` holds.
    Load {
        pointer: Slot,
        offset: u64,
        dest: Slot,
        checked: bool,
    },
    /// `pop.store`: a store through the address `pointer` holds. `trace`
    /// is the lifecycle trace of the error slot it stores into, when it
    /// stores a raised error.
    Store {
        pointer: Slot,
        value: Slot,
        trace: Option<Trace>,
    },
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

/// One operand of an indirect call: its register and its type, by which
/// the call binds it once it knows its callee ([`operand_form`]).
#[derive(Debug, Clone)]
pub(super) struct IndirectOperand {
    pub(super) slot: Slot,
    pub(super) ty: Option<Ty>,
}

/// One operand of a call, as its parameter slot binds it.
#[derive(Debug, Clone, Copy)]
pub(super) enum Operand {
    /// The bytes of a register.
    Value(Slot),
    /// The `size` bytes at the address a reference register holds: a
    /// reference handed to a by-value parameter, read as the `pop.load`
    /// `lower-arg-conventions`' caller half makes of it, which checks that
    /// a scalar is initialized when `checked` ([`OperandForm::Referent`]).
    Referent(Slot, usize, bool),
    /// The address a reference register holds.
    Address(Slot),
    /// Fresh `out self` storage.
    Out,
}

/// How a call binds one operand to its callee's parameter slot
/// ([`operand_form`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OperandForm {
    /// The operand's own bytes: a value, which a by-address slot copies
    /// into the callee's storage.
    Value,
    /// The address the operand holds, which a by-address slot binds.
    Address,
    /// The bytes the operand references, which a by-value slot binds; a
    /// scalar's are read as a checked load, which traps when they are
    /// uninitialized, when `checked`.
    Referent { checked: bool },
}

/// How a call binds an operand of type `operand`, `operand_size` bytes, to
/// a parameter slot its callee binds as `binding`, whose entry register is
/// of type `entry` and `entry_size` bytes.
///
/// Upstream's caller passes each operand in its parameter's own form: a
/// by-address one a reference to its storage (or to an `owned_in_mem`
/// temporary holding a value), and a by-value one the value, which
/// `lower-arg-conventions`' caller half loads from a reference. So a
/// by-address slot binds a reference operand's address unless the
/// operand is of the parameter's own type (a `Pointer` value handed to a
/// by-address `Pointer` parameter), which it copies. A by-value slot reads
/// through a reference operand of another size, or a `!lit.ref` handed to
/// a parameter that is no reference or raw address (a `Pointer` one among
/// them), and binds any other operand's bytes.
pub(super) fn operand_form(
    binding: Binding,
    entry: Option<&Ty>,
    operand: Option<&Ty>,
    operand_size: usize,
    entry_size: Option<usize>,
) -> OperandForm {
    let reference = operand.is_some_and(address);
    match binding {
        Binding::Value => {
            let (Some(entry), Some(size)) = (entry, entry_size) else {
                return OperandForm::Value;
            };
            let by_type = operand.is_some_and(|ty| matches!(ty.kind(), TyKind::Ref(_)))
                && !matches!(entry.kind(), TyKind::Ref(_) | TyKind::KgenPointer { .. });
            if reference && (size != operand_size || by_type) {
                OperandForm::Referent {
                    checked: scalar(entry),
                }
            } else {
                OperandForm::Value
            }
        }
        Binding::Address | Binding::Out => {
            let lowered = mojito_types::types::lit_lowered_type;
            let own_value = || {
                entry
                    .and_then(|entry| entry.kind().address_parts())
                    .zip(operand)
                    .is_some_and(|((param, _), operand)| lowered(operand) == lowered(param))
            };
            if reference && !own_value() {
                OperandForm::Address
            } else {
                OperandForm::Value
            }
        }
    }
}

/// The loading of one function.
pub(super) struct Loader<'l> {
    pub(super) program: &'l LoadedProgram,
    /// The program's declarations, which give a nominal struct its fields.
    pub(super) declarations: &'l MirDeclarations,
    pub(super) body: Body<'l>,
    pub(super) layout: LayoutCx<'l>,
}

/// What loading reads of a function beside its ops: its name, each
/// register's type, its entry registers, and its error slot.
pub(super) struct Body<'l> {
    pub(super) name: &'l str,
    /// How many parameters a call binds.
    pub(super) n_params: usize,
    pub(super) reg_types: &'l HashMap<u32, Ty>,
    /// One past its highest register.
    pub(super) registers: u32,
    pub(super) entry_regs: &'l [Reg],
    /// The register holding its error slot's address, when it raises.
    pub(super) error_slot: Option<Reg>,
}

impl Loader<'_> {
    /// The function `body` holds, loaded.
    fn load(&self, body: &MirBlock) -> LoadedFunction {
        let instructions = mojito_mir::mir::nested_instructions(body);
        let sites: Vec<(Reg, Option<String>)> = instructions
            .iter()
            .filter_map(|instruction| match instruction {
                MirInstr::StackAllocation { dest, name, .. } => Some((*dest, name.clone())),
                _ => None,
            })
            .collect();
        let catches: Vec<Reg> = instructions
            .iter()
            .flat_map(|instruction| match instruction {
                MirInstr::Try { handlers, .. } => handlers
                    .iter()
                    .filter_map(|handler| handler.error.and_then(ErrorSlot::address))
                    .collect(),
                _ => Vec::new(),
            })
            .collect();
        let mut loaded = self.frame(&sites, &catches);
        self.load_block(body, &mut loaded);
        loaded
    }

    /// The function's registers and frame, its ops not yet decoded:
    /// `sites` are its `pop.stack_allocation` ops' results, each with the
    /// variable it holds when the source names one, and `catches` the
    /// error slots of its `try` handlers, in the order the body lists
    /// them.
    pub(super) fn frame(&self, sites: &[(Reg, Option<String>)], catches: &[Reg]) -> LoadedFunction {
        let mut registers = vec![None; self.body.registers as usize];
        let mut attributes = vec![false; self.body.registers as usize];
        let mut block_size: usize = 0;
        for (reg, slot) in registers.iter_mut().enumerate() {
            let Some(ty) = self.body.reg_types.get(&(reg as u32)) else {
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
        let sites = self.allocation_sites(sites);
        let params = self.parameter_storage(&registers);
        let frame = Self::frame_layout(
            sites
                .iter()
                .map(|(_, _, layout)| layout)
                .chain(params.iter().map(|(_, layout)| layout)),
        );
        let named = sites
            .iter()
            .enumerate()
            .filter_map(|(at, (reg, name, _))| {
                let name = name.clone()?;
                let ty = self.pointee(Reg(*reg))?;
                Some((at, name, ty))
            })
            .collect();
        let allocations = sites
            .iter()
            .enumerate()
            .map(|(at, (reg, _, layout))| {
                (
                    *reg,
                    layout.clone().map(|layout| (at, layout.size as usize)),
                )
            })
            .collect();
        let params = params
            .into_iter()
            .enumerate()
            .map(|(at, (register, layout))| Param {
                register,
                storage: layout
                    .ok()
                    .map(|layout| (sites.len() + at, layout.size as usize)),
            })
            .collect();
        let error = self
            .body
            .error_slot
            .and_then(|reg| self.error_storage(reg, &registers));
        LoadedFunction {
            name: self.body.name.to_string(),
            n_params: self.body.n_params,
            registers,
            attributes,
            block_size,
            frame,
            allocations,
            params,
            named,
            ops: Vec::new(),
            blocks: Vec::new(),
            error,
            traces: self.traces(catches),
        }
    }

    /// The raise edge `raises` of a call: its flag register, and the
    /// register holding the address of the error slot its error goes
    /// into, with that slot's size.
    fn edge(&self, raises: Option<Raise>, loaded: &LoadedFunction) -> Result<Option<Edge>, String> {
        raises
            .map(|raises| {
                let Some(error) = raises.error else {
                    return Err(" raising into a variable slot".to_string());
                };
                Ok(Edge {
                    flag: register(raises.flag, loaded)
                        .ok_or_else(|| format!(" of {}", self.described(raises.flag)))?,
                    error: register(error, loaded)
                        .ok_or_else(|| format!(" raising into {}", self.described(error)))?,
                    size: self.pointee_size(error)? as usize,
                    catch: loaded
                        .traces
                        .get(&error.0)
                        .copied()
                        .filter(|trace| trace.catch),
                })
            })
            .transpose()
    }

    /// The traced error slots, by the registers holding their addresses:
    /// the function's own, and each `try` handler's, when it holds an
    /// `Error` or a `String`.
    fn traces(&self, catches: &[Reg]) -> HashMap<u32, Trace> {
        self.body
            .error_slot
            .into_iter()
            .map(|reg| (reg, false))
            .chain(catches.iter().map(|reg| (*reg, true)))
            .filter_map(|(reg, catch)| {
                let ty = self.pointee(reg)?;
                let message = match ty.kind().as_non_simd_struct() {
                    Some(_) if ty.kind().is_error() => {
                        self.field_offset(&ty, ERROR_MESSAGE_FIELD).ok()?.0
                    }
                    Some((name, _)) if mojito_symbol::symbol::is_stdlib_string_struct(name) => 0,
                    _ => return None,
                };
                Some((reg.0, Trace { message, catch }))
            })
            .collect()
    }

    /// The function's error slot: the register holding its allocation's
    /// address, its size, and how an error it raises out of the program
    /// reads.
    fn error_storage(&self, reg: Reg, registers: &[Option<Slot>]) -> Option<ErrorStorage> {
        let address = registers.get(reg.0 as usize).copied().flatten()?;
        let ty = self.pointee(reg)?;
        Some(ErrorStorage {
            address,
            size: self.storage_layout(&ty).ok()?.size as usize,
            report: self.report(&ty),
        })
    }

    /// Each parameter's entry register, beside the layout of the storage
    /// it binds when the callee binds the caller's storage or its own
    /// (`out self`, a value copied into a by-address parameter).
    fn parameter_storage(
        &self,
        registers: &[Option<Slot>],
    ) -> Vec<(Option<Slot>, Result<Layout, String>)> {
        let bindings = self
            .program
            .index_of(self.body.name)
            .map_or(&[][..], |index| self.program.bindings(index));
        self.body
            .entry_regs
            .iter()
            .enumerate()
            .map(|(at, reg)| {
                let register = registers.get(reg.0 as usize).copied().flatten();
                let storage = match bindings.get(at) {
                    Some(Binding::Address | Binding::Out) => self.pointee(*reg).map_or_else(
                        || Err(format!("the parameter {}", self.described(*reg))),
                        |ty| {
                            self.layout
                                .layout_of(&ty)
                                .map_err(|error| format!("a parameter of `{ty}` ({error:?})"))
                        },
                    ),
                    _ => Err(String::new()),
                };
                (register, storage)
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

    /// Each `pop.stack_allocation` op of `sites`, by its result register,
    /// with the name of the variable it holds, when the source names one,
    /// and the layout of the value its storage holds.
    fn allocation_sites(
        &self,
        sites: &[(Reg, Option<String>)],
    ) -> Vec<(u32, Option<String>, Result<Layout, String>)> {
        sites
            .iter()
            .map(|(dest, name)| {
                let layout = match self.reg_type(*dest).map(Ty::kind) {
                    Some(TyKind::KgenPointer { element, .. }) => self
                        .storage_layout(element)
                        .map_err(|error| format!("a stack allocation of `{element}` ({error:?})")),
                    _ => Err(format!("the stack allocation {}", self.described(*dest))),
                };
                (dest.0, name.clone(), layout)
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
    /// reads; a block's ops stay contiguous. The block's id.
    fn load_block(&self, block: &MirBlock, loaded: &mut LoadedFunction) -> BlockId {
        let id = loaded.place_block(block.instrs.len());
        let base = loaded.blocks[id].first;
        for (at, instruction) in block.instrs.iter().enumerate() {
            let regions: Vec<BlockId> = regions(instruction)
                .into_iter()
                .map(|region| self.load_block(region, loaded))
                .collect();
            loaded.ops[base + at] = match region_op(instruction, &regions) {
                Some(region) => Op::Region(Box::new(region)),
                None => self.decode(instruction, loaded),
            };
        }
        loaded.blocks[id].term = Term::of(&block.term);
        id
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
        let flag = |raises: &Option<Raises>| raises.as_ref().map(|raises| raises.flag);
        match instruction {
            MirInstr::Const { dest, k } => self.decode_const(*dest, k, loaded),
            // The driver resolves every `kgen.source_loc` before the VM
            // runs, so one left is outside every source.
            MirInstr::SourceLoc { dest, .. } => self.decode_source_location(
                *dest,
                &mojito_mir::mir::unknown_source_location(),
                loaded,
            ),
            MirInstr::MaterializeLiteral { dest, value, .. } => {
                self.decode_literal(*dest, *value, loaded)
            }
            MirInstr::GlobalConstant { dest, value } => {
                self.decode_global_constant(*dest, value, self.slot(*dest, loaded)?)
            }
            MirInstr::MakeClosure {
                dest,
                function,
                captured,
                ..
            } => self.decode_make_closure(*dest, function, captured, loaded),
            MirInstr::CallIndirect {
                dest,
                callee,
                raises,
                args,
                ..
            } => self.decode_call_indirect(
                *dest,
                *callee,
                args,
                raises.as_ref().map(Raise::from),
                loaded,
            ),
            MirInstr::BinOp {
                op,
                dest,
                a,
                b,
                raises,
                ..
            } => self.decode_binary(*op, *dest, [*a, *b], flag(raises), loaded),
            MirInstr::UnOp {
                op,
                dest,
                a,
                raises,
            } => self.decode_unary(*op, *dest, *a, flag(raises), loaded),
            MirInstr::Pop {
                dest, op, operands, ..
            } => self.decode_pop(*op, *dest, operands, loaded),
            MirInstr::Select {
                dest,
                condition,
                on_true,
                on_false,
            } => self.decode_select(*dest, [*condition, *on_true, *on_false], loaded),
            MirInstr::Call {
                dest,
                func,
                raises,
                args,
                result,
                ..
            } => self.decode_call(
                &func.0,
                args,
                *result,
                *dest,
                raises.as_ref().map(Raise::from),
                loaded,
            ),
            MirInstr::ExternalCall { dest, symbol, args } => {
                self.decode_external_call(symbol, args, *dest, loaded)
            }
            _ => Err(String::new()),
        }
    }

    /// The memory or pointer op `instruction` is, `None` when it is none
    /// of them.
    fn decode_memory(
        &self,
        instruction: &MirInstr,
        loaded: &LoadedFunction,
    ) -> Result<Option<Op>, String> {
        Ok(Some(match instruction {
            MirInstr::PopLoad { dest, pointer } => self.decode_load(*dest, *pointer, loaded)?,
            MirInstr::PopStore { value, pointer } => self.decode_store(*value, *pointer, loaded)?,
            // A lifetime marker does nothing at run time, as upstream's
            // interpreter folds it away.
            MirInstr::StackAllocLifetimeStart { .. } | MirInstr::StackAllocLifetimeEnd { .. } => {
                Op::Nothing
            }
            MirInstr::StackAllocation { dest, .. } => {
                self.decode_stack_allocation(*dest, loaded)?
            }
            MirInstr::StructGep {
                dest,
                container,
                index,
            } => self.decode_struct_gep(*dest, *container, index, loaded)?,
            MirInstr::VariantBitcast { dest, variant, .. } => {
                self.decode_variant_bitcast(*dest, *variant, loaded)?
            }
            MirInstr::VariantDiscrGep { dest, variant } => self.gep(*dest, *variant, 0, loaded)?,
            MirInstr::StoreToMem { dest, src } => self.decode_store_to_mem(*dest, *src, loaded)?,
            MirInstr::PointerConvert { dest, value } | MirInstr::PointerBitcast { dest, value } => {
                self.copy(*value, *dest, loaded)?
            }
            MirInstr::ArrayGep { dest, array, index } => {
                self.decode_array_gep(*dest, *array, *index, loaded)?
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
        Some(match instruction {
            MirInstr::GetField { dest, base, field } => {
                self.decode_get_field(*dest, *base, field, loaded)
            }
            MirInstr::MakeStruct { dest, fields } => self.decode_make_struct(*dest, fields, loaded),
            MirInstr::MakeArray { dest, elems } => self.decode_make_array(*dest, elems, loaded),
            MirInstr::ArrayRepeat { dest, value } => {
                self.decode_array_repeat(*dest, *value, loaded)
            }
            MirInstr::StructExtract { dest, base, index } => {
                self.decode_struct_extract(*dest, *base, index, loaded)
            }
            MirInstr::ArrayGet { dest, array, index } => {
                self.decode_array_get(*dest, *array, index, loaded)
            }
            MirInstr::ArrayReplace {
                dest,
                array,
                value,
                index,
            } => self.decode_array_replace(*dest, *array, *value, index, loaded),
            MirInstr::CopyValue {
                dest,
                value,
                constructor,
            } => self.decode_copy_value(*dest, *value, constructor.as_deref(), loaded),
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
            ),
            MirInstr::VariantIs {
                dest,
                variant,
                index,
            } => self.decode_variant_is(*dest, *variant, index, loaded),
            MirInstr::VariantTag { dest, variant } => {
                self.decode_variant_tag(*dest, *variant, loaded)
            }
            MirInstr::VariantGet {
                dest,
                variant,
                index,
            } => self.decode_variant_get(*dest, *variant, index, loaded),
            MirInstr::VariantTake {
                dest,
                variant,
                index,
            } => self.decode_variant_take(*dest, *variant, index, loaded),
            MirInstr::VariantCopy {
                dest,
                variant,
                index,
                constructor,
            } => self.decode_variant_copy(*dest, *variant, index, constructor.as_deref(), loaded),
            _ => return None,
        })
    }

    /// A constant into `dest`: `#interp.uninitmem`, an attribute, nothing
    /// for a zero-sized register, its bytes when the lane encoder covers
    /// it, or its image.
    pub(super) fn decode_const(
        &self,
        dest: Reg,
        k: &Const,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        if matches!(k, Const::UninitMem) {
            return Ok(Op::Uninit {
                dest: self.slot(dest, loaded)?,
            });
        }
        if let Const::Value(value) = k
            && loaded.attributes[dest.0 as usize]
        {
            return Ok(Op::Attribute {
                dest,
                value: Box::new(value.clone()),
            });
        }
        let dest_slot = self.slot(dest, loaded)?;
        Ok(if dest_slot.size == 0 {
            Op::Nothing
        } else if let Some(bytes) = self.const_bytes(k, dest, dest_slot) {
            Op::Const {
                dest: dest_slot,
                bytes,
            }
        } else {
            Op::Materialize {
                dest: dest_slot,
                image: Box::new(self.materialized(k, dest)?),
            }
        })
    }

    /// `kgen.source_loc` into `dest`, materializing `point`: where the op
    /// reports. In concrete MIR only a compile-time application still
    /// holds one, as the driver resolved every run-time op to constants,
    /// and it answers the pin's parameter-context placeholder.
    pub(super) fn decode_source_location(
        &self,
        dest: Reg,
        point: &CtValue,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let ty = self
            .reg_type(dest)
            .ok_or_else(|| format!(" into {}", self.described(dest)))?;
        let image = mojito_native_core::materialize::materialize(self.layout, point, ty)
            .map_err(|error| format!(" into {} ({error})", self.described(dest)))?;
        Ok(Op::Materialize {
            dest: self.slot(dest, loaded)?,
            image: Box::new(image),
        })
    }

    /// A literal's materialization into `dest`: the literal's value is the
    /// type of `value`, imaged at the scalar it crosses into.
    pub(super) fn decode_literal(
        &self,
        dest: Reg,
        value: Reg,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let literal = self
            .reg_type(value)
            .and_then(crate::crossing::literal_vm_to_ct)
            .ok_or_else(|| format!(" of {}", self.described(value)))?;
        let ty = self
            .reg_type(dest)
            .ok_or_else(|| format!(" into {}", self.described(dest)))?;
        let image = mojito_native_core::materialize::materialize(self.layout, &literal, ty)
            .map_err(|error| format!(" into {} ({error})", self.described(dest)))?;
        Ok(Op::Materialize {
            dest: self.slot(dest, loaded)?,
            image: Box::new(image),
        })
    }

    /// An indirect call through the callable in `callee` of `args`.
    pub(super) fn decode_call_indirect(
        &self,
        dest: Reg,
        callee: Reg,
        args: &[Reg],
        raises: Option<Raise>,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        Ok(Op::CallIndirect {
            callee: self.slot(callee, loaded)?,
            operands: args
                .iter()
                .map(|arg| {
                    Ok(IndirectOperand {
                        slot: self.slot(*arg, loaded)?,
                        ty: self.reg_type(*arg).cloned(),
                    })
                })
                .collect::<Result<_, String>>()?,
            dest: match self.reg_type(dest) {
                Some(ty) if !matches!(ty.kind(), TyKind::Never) => Some(self.slot(dest, loaded)?),
                _ => None,
            },
            raises: self.edge(raises, loaded)?,
        })
    }

    /// A binary operator over the lanes of `operands`, its raise flag
    /// `flag` when it raises.
    pub(super) fn decode_binary(
        &self,
        op: InfixOp,
        dest: Reg,
        [a, b]: [Reg; 2],
        flag: Option<Reg>,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        Ok(Op::Binary {
            op,
            a: self.lanes(a, loaded)?,
            b: self.lanes(b, loaded)?,
            dest: self.lanes(dest, loaded)?,
            flag: flag.map(|flag| self.slot(flag, loaded)).transpose()?,
        })
    }

    /// A prefix operator over the lanes of `a`, its raise flag `flag` when
    /// it raises.
    pub(super) fn decode_unary(
        &self,
        op: PrefixOp,
        dest: Reg,
        a: Reg,
        flag: Option<Reg>,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        Ok(Op::Unary {
            op,
            a: self.lanes(a, loaded)?,
            dest: self.lanes(dest, loaded)?,
            flag: flag.map(|flag| self.slot(flag, loaded)).transpose()?,
        })
    }

    /// The `pop` op `op` over `operands`: a dtype code's identity, an
    /// address read as an index, an offset address, a string read, or an
    /// op over lanes.
    pub(super) fn decode_pop(
        &self,
        op: PopOp,
        dest: Reg,
        operands: &[Reg],
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        if op.is_dtype_code() {
            return match operands {
                [src] => Ok(Op::Copy {
                    src: self.slot(*src, loaded)?,
                    dest: self.slot(dest, loaded)?,
                }),
                _ => Err(format!(" `pop.{}` of no one operand", op.mnemonic())),
            };
        }
        match (op, operands) {
            (PopOp::PointerToIndex, [pointer]) => self.copy(*pointer, dest, loaded),
            (PopOp::PointerToIndex, _) => {
                Err(" `pop.pointer_to_index` of no one operand".to_string())
            }
            (PopOp::Offset, [pointer, delta]) => Ok(Op::Offset {
                pointer: self.slot(*pointer, loaded)?,
                delta: self.index_slot(*delta, loaded)?,
                stride: self.pointee_size(*pointer)?,
                dest: self.slot(dest, loaded)?,
            }),
            (PopOp::Offset, _) => Err(" `pop.offset` of no pointer and index".to_string()),
            (op, [string]) if op.is_string_read() => {
                self.decode_string_read(op, *string, self.slot(dest, loaded)?, loaded)
            }
            (op, _) if op.is_string_read() => {
                Err(format!(" `pop.{}` of no one operand", op.mnemonic()))
            }
            (op, operands) => Ok(Op::Pop {
                op,
                operands: operands
                    .iter()
                    .map(|operand| self.lanes(*operand, loaded))
                    .collect::<Result<_, _>>()?,
                dest: self.lanes(dest, loaded)?,
            }),
        }
    }

    /// `select` of one of `on_true` and `on_false` by `condition`.
    pub(super) fn decode_select(
        &self,
        dest: Reg,
        [condition, on_true, on_false]: [Reg; 3],
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        Ok(Op::Select {
            condition: self.slot(condition, loaded)?,
            on_true: self.slot(on_true, loaded)?,
            on_false: self.slot(on_false, loaded)?,
            dest: self.slot(dest, loaded)?,
        })
    }

    /// An external call of `symbol` over `args`: the heap's `mjrt_alloc`
    /// and `mjrt_free`, or a host callee ([`Self::decode_external`]).
    pub(super) fn decode_external_call(
        &self,
        symbol: &str,
        args: &[Reg],
        dest: Option<Reg>,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        match (symbol, args) {
            ("mjrt_alloc", [size, align]) => {
                let dest =
                    dest.ok_or_else(|| " of `mjrt_alloc` that yields nothing".to_string())?;
                Ok(Op::Alloc {
                    size: self.lanes(*size, loaded)?,
                    align: self.lanes(*align, loaded)?,
                    dest: self.slot(dest, loaded)?,
                    element: self
                        .reg_type(dest)
                        .and_then(|ty| ty.kind().address_parts())
                        .map(|(element, _)| element.clone()),
                })
            }
            ("mjrt_free", [pointer]) => Ok(Op::Free {
                pointer: self.slot(*pointer, loaded)?,
            }),
            (symbol, args) => self.decode_external(symbol, args, dest, loaded),
        }
    }

    /// `pop.load` into `dest` through the address `pointer` holds.
    pub(super) fn decode_load(
        &self,
        dest: Reg,
        pointer: Reg,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        Ok(Op::Load {
            pointer: self.slot(pointer, loaded)?,
            offset: 0,
            dest: moved(self.slot(dest, loaded)?, self.reg_type(dest)),
            checked: self.reg_type(dest).is_some_and(scalar),
        })
    }

    /// `pop.store` of `value` through the address `pointer` holds.
    pub(super) fn decode_store(
        &self,
        value: Reg,
        pointer: Reg,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        Ok(Op::Store {
            pointer: self.slot(pointer, loaded)?,
            value: moved(self.slot(value, loaded)?, self.reg_type(value)),
            trace: loaded.traces.get(&pointer.0).copied(),
        })
    }

    /// `pop.stack_allocation` into `dest`: its storage in the frame.
    pub(super) fn decode_stack_allocation(
        &self,
        dest: Reg,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let (site, size) = loaded
            .allocations
            .get(&dest.0)
            .cloned()
            .unwrap_or_else(|| Err(format!("the stack allocation {}", self.described(dest))))
            .map_err(|what| format!(" of {what}"))?;
        Ok(Op::StackAllocation {
            site,
            size,
            dest: self.slot(dest, loaded)?,
        })
    }

    /// `kgen.struct_gep`: the address of field `index` of the struct
    /// `container` addresses, at its offset in the struct's layout.
    pub(super) fn decode_struct_gep(
        &self,
        dest: Reg,
        container: Reg,
        index: &FieldIndex,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let ty = self.gep_pointee(container)?;
        let index = index
            .known()
            .ok_or_else(|| format!(" of `{ty}`'s symbolic field `{index}`"))?;
        let fields = self
            .declarations
            .struct_gep_fields(&ty)
            .ok_or_else(|| format!(" of a field of `{ty}`, which declares none"))?;
        let offset = self
            .layout
            .struct_layout(&fields)
            .map_err(|error| format!(" of a field of `{ty}` ({error:?})"))?
            .offsets
            .get(index)
            .copied()
            .ok_or_else(|| format!(" of `{ty}`'s absent field {index}"))?;
        self.gep(dest, container, offset, loaded)
    }

    /// `pop.variant.bitcast`: the address of the payload of the `Variant`
    /// `variant` addresses, at its offset in the variant's layout.
    pub(super) fn decode_variant_bitcast(
        &self,
        dest: Reg,
        variant: Reg,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let ty = self.gep_pointee(variant)?;
        let TyKind::Variant(alternatives) = ty.kind() else {
            return Err(format!(" of a Variant payload of `{ty}`"));
        };
        let offset = self
            .layout
            .variant_layout(alternatives)
            .map_err(|error| format!(" of a Variant ({error:?})"))?
            .payload_offset;
        self.gep(dest, variant, offset, loaded)
    }

    /// The address `offset` bytes past the one `pointer` holds:
    /// `kgen.struct_gep`, `pop.variant.bitcast`, and
    /// `pop.variant.discr_gep`, whose tag is at offset 0.
    pub(super) fn gep(
        &self,
        dest: Reg,
        pointer: Reg,
        offset: u64,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        Ok(Op::Gep {
            pointer: self.slot(pointer, loaded)?,
            offset,
            dest: self.slot(dest, loaded)?,
        })
    }

    /// `store_to_mem` of `src` into fresh compile-time memory.
    pub(super) fn decode_store_to_mem(
        &self,
        dest: Reg,
        src: Reg,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let align = self
            .reg_type(src)
            .and_then(|ty| self.layout.layout_of(ty).ok())
            .ok_or_else(|| format!(" of {}", self.described(src)))?
            .align;
        Ok(Op::StoreToMem {
            src: self.slot(src, loaded)?,
            align,
            dest: self.slot(dest, loaded)?,
            held: self.reg_type(src).cloned(),
        })
    }

    /// `array.gep`: the address of element `index` of the array `array`
    /// addresses.
    pub(super) fn decode_array_gep(
        &self,
        dest: Reg,
        array: Reg,
        index: Reg,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let element = self
            .reg_type(array)
            .and_then(|ty| match ty.kind() {
                TyKind::KgenPointer { element, .. } => match element.kind() {
                    TyKind::PopArray { element, .. } => Some(element.clone()),
                    _ => None,
                },
                _ => None,
            })
            .ok_or_else(|| format!(" of {}", self.described(array)))?;
        Ok(Op::Offset {
            pointer: self.slot(array, loaded)?,
            delta: self.index_slot(index, loaded)?,
            stride: self
                .layout
                .layout_of(&element)
                .map_err(|error| format!(" of a `{element}` element ({error:?})"))?
                .size,
            dest: self.slot(dest, loaded)?,
        })
    }

    /// `struct.create` into `dest` of one register per field.
    pub(super) fn decode_make_struct(
        &self,
        dest: Reg,
        fields: &[Reg],
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let ty = self
            .reg_type(dest)
            .ok_or_else(|| format!(" into {}", self.described(dest)))?;
        let types = self.aggregate_fields(ty)?;
        self.assemble(dest, &types, fields, loaded)
    }

    /// `array.create` into `dest` of one register per element.
    pub(super) fn decode_make_array(
        &self,
        dest: Reg,
        elems: &[Reg],
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let (element, size) = self.array_shape(dest)?;
        if elems.len() != size {
            return Err(format!(" of {} elements into {size}", elems.len()));
        }
        self.assemble(dest, &vec![element; size], elems, loaded)
    }

    /// `array.repeat` into `dest` of `value` in every element.
    pub(super) fn decode_array_repeat(
        &self,
        dest: Reg,
        value: Reg,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let (element, size) = self.array_shape(dest)?;
        self.assemble(dest, &vec![element; size], &vec![value; size], loaded)
    }

    /// `struct.extract` of element `index` of the literal struct or pack
    /// `base`.
    pub(super) fn decode_struct_extract(
        &self,
        dest: Reg,
        base: Reg,
        index: &Const,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let ty = self
            .reg_type(base)
            .ok_or_else(|| format!(" of {}", self.described(base)))?;
        let types = mojito_types::types::literal_struct_elements(ty)
            .or_else(|| match ty.kind() {
                TyKind::RuntimePack(elements) => Some(elements.clone()),
                _ => None,
            })
            .ok_or_else(|| format!(" of {}", self.described(base)))?;
        let element = index
            .index_attribute()
            .and_then(|index| usize::try_from(index).ok())
            .filter(|index| *index < types.len())
            .ok_or_else(|| format!(" of the element `{index:?}`"))?;
        let offsets = self.offsets(&types)?;
        self.extract(base, offsets[element], &types[element], dest, loaded)
    }

    /// `array.get` of element `index` of the array `array`.
    pub(super) fn decode_array_get(
        &self,
        dest: Reg,
        array: Reg,
        index: &Const,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let (element, offset) = self.array_element(array, index)?;
        self.extract(array, offset, &element, dest, loaded)
    }

    /// `array.replace`: the array `array` with element `index` `value`.
    pub(super) fn decode_array_replace(
        &self,
        dest: Reg,
        array: Reg,
        value: Reg,
        index: &Const,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let (element, offset) = self.array_element(array, index)?;
        let (src, dest, value) = (
            self.slot(array, loaded)?,
            self.slot(dest, loaded)?,
            self.slot(value, loaded)?,
        );
        if src.size != dest.size {
            return Err(format!(" of {} bytes into {} bytes", src.size, dest.size));
        }
        self.same_size(value, &element)?;
        Ok(Op::Replace {
            src,
            value,
            offset: usize::try_from(offset).map_err(|_| " past the address space")?,
            dest,
        })
    }

    /// `value.copy` of `value`: through the constructor it names, or bit
    /// for bit.
    pub(super) fn decode_copy_value(
        &self,
        dest: Reg,
        value: Reg,
        constructor: Option<&str>,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        match constructor {
            Some(constructor) => self.constructor_call(
                constructor,
                self.slot(value, loaded)?,
                self.slot(dest, loaded)?,
                None,
            ),
            None => self.copy(value, dest, loaded),
        }
    }

    /// `variant.is`: whether `variant` holds alternative `index`.
    pub(super) fn decode_variant_is(
        &self,
        dest: Reg,
        variant: Reg,
        index: &VariantIndex,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let (_, tag, _) = self.variant_payload(variant, index)?;
        Ok(Op::VariantIs {
            variant: self.slot(variant, loaded)?,
            tag,
            dest: self.slot(dest, loaded)?,
        })
    }

    /// `variant.tag`: the alternative `variant` holds, as an `Int`.
    pub(super) fn decode_variant_tag(
        &self,
        dest: Reg,
        variant: Reg,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        self.variant_alternatives(variant)?;
        let dest = self.slot(dest, loaded)?;
        if dest.size != 8 {
            return Err(format!(" into a {}-byte register", dest.size));
        }
        Ok(Op::VariantTag {
            variant: self.slot(variant, loaded)?,
            dest,
        })
    }

    /// `variant.get`: the payload of alternative `index`, under a guard
    /// that `variant` holds it.
    pub(super) fn decode_variant_get(
        &self,
        dest: Reg,
        variant: Reg,
        index: &VariantIndex,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let (selected, tag, payload_offset) = self.variant_payload(variant, index)?;
        let Op::Extract { src: payload, dest } =
            self.extract(variant, payload_offset, &selected, dest, loaded)?
        else {
            return Err(String::new());
        };
        Ok(Op::VariantGet {
            variant: self.slot(variant, loaded)?,
            tag,
            payload,
            dest,
            names: self
                .variant_alternatives(variant)?
                .iter()
                .map(ToString::to_string)
                .collect(),
        })
    }

    /// `variant.take`: the payload of alternative `index`, unguarded.
    pub(super) fn decode_variant_take(
        &self,
        dest: Reg,
        variant: Reg,
        index: &VariantIndex,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let (selected, _, payload_offset) = self.variant_payload(variant, index)?;
        self.extract(variant, payload_offset, &selected, dest, loaded)
    }

    /// `variant.copy`: a `Variant` holding alternative `index` of
    /// `variant`, its payload copied bit for bit or through the
    /// constructor it names.
    pub(super) fn decode_variant_copy(
        &self,
        dest: Reg,
        variant: Reg,
        index: &VariantIndex,
        constructor: Option<&str>,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let (selected, tag, payload_offset) = self.variant_payload(variant, index)?;
        let source = Slot {
            offset: self.slot(variant, loaded)?.offset + payload_offset as usize,
            size: self.size_of(&selected)?,
        };
        self.variant_with(dest, tag, payload_offset, source, constructor, loaded)
    }

    /// `field.get`: of a value, the field's bytes at its loaded offset in
    /// the base register; through a reference, a load at that offset past
    /// the address the reference holds.
    pub(super) fn decode_get_field(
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
        Ok(Op::Load {
            pointer: register(base, loaded)
                .ok_or_else(|| format!(" of {}", self.described(base)))?,
            offset,
            dest: moved(dest_slot, Some(&field_ty)),
            checked: scalar(&field_ty),
        })
    }

    /// `variant.make`: the tag, and the payload moved in bit for bit, or
    /// through the `__moveinit__` the op names.
    pub(super) fn decode_make_variant(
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
        // A by-address `read` or `deinit` source is bound to a copy of the
        // register, as a value handed to a by-address slot is; a result
        // passed in memory is bound to fresh storage the call returns.
        let operands = match self.program.bindings(callee) {
            [Binding::Address | Binding::Value] => vec![Operand::Value(source)],
            [Binding::Address | Binding::Value, Binding::Out] => {
                vec![Operand::Value(source), Operand::Out]
            }
            _ => return Err(format!(" through `{constructor}`, which is no constructor")),
        };
        Ok(Op::Call {
            callee,
            operands,
            dest: Some(dest),
            raises: None,
            variant,
            attribute: None,
        })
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
        self.declarations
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
    /// parameter slot ([`Binding`]): an initializer's `out self` takes the
    /// call's result slot, or fresh storage when it passes none, and every
    /// other slot takes the next operand, a by-address slot's a reference
    /// to the caller's storage.
    pub(super) fn decode_call(
        &self,
        name: &str,
        args: &[Reg],
        result: Option<Reg>,
        dest: Reg,
        raises: Option<Raise>,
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
        let entries = &self.program.entries[callee];
        let mut args = args.iter();
        let operands = bindings
            .iter()
            .enumerate()
            .map(|(at, &binding)| {
                if binding == Binding::Out {
                    return Ok(match result {
                        Some(slot_reg) => Operand::Address(slot(slot_reg)?),
                        None => Operand::Out,
                    });
                }
                let arg = *args.next().unwrap_or(&dest);
                let operand = slot(arg)?;
                let entry = entries.get(at).and_then(Option::as_ref);
                let entry_size = entry
                    .and_then(|ty| self.layout.layout_of(ty).ok())
                    .map(|layout| layout.size as usize);
                Ok(
                    match operand_form(binding, entry, self.reg_type(arg), operand.size, entry_size)
                    {
                        OperandForm::Value => Operand::Value(operand),
                        OperandForm::Address => Operand::Address(operand),
                        OperandForm::Referent { checked } => {
                            Operand::Referent(operand, entry_size.unwrap_or(0), checked)
                        }
                    },
                )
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
            variant: None,
            attribute,
        })
    }

    /// An atomic access: its address register, its operands, and its
    /// result, if it yields one, laid out as the value it accesses.
    pub(super) fn decode_atomic(
        &self,
        op: AtomicOp,
        dest: Option<Reg>,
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
        let described = |reg: Option<Reg>| {
            reg.map_or_else(
                || " into nothing".to_string(),
                |reg| format!(" of {}", self.described(reg)),
            )
        };
        let value_reg = match op {
            AtomicOp::Load => dest,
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
                    shape: shape.ok_or_else(|| described(dest))?,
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
        let flag_offset = match (op, dest.and_then(|dest| self.reg_type(dest)).map(Ty::kind)) {
            (AtomicOp::Cmpxchg { .. }, Some(TyKind::Tuple(elements))) => {
                let layout = self
                    .layout
                    .struct_layout(elements)
                    .map_err(|error| format!(" into a `cmpxchg` result ({error:?})"))?;
                usize::try_from(layout.offsets.get(1).copied().unwrap_or(0)).unwrap_or(0)
            }
            (AtomicOp::Cmpxchg { .. }, _) => return Err(described(dest)),
            _ => 0,
        };
        let dest = dest.map(slot).transpose()?;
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
        self.storage_layout(&element)
            .map(|layout| layout.size)
            .map_err(|error| format!(" of a `{element}` element ({error:?})"))
    }

    /// The layout of storage holding a `ty`: its value's, but zero-sized
    /// for `Never`, as the native backend lowers it. Such storage is the
    /// error slot of a `raises E` instance at `E = Never`, which no raise
    /// writes.
    fn storage_layout(&self, ty: &Ty) -> Result<Layout, LayoutError> {
        if *ty == TyKind::Never {
            return Ok(Layout::new(0, 1));
        }
        self.layout.layout_of(ty)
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

    /// The element type of the address register `reg`.
    fn pointee(&self, reg: Reg) -> Option<Ty> {
        self.reg_type(reg)
            .and_then(|ty| ty.kind().address_parts())
            .map(|(element, _)| element.clone())
    }

    /// The byte offset and type of the field `field` of a value of `ty`.
    pub(super) fn field_offset(&self, ty: &Ty, field: &str) -> Result<(u64, Ty), String> {
        // A `SIMD` value is its `!kgen.simd` storage, its one field.
        if let Some(storage) = mojito_types::types::simd_storage(ty) {
            return (field == "_mlir_value")
                .then_some((0, storage))
                .ok_or_else(|| format!(" of the field `{field}` of `{ty}`"));
        }
        let fields = self
            .declarations
            .field_types(ty)
            .ok_or_else(|| format!(" of a field of `{ty}`, which declares none"))?;
        let position = fields
            .iter()
            .position(|(name, _)| name == field)
            .ok_or_else(|| format!(" of `{ty}`'s absent field `{field}`"))?;
        let types: Vec<Ty> = fields.iter().map(|(_, ty)| ty.clone()).collect();
        let layout = self
            .layout
            .struct_layout(&types)
            .map_err(|error| format!(" of a field of `{ty}` ({error:?})"))?;
        Ok((layout.offsets[position], types[position].clone()))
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
        self.body.reg_types.get(&reg.0)
    }

    /// The place of `reg` in the register block, or why it has none.
    pub(super) fn slot(&self, reg: Reg, loaded: &LoadedFunction) -> Result<Slot, String> {
        register(reg, loaded).ok_or_else(|| format!(" of {}", self.described(reg)))
    }

    /// The element type of the `!kgen.pointer` register `pointer`.
    fn gep_pointee(&self, pointer: Reg) -> Result<Ty, String> {
        match self.reg_type(pointer).map(Ty::kind) {
            Some(TyKind::KgenPointer { element, .. }) => Ok(element.clone()),
            _ => Err(format!(" of {}", self.described(pointer))),
        }
    }

    /// `reg` described by its type, for an unsupported op's report.
    pub(super) fn described(&self, reg: Reg) -> String {
        self.reg_type(reg).map_or_else(
            || format!("the untyped register %r{}", reg.0),
            |ty| format!("`{ty}`"),
        )
    }
}

/// The register `reg`'s place in `loaded`'s register block, when its type
/// has a layout.
pub(super) fn register(reg: Reg, loaded: &LoadedFunction) -> Option<Slot> {
    loaded.registers.get(reg.0 as usize).copied().flatten()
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

/// The region op `instruction` is, its regions loaded as `blocks`, in the
/// order [`regions`] lists them; `None` when it is no region op.
fn region_op(instruction: &MirInstr, blocks: &[BlockId]) -> Option<RegionOp> {
    let mut blocks = blocks.iter().copied();
    let mut next = || blocks.next();
    Some(match instruction {
        MirInstr::If {
            results,
            cond,
            elifs,
            else_args,
            ..
        } => RegionOp::If {
            cond: *cond,
            then: next()?,
            elifs: elifs
                .iter()
                .map(|elif| {
                    Some(Elif {
                        cond_args: elif.cond_args.clone(),
                        cond: next()?,
                        then_args: elif.then_args.clone(),
                        then: next()?,
                    })
                })
                .collect::<Option<_>>()?,
            else_args: else_args.clone(),
            orelse: next()?,
            results: results.clone(),
        },
        MirInstr::Loop {
            label,
            operands,
            args,
            results,
            ..
        } => RegionOp::Loop {
            label: *label,
            operands: operands.clone(),
            args: args.clone(),
            body: next()?,
            results: results.clone(),
        },
        MirInstr::Match {
            results,
            cases,
            else_args,
            ..
        } => RegionOp::Match {
            cases: cases
                .iter()
                .map(|case| Some((case.args.clone(), next()?)))
                .collect::<Option<_>>()?,
            else_args: else_args.clone(),
            orelse: next()?,
            results: results.clone(),
        },
        MirInstr::Try {
            label,
            results,
            handlers,
            else_args,
            orelse,
            ..
        } => RegionOp::Try {
            label: *label,
            body: next()?,
            handlers: handlers
                .iter()
                .map(|handler| Some((handler.args.clone(), next()?)))
                .collect::<Option<_>>()?,
            else_args: else_args.clone(),
            orelse: match orelse {
                Some(_) => Some(next()?),
                None => None,
            },
            results: results.clone(),
        },
        _ => return None,
    })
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
            handlers,
            orelse,
            ..
        } => std::iter::once(&**body)
            .chain(handlers.iter().map(|handler| &handler.block))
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

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_types::origin::{Mutability, Origin, RefTy};
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::AddressSpaceSlot;

    fn pointer(element: Ty) -> Ty {
        Ty::pointer(
            element,
            Origin::Static,
            &Mutability::Immutable,
            AddressSpaceSlot::GENERIC,
        )
    }

    fn reference(referent: Ty) -> Ty {
        Ty::lit_ref(RefTy {
            referent,
            origin: Origin::Static,
            mutability: Mutability::Immutable,
            address_space: AddressSpaceSlot::GENERIC,
        })
    }

    fn raw(element: Ty) -> Ty {
        Ty::kgen_pointer(element, AddressSpaceSlot::GENERIC)
    }

    fn form(binding: Binding, entry: &Ty, operand: &Ty) -> OperandForm {
        operand_form(binding, Some(entry), Some(operand), 8, Some(8))
    }

    #[test]
    fn a_by_address_slot_copies_a_value_of_its_own_type() {
        let ptr = pointer(Ty::int());
        assert_eq!(
            form(Binding::Address, &raw(ptr.clone()), &ptr),
            OperandForm::Value
        );
        assert_eq!(
            form(Binding::Address, &raw(ptr.clone()), &reference(ptr)),
            OperandForm::Address
        );
        assert_eq!(
            form(Binding::Address, &raw(Ty::int()), &Ty::int()),
            OperandForm::Value
        );
    }

    #[test]
    fn a_by_value_slot_reads_through_a_reference() {
        let ptr = pointer(Ty::int());
        assert_eq!(
            form(Binding::Value, &ptr, &reference(ptr.clone())),
            OperandForm::Referent { checked: true }
        );
        assert_eq!(form(Binding::Value, &ptr, &ptr), OperandForm::Value);
        assert_eq!(
            form(Binding::Value, &Ty::int(), &reference(Ty::int())),
            OperandForm::Referent { checked: true }
        );
        let holder: Ty = TyKind::Struct(SymbolRef::new("Holder"), Vec::new()).into();
        assert_eq!(
            form(Binding::Value, &holder, &reference(holder.clone())),
            OperandForm::Referent { checked: false }
        );
    }

    #[test]
    fn a_reference_or_raw_address_slot_binds_the_reference() {
        let referent = Ty::int();
        assert_eq!(
            form(
                Binding::Value,
                &raw(referent.clone()),
                &reference(referent.clone())
            ),
            OperandForm::Value
        );
        assert_eq!(
            form(
                Binding::Value,
                &reference(referent.clone()),
                &reference(referent)
            ),
            OperandForm::Value
        );
    }
}
