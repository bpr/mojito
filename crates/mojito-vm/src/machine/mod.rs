//! The register VM: a concrete program interpreted over an emulated byte
//! address space at the native data layout, as upstream's elaborator runs a
//! concrete function on its interpreter (`docs/vm-memory-plan.md`). It runs
//! what its loaders lay out (`load.rs` over concrete MIR, `dialect.rs` over
//! the elaborator's `kgen.func` ops), each function's ops, blocks, and
//! region ops, and reads no MIR once a program is loaded.
//!
//! A register holds the bytes of its MIR type's layout in its frame's
//! register block, and an op reads it through its static type, never a
//! runtime tag. An op no corpus program or library body spells is
//! `RuntimeError::Unsupported("vm: <op>")` when control reaches it. The
//! one engine runs programs and the elaborator's compile-time
//! applications alike. See `docs/symbol-map.md`.

mod access;
mod comptime;
mod constants;
#[cfg(feature = "dialect")]
pub mod dialect;
mod host;
mod lanes;
mod load;
mod memory;
mod regions;
mod registers;
mod vector;

use crate::runtime::RuntimeError;
use load::{
    Binding, Edge, IndirectOperand, LaneSlot, LoadedFunction, LoadedProgram, Op, Operand,
    OperandForm, Part, Report, Slot, Source, operand_form,
};
use memory::{AddressSpace, AllocationKind, Held};
use mojito_ast::ast::InfixOp;
use mojito_mir::mir::{LoweredMir, MirProgram, Reg};
use mojito_native_core::layout::LayoutCx;
use mojito_native_core::materialize::{Image, Target};
use mojito_native_core::rt_abi;
use mojito_native_core::target::NativeTarget;
use mojito_types::ct::CtValue;
use mojito_types::mlir::{Lane, LaneFault};
use regions::{RegionCursor, RegisterFile, Transfer};
use registers::Block;
use std::collections::HashMap;
use vector::{lane_at, write_lanes};

pub use comptime::LoadedFragment;

/// The register VM, as a backend.
#[derive(Default)]
pub struct VmBackend {
    output: String,
    stderr: String,
    /// The target whose layout every register and allocation takes: the
    /// compilation's.
    target: Option<NativeTarget>,
    memory: AddressSpace,
    frames: Vec<Frame>,
    /// The address of the first function's code: function `i`'s code is
    /// the allocation `i` ids past it.
    code: u64,
    /// How many functions the program has, each with its code.
    functions: usize,
    /// Each literal text interned so far, by its bytes: the address of its
    /// read-only constant allocation, which holds a trailing NUL.
    texts: HashMap<Vec<u8>, u64>,
    /// The libc callees' descriptors, streams, `errno`, and environment.
    host: host::Host,
    /// The type each heap and compile-time allocation was made to hold,
    /// by allocation id: the element its `mjrt_alloc` result points at,
    /// or the value `store_to_mem` or a compile-time argument stored. A
    /// frozen pointer reads the allocation at it.
    held: HashMap<u64, mojito_types::types::Ty>,
    /// The fuel a compile-time evaluation running on the engine has left,
    /// `None` at run time.
    fuel: Option<usize>,
    /// The attribute the base frame of a compile-time evaluation returned,
    /// when its result is of a type with no native layout.
    attribute: Option<CtValue>,
    /// The function whose variables a run keeps as its top-level bindings
    /// (`__toplevel__`), and the bytes each slot held when it returned.
    toplevel: Option<usize>,
    captured: Vec<(String, mojito_types::types::Ty, Held)>,
    /// The final top-level variables, frozen, by name: the global bindings
    /// the CLI `run` dump and the evaluator tests read.
    bindings: Vec<(String, CtValue)>,
    /// Test-only ordered lifecycle-event log: raises and catches of an
    /// `Error`, in execution order. `None` (the default) records nothing;
    /// the native backend's trace lane compares against this sequence.
    lifecycle: Option<Vec<String>>,
}

impl VmBackend {
    /// A VM laying out for the host, as a compilation without a target
    /// does.
    #[must_use]
    pub fn new() -> Self {
        Self::with_target(None)
    }

    /// The VM laying out for `target`, or for the host when the
    /// compilation names none.
    #[must_use]
    pub fn with_target(target: Option<NativeTarget>) -> Self {
        Self {
            target: target.or_else(NativeTarget::host),
            ..Self::default()
        }
    }

    /// Enable the test-only ordered lifecycle-event log.
    pub fn enable_lifecycle_log(&mut self) {
        self.lifecycle = Some(Vec::new());
    }

    /// The recorded lifecycle events, in execution order.
    pub fn lifecycle_log(&self) -> Option<&[String]> {
        self.lifecycle.as_deref()
    }

    /// Serve standard input from `bytes` instead of the process's
    /// (test-only), so a differential harness feeds the VM and a native
    /// executable identical bytes.
    pub fn set_input_override(&mut self, bytes: Vec<u8>) {
        self.host.set_input(bytes);
    }

    /// Run lowered concrete MIR: module initialization, then `main()` when
    /// present.
    pub fn run_lowered(&mut self, mir: LoweredMir) -> Result<(), RuntimeError> {
        let mir: MirProgram = mir.into_program();
        let target = self.native_target()?;
        let structs = mojito_mir::mir::struct_field_index(&mir.declarations);
        let loaded = LoadedProgram::load(
            &mir,
            LayoutCx {
                target: &target,
                structs: &structs,
            },
        );
        drop(mir);
        let (toplevel, main) = (loaded.index_of("__toplevel__"), loaded.index_of("main"));
        self.run_loaded(&loaded, &structs, toplevel, main)
    }

    /// The final top-level bindings: each named variable of
    /// `__toplevel__`, frozen as it held when module initialization
    /// returned.
    pub fn bindings(&self) -> Vec<(String, CtValue)> {
        self.bindings.clone()
    }

    /// Captured standard output.
    pub fn output(&self) -> String {
        self.output.clone()
    }

    /// Captured standard error.
    pub fn stderr(&self) -> String {
        self.stderr.clone()
    }
}

impl VmBackend {
    /// Run the loaded program `loaded`, whose structs' fields `structs`
    /// index: module initialization, the function `toplevel`, then `main`,
    /// each when present.
    fn run_loaded(
        &mut self,
        loaded: &LoadedProgram,
        structs: &mojito_native_core::layout::StructFieldIndex,
        toplevel: Option<usize>,
        main: Option<usize>,
    ) -> Result<(), RuntimeError> {
        let target = self.native_target()?;
        // Each function's code is an allocation, whose address a function
        // value holds.
        self.functions = loaded.functions.len();
        self.code = self.load_code(self.functions)?;
        if let Some(index) = toplevel {
            self.toplevel = Some(index);
            self.call(loaded, index, &[])?;
            let cx = LayoutCx {
                target: &target,
                structs,
            };
            self.bindings = self.freeze_bindings(cx, loaded);
        }
        if let Some(index) = main {
            self.call(loaded, index, &[])?;
        }
        Ok(())
    }

    /// Run the function `index` with the operands `args` to its return,
    /// for the bytes of its result.
    fn call(
        &mut self,
        loaded: &LoadedProgram,
        index: usize,
        args: &[Bound],
    ) -> Result<Held, RuntimeError> {
        let base = self.frames.len();
        let frame = self.enter(loaded, index, args, None)?;
        self.frames.push(frame);
        let result = self.drive(loaded, base);
        if result.is_err() {
            while self.frames.len() > base {
                if let Some(frame) = self.frames.pop() {
                    self.release(&frame)?;
                }
            }
        }
        result
    }

    /// A frame of the function `index`: its stack allocation holding each
    /// `pop.stack_allocation`'s storage and each by-address parameter's,
    /// and each parameter's entry register bound: a by-value one to its
    /// operand's bytes, a by-address one to the address of the storage its
    /// operand addresses, or of its own storage holding the operand's
    /// bytes, and `out self` to its own storage.
    fn enter(
        &mut self,
        loaded: &LoadedProgram,
        index: usize,
        args: &[Bound],
        continuation: Option<Continuation>,
    ) -> Result<Frame, RuntimeError> {
        self.burn()?;
        let loaded_function = &loaded.functions[index];
        let name = &loaded_function.name;
        if self.frames.len() >= MAX_CALL_DEPTH {
            return Err(RuntimeError::Abort(format!(
                "stack overflow: calling `{name}` past {MAX_CALL_DEPTH} frames"
            )));
        }
        if args.len() != loaded_function.n_params {
            return Err(RuntimeError::ArityMismatch {
                name: name.clone(),
                expected: loaded_function.n_params,
                got: args.len(),
            });
        }
        let layout = &loaded_function.frame;
        let storage = self
            .memory
            .allocate(AllocationKind::Stack, layout.size, layout.align)?;
        let addresses: Vec<u64> = layout
            .offsets
            .iter()
            .map(|offset| offset.map_or(0, |offset| storage + offset))
            .collect();
        let mut registers = Block::new(loaded_function.block_size);
        let mut out = None;
        let mismatch = |bytes: usize, size: usize| {
            RuntimeError::Unsupported(format!(
                "vm: a {bytes}-byte operand bound to a {size}-byte parameter of `{name}`"
            ))
        };
        for (arg, param) in args.iter().zip(&loaded_function.params) {
            let storage = param
                .storage
                .map(|(site, size)| (addresses[site], size))
                .ok_or_else(|| {
                    RuntimeError::Unsupported(format!(
                        "vm: an address bound to a parameter of `{name}` with no storage"
                    ))
                });
            let address = match arg {
                Bound::Address(address) => *address,
                Bound::Out => {
                    let storage = storage?;
                    out = Some(storage);
                    storage.0
                }
                Bound::Bytes(held) if param.storage.is_some() => {
                    let (address, size) = storage?;
                    if held.bytes.len() != size {
                        return Err(mismatch(held.bytes.len(), size));
                    }
                    if !held.bytes.is_empty() {
                        self.memory.write_held(address, held)?;
                    }
                    address
                }
                Bound::Bytes(held) => {
                    let size = param.register.map_or(0, |slot| slot.size);
                    if held.bytes.len() != size {
                        return Err(mismatch(held.bytes.len(), size));
                    }
                    if let Some(slot) = param.register {
                        registers.put_at(slot.offset, held);
                    }
                    continue;
                }
            };
            if let Some(slot) = param.register.filter(|slot| slot.size == 8) {
                registers.write_at(slot.offset, &address.to_le_bytes());
            }
        }
        Ok(Frame {
            function: index,
            registers,
            addresses,
            storage,
            out,
            records: Vec::new(),
            cursor: RegionCursor::default(),
            continuation,
            attributes: HashMap::new(),
        })
    }

    /// Step the frame stack until the frame at depth `base` returns, for
    /// its result's bytes. A region op moves its frame's cursor, and a call
    /// pushes a child frame, so neither grows the host stack.
    fn drive(&mut self, loaded: &LoadedProgram, base: usize) -> Result<Held, RuntimeError> {
        'frames: loop {
            let mut frame = self.frames.pop().ok_or_else(|| {
                RuntimeError::Unsupported("vm: frame stack underflow".to_string())
            })?;
            let function = &loaded.functions[frame.function];
            let block = function.blocks.get(frame.cursor.block()).ok_or_else(|| {
                RuntimeError::Unsupported("vm: a block its function did not load".to_string())
            })?;
            while frame.cursor.instruction() < block.len {
                self.burn()?;
                let op = &function.ops[block.first + frame.cursor.instruction()];
                if let Op::Region(region) = op {
                    let mut registers =
                        Registers::of(&mut frame.registers, &mut frame.attributes, function);
                    frame.cursor.enter(region, &mut registers)?;
                    self.frames.push(frame);
                    continue 'frames;
                }
                frame.cursor.advance();
                if let Op::Call {
                    callee,
                    operands,
                    dest,
                    raises,
                    variant,
                    attribute,
                } = op
                {
                    let args = operands
                        .iter()
                        .map(|operand| self.bound(*operand, &frame))
                        .collect::<Result<Vec<_>, _>>()?;
                    if let Some((whole, tag)) = variant {
                        frame.registers.uninit(*whole);
                        frame.registers.write_at(whole.offset, &tag.to_le_bytes());
                    }
                    let child = self.enter(
                        loaded,
                        *callee,
                        &args,
                        Some(Continuation {
                            dest: *dest,
                            raises: raises.map(|edge| frame.raise_edge(edge)).transpose()?,
                            attribute: *attribute,
                        }),
                    )?;
                    self.frames.push(frame);
                    self.frames.push(child);
                    continue 'frames;
                }
                if let Op::CallIndirect {
                    callee,
                    operands,
                    dest,
                    raises,
                } = op
                {
                    let (index, args) = self.indirect(loaded, &frame, *callee, operands)?;
                    let child = self.enter(
                        loaded,
                        index,
                        &args,
                        Some(Continuation {
                            dest: *dest,
                            raises: raises.map(|edge| frame.raise_edge(edge)).transpose()?,
                            attribute: None,
                        }),
                    )?;
                    self.frames.push(frame);
                    self.frames.push(child);
                    continue 'frames;
                }
                self.burn()?;
                if !self.gated(op, &mut frame.registers)?
                    && !poisoned(op, &mut frame.registers)?
                    && !self.constant(op, &mut frame, loaded)?
                    && !access::access(
                        op,
                        &mut frame.registers,
                        &frame.addresses,
                        &mut self.memory,
                        self.fuel.is_some(),
                    )?
                {
                    execute(op, &mut frame.registers)?;
                }
                self.record_held(op, &frame.registers)?;
                if self.lifecycle.is_some()
                    && let Op::Store {
                        value,
                        trace: Some(trace),
                        ..
                    } = op
                {
                    let error = frame.registers.held(*value);
                    self.trace("raise", &error, *trace);
                    if trace.catch {
                        self.trace("catch", &error, *trace);
                    }
                }
            }
            self.burn()?;
            let mut registers =
                Registers::of(&mut frame.registers, &mut frame.attributes, function);
            let outcome = match frame
                .cursor
                .transfer(function, &block.term, &mut registers)?
            {
                Transfer::Moved => {
                    self.frames.push(frame);
                    continue;
                }
                // An initializer returns the `out self` storage it wrote.
                Transfer::Return(_) if let Some((address, size)) = frame.out => {
                    Outcome::Returned(self.memory.read_held(address, size)?)
                }
                Transfer::Return(Some(reg)) if function.attributes[reg.0 as usize] => {
                    Outcome::Attribute(frame.attributes.remove(&reg.0).ok_or_else(|| {
                        RuntimeError::TypeError(crate::runtime::UNINIT_READ.to_string())
                    })?)
                }
                Transfer::Return(reg) => Outcome::Returned(reg.map_or_else(
                    || Ok(Held::default()),
                    |reg| {
                        function.registers[reg.0 as usize]
                            .map(|slot| frame.registers.held(slot))
                            .ok_or_else(|| {
                                RuntimeError::Unsupported(
                                    "vm: return of a value with no native layout".to_string(),
                                )
                            })
                    },
                )?),
                Transfer::TryRaise {
                    label,
                    handler,
                    values,
                } => {
                    let mut registers =
                        Registers::of(&mut frame.registers, &mut frame.attributes, function);
                    frame
                        .cursor
                        .catch(function, label, handler, values, &mut registers)?;
                    self.frames.push(frame);
                    continue;
                }
                Transfer::ErrorReturn => Outcome::Raised(self.error_of(&frame, function)?),
            };
            if self.frames.len() == base && self.toplevel == Some(frame.function) {
                self.captured = self.capture(&frame, function);
            }
            self.release(&frame)?;
            if self.frames.len() == base {
                return match outcome {
                    Outcome::Returned(returned) => Ok(returned),
                    Outcome::Attribute(value) => {
                        self.attribute = Some(value);
                        Ok(Held::default())
                    }
                    Outcome::Raised(error) => Err(self.unhandled(function, &error)),
                };
            }
            let continuation = frame.continuation.ok_or_else(|| {
                RuntimeError::Unsupported("vm: a callee frame with no caller".to_string())
            })?;
            match outcome {
                Outcome::Returned(returned) => self.returned(&continuation, &returned)?,
                Outcome::Attribute(value) => {
                    let dest = continuation.attribute.ok_or_else(|| {
                        RuntimeError::Unsupported(
                            "vm: an attribute returned to a register with a layout".to_string(),
                        )
                    })?;
                    let caller = self.caller()?;
                    caller.attributes.insert(dest.0, value);
                    clear_flag(
                        &mut caller.registers,
                        continuation.raises.map(|edge| edge.flag),
                    );
                }
                Outcome::Raised(error) => match continuation.raises {
                    Some(edge) => {
                        if let Some(trace) = edge.catch {
                            self.trace("catch", &error, trace);
                        }
                        self.raised(continuation.dest, edge, &error)?;
                    }
                    // A call with no raise edge, which the verifier
                    // admits of no raising callee, lets the raise end
                    // the program.
                    None => return Err(self.unhandled(function, &error)),
                },
            }
        }
    }

    /// Hand the callee's `returned` result to its caller, the frame on top
    /// of the stack: its call's destination, and its raise edge's flag,
    /// cleared.
    fn returned(
        &mut self,
        continuation: &Continuation,
        returned: &Held,
    ) -> Result<(), RuntimeError> {
        let caller = self.caller()?;
        if let Some(dest) = continuation.dest {
            if dest.size != returned.bytes.len() {
                return Err(RuntimeError::Unsupported(format!(
                    "vm: a {}-byte result returned to a {}-byte register",
                    returned.bytes.len(),
                    dest.size
                )));
            }
            caller.registers.put_at(dest.offset, returned);
        }
        clear_flag(
            &mut caller.registers,
            continuation.raises.map(|edge| edge.flag),
        );
        Ok(())
    }

    /// Take the callee's raised `error` along its call's raise edge `edge`
    /// in its caller, the frame on top of the stack, as upstream's throwing
    /// call returns its flag: the flag set, the error written into the
    /// edge's slot, and the call's destination `dest` holding no value.
    fn raised(
        &mut self,
        dest: Option<Slot>,
        edge: Raise,
        error: &Held,
    ) -> Result<(), RuntimeError> {
        let caller = self.caller()?;
        if let Some(dest) = dest {
            caller.registers.uninit(dest);
        }
        caller.registers[edge.flag.range()].fill(0);
        caller.registers.write_at(edge.flag.offset, &[1]);
        if error.bytes.len() != edge.size {
            return Err(RuntimeError::Unsupported(format!(
                "vm: a {}-byte error raised into a {}-byte error slot",
                error.bytes.len(),
                edge.size
            )));
        }
        if !error.bytes.is_empty() {
            self.memory.write_held(edge.error, error)?;
        }
        Ok(())
    }

    /// The frame on top of the stack, a returning callee's caller.
    fn caller(&mut self) -> Result<&mut Frame, RuntimeError> {
        self.frames.last_mut().ok_or_else(|| {
            RuntimeError::Unsupported("vm: a returning frame with no caller".to_string())
        })
    }

    /// The error a `lit.error_return` out of `frame`, a frame of
    /// `function`, raises: the bytes its error slot holds.
    fn error_of(&self, frame: &Frame, function: &LoadedFunction) -> Result<Held, RuntimeError> {
        let slot = function.error.as_ref().ok_or_else(|| {
            RuntimeError::Unsupported(
                "vm: a raise out of a function with no error slot".to_string(),
            )
        })?;
        let address = access::address_in(&frame.registers, slot.address)?;
        self.memory.read_held(address, slot.size)
    }

    /// The report of `error`, raised out of a function of `function` and
    /// caught by no call: `unhandled error:` and its message, as the
    /// native runtime's `mjrt_unhandled_error` prints it.
    fn unhandled(&self, function: &LoadedFunction, error: &Held) -> RuntimeError {
        let message = match function.error.as_ref().map(|slot| &slot.report) {
            Some(Report::Message(offset)) => self.string_text(error, *offset as usize),
            Some(Report::Named(name)) => Ok(name.clone()),
            Some(Report::Unreported(what)) => Err(RuntimeError::Unsupported(format!(
                "vm: an unhandled error, {what}"
            ))),
            None => Err(RuntimeError::Unsupported(
                "vm: a raise out of a function with no error slot".to_string(),
            )),
        };
        message.map_or_else(|error| error, RuntimeError::Raised)
    }

    /// Log the lifecycle event `kind` of `error`, which a slot `trace`
    /// describes holds: its message, when the log is enabled and the
    /// error holds one.
    fn trace(&mut self, kind: &str, error: &Held, trace: load::Trace) {
        if self.lifecycle.is_none() {
            return;
        }
        if let Ok(message) = self.string_text(error, trace.message as usize)
            && let Some(log) = self.lifecycle.as_mut()
        {
            log.push(format!("{kind} {message}"));
        }
    }

    /// The bytes each named allocation of `frame`, a frame of `function`,
    /// holds, by name and type: the top-level bindings before they are
    /// frozen.
    fn capture(
        &self,
        frame: &Frame,
        function: &LoadedFunction,
    ) -> Vec<(String, mojito_types::types::Ty, Held)> {
        function
            .named
            .iter()
            .filter_map(|(site, name, ty)| {
                let size = function.frame_size(*site)?;
                self.memory
                    .read_held(frame.addresses[*site], size)
                    .ok()
                    .map(|held| (name.clone(), ty.clone(), held))
            })
            .collect()
    }

    /// The text of the `String` at `offset` in `value`, in any of the
    /// `MjString` forms: inline in its three words, or the `size` bytes
    /// its `data` addresses.
    fn string_text(&self, value: &Held, offset: usize) -> Result<String, RuntimeError> {
        let words = value
            .bytes
            .get(offset..offset + 24)
            .filter(|_| value.init[offset..offset + 24].iter().all(|held| *held))
            .ok_or_else(|| RuntimeError::TypeError(crate::runtime::UNINIT_READ.to_string()))?;
        let word = |at: usize| {
            i64::from_le_bytes(words[8 * at..8 * at + 8].try_into().unwrap_or_default())
        };
        let cap = word(2);
        let bytes = if cap & rt_abi::MJ_STRING_FLAG_IS_INLINE == 0 {
            let len = usize::try_from(word(1)).map_err(|_| {
                RuntimeError::TypeError("vm: a String of negative size".to_string())
            })?;
            self.memory.read_init(word(0) as u64, len)?
        } else {
            let len = (cap >> rt_abi::MJ_STRING_INLINE_LENGTH_START) & 0x1f;
            &words[..len as usize]
        };
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }

    /// What the call operand `operand` of a call in `frame` binds.
    fn bound(&self, operand: Operand, frame: &Frame) -> Result<Bound, RuntimeError> {
        Ok(match operand {
            Operand::Value(slot) => Bound::Bytes(frame.registers.held(slot)),
            Operand::Referent(slot, size, checked) => Bound::Bytes(self.referent(
                access::address_in(&frame.registers, slot)?,
                size,
                checked,
            )?),
            Operand::Address(slot) => Bound::Address(access::address_in(&frame.registers, slot)?),
            Operand::Out => Bound::Out,
        })
    }

    /// The `size` bytes at `address` a call binds to a by-value parameter
    /// ([`Operand::Referent`]): read as a checked load, which traps on an
    /// uninitialized scalar, when `checked`, unless a compile-time
    /// evaluation runs, which reads them as they are held.
    fn referent(&self, address: u64, size: usize, checked: bool) -> Result<Held, RuntimeError> {
        if checked && self.fuel.is_none() {
            Ok(Held::init(self.memory.read_init(address, size)?.to_vec()))
        } else {
            self.memory.read_held(address, size)
        }
    }

    /// Free the stack allocations of `frame`, which is exiting: its slots'
    /// and its closures' environment records.
    fn release(&mut self, frame: &Frame) -> Result<(), RuntimeError> {
        for record in &frame.records {
            self.memory.free(*record, AllocationKind::Stack)?;
        }
        self.memory.free(frame.storage, AllocationKind::Stack)
    }

    /// Run `op` when it is a constant, a function value, or an external
    /// call, each of which reaches the address space beyond the frame;
    /// `false` for any other op.
    fn constant(
        &mut self,
        op: &Op,
        frame: &mut Frame,
        loaded: &LoadedProgram,
    ) -> Result<bool, RuntimeError> {
        match op {
            Op::Attribute { dest, value } => {
                if self.fuel.is_none() {
                    return Err(RuntimeError::Unsupported(
                        "vm: an attribute of a type with no native layout, which only \
                         compile-time evaluation holds"
                            .to_string(),
                    ));
                }
                frame.attributes.insert(dest.0, (**value).clone());
            }
            Op::Materialize { dest, image } => {
                let held = self.realize(image, loaded)?;
                frame.registers.put_at(dest.offset, &held);
            }
            Op::ConstantAddress {
                dest,
                image,
                align,
                address,
            } => {
                if address.get() == 0 {
                    let held = self.realize(image, loaded)?;
                    address.set(self.memory.constant(&held, *align)?);
                }
                frame
                    .registers
                    .write_at(dest.offset, &address.get().to_le_bytes());
            }
            Op::MakeClosure {
                dest,
                function,
                captures,
            } => {
                let env = if captures.is_empty() {
                    0
                } else {
                    let record = self.memory.allocate(
                        AllocationKind::Stack,
                        8 * captures.len() as u64,
                        8,
                    )?;
                    frame.records.push(record);
                    for (at, capture) in captures.iter().enumerate() {
                        let address = access::address_in(&frame.registers, *capture)?;
                        self.memory
                            .write(record + 8 * at as u64, &address.to_le_bytes())?;
                    }
                    record
                };
                let invoke = self.code_address(*function);
                frame.registers.write_at(dest.offset, &invoke.to_le_bytes());
                frame
                    .registers
                    .write_at(dest.offset + 8, &env.to_le_bytes());
            }
            Op::External { callee, args, dest } => {
                let args: Vec<Vec<u8>> = args
                    .iter()
                    .map(|slot| frame.registers[slot.range()].to_vec())
                    .collect();
                let result = self.external(*callee, &args)?.to_le_bytes();
                if let Some(dest) = dest {
                    let len = dest.size.min(result.len());
                    frame.registers.write_at(dest.offset, &result[..len]);
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The function `call.indirect` through the callable in `callee`
    /// calls, and what binds each of its parameter slots: its `out self`
    /// when it is an initializer, the address each environment entry
    /// holds, then each operand, as the callee binds it.
    fn indirect(
        &self,
        loaded: &LoadedProgram,
        frame: &Frame,
        callee: Slot,
        operands: &[IndirectOperand],
    ) -> Result<(usize, Vec<Bound>), RuntimeError> {
        if !frame.registers.holds(callee) {
            return Err(RuntimeError::TypeError(
                crate::runtime::UNINIT_READ.to_string(),
            ));
        }
        let word = |at: usize| {
            access::address_in(
                &frame.registers,
                Slot {
                    offset: callee.offset + at,
                    size: 8,
                },
            )
        };
        let (invoke, env) = (word(0)?, word(8)?);
        let index = self.function_at(invoke).ok_or_else(|| {
            RuntimeError::NotCallable("a function value addressing no function".to_string())
        })?;
        let bindings = loaded.bindings(index);
        let out = usize::from(bindings.last() == Some(&Binding::Out));
        let captured = bindings
            .len()
            .checked_sub(out + operands.len())
            .ok_or_else(|| RuntimeError::ArityMismatch {
                name: format!("function value of code {index}"),
                expected: bindings.len() - out,
                got: operands.len(),
            })?;
        let mut args = Vec::with_capacity(bindings.len());
        for (at, binding) in bindings[..captured].iter().enumerate() {
            let address = u64::from_le_bytes(
                self.memory
                    .read_init(env + 8 * at as u64, 8)?
                    .try_into()
                    .unwrap_or_default(),
            );
            args.push(match binding {
                Binding::Address => Bound::Address(address),
                _ => Bound::Bytes(Held::init(address.to_le_bytes().to_vec())),
            });
        }
        let entries = &loaded.entries[index];
        let params = &loaded.functions[index].params;
        for (at, (operand, &binding)) in operands
            .iter()
            .zip(&bindings[captured..])
            .enumerate()
            .map(|(at, bound)| (captured + at, bound))
        {
            let size = params
                .get(at)
                .and_then(|param| param.register)
                .map(|slot| slot.size);
            let entry = entries.get(at).and_then(Option::as_ref);
            args.push(
                match operand_form(binding, entry, operand.ty.as_ref(), operand.slot.size, size) {
                    OperandForm::Address => {
                        Bound::Address(access::address_in(&frame.registers, operand.slot)?)
                    }
                    OperandForm::Referent { checked } => Bound::Bytes(self.referent(
                        access::address_in(&frame.registers, operand.slot)?,
                        size.unwrap_or(0),
                        checked,
                    )?),
                    OperandForm::Value => Bound::Bytes(frame.registers.held(operand.slot)),
                },
            );
        }
        if out == 1 {
            args.push(Bound::Out);
        }
        Ok((index, args))
    }

    /// The bytes of `image` with each relocation's address written in:
    /// interned text, a function's code, or fresh memory written from a
    /// nested image.
    fn realize(&mut self, image: &Image, loaded: &LoadedProgram) -> Result<Held, RuntimeError> {
        let mut held = Held {
            bytes: image.bytes.clone(),
            init: image.init.clone(),
        };
        for relocation in &image.relocations {
            let base = match &relocation.target {
                Target::Text(text) => self.intern(text)?,
                Target::Function(name) => {
                    let index = loaded
                        .index_of(name)
                        .ok_or_else(|| RuntimeError::NotCallable(name.clone()))?;
                    self.code_address(index)
                }
                Target::Memory { image, align } => {
                    self.fresh(image, *align, AllocationKind::Heap, loaded)?
                }
                Target::Comptime { image, align } => {
                    self.fresh(image, *align, AllocationKind::Comptime, loaded)?
                }
            };
            let address = access::advance(base, relocation.addend);
            let at = relocation.offset as usize;
            held.bytes[at..at + 8].copy_from_slice(&address.to_le_bytes());
        }
        Ok(held)
    }

    /// A fresh allocation of `kind` holding `image`.
    fn fresh(
        &mut self,
        image: &Image,
        align: u64,
        kind: AllocationKind,
        loaded: &LoadedProgram,
    ) -> Result<u64, RuntimeError> {
        let held = self.realize(image, loaded)?;
        let address = self.memory.allocate(kind, held.bytes.len() as u64, align)?;
        if !held.bytes.is_empty() {
            self.memory.write_held(address, &held)?;
        }
        Ok(address)
    }

    /// The address of `text`'s read-only constant allocation, which holds
    /// it and a trailing NUL, interned on first use.
    fn intern(&mut self, text: &[u8]) -> Result<u64, RuntimeError> {
        if let Some(address) = self.texts.get(text) {
            return Ok(*address);
        }
        let mut bytes = text.to_vec();
        bytes.push(0);
        let address = self.memory.constant(&Held::init(bytes), 1)?;
        self.texts.insert(text.to_vec(), address);
        Ok(address)
    }

    /// The address of function `index`'s code.
    const fn code_address(&self, index: usize) -> u64 {
        self.code + ((index as u64) << 32)
    }

    /// The function whose code `address` is.
    fn function_at(&self, address: u64) -> Option<usize> {
        if memory::offset_of(address) != 0 || self.code == 0 {
            return None;
        }
        let index = usize::try_from((address >> 32).checked_sub(self.code >> 32)?).ok()?;
        (index < self.functions).then_some(index)
    }
}

/// The deepest call stack the VM runs: a call past it traps as a native
/// stack overflow does, rather than growing the heap the frames live in
/// without bound.
const MAX_CALL_DEPTH: usize = 100_000;

/// What a call binds a parameter slot to: an operand's bytes, the storage
/// an address operand designates, or fresh `out self` storage.
enum Bound {
    Bytes(Held),
    Address(u64),
    Out,
}

/// One activation: its register block, the address of each
/// `pop.stack_allocation`'s storage and then each parameter's (0 where it
/// has none), its stack allocation, an initializer's
/// `out self` storage and size, its closures' environment records, where
/// it executes next, and where its result goes in its caller.
struct Frame {
    function: usize,
    registers: Block,
    addresses: Vec<u64>,
    storage: u64,
    out: Option<(u64, usize)>,
    /// The environment records of the closures the frame made.
    records: Vec<u64>,
    cursor: RegionCursor,
    continuation: Option<Continuation>,
    /// The attribute each register of a type with no native layout holds.
    attributes: HashMap<u32, CtValue>,
}

impl Frame {
    /// The raise edge `edge` of a call this frame makes, its error slot
    /// at the address its register holds.
    fn raise_edge(&self, edge: Edge) -> Result<Raise, RuntimeError> {
        Ok(Raise {
            flag: edge.flag,
            error: access::address_in(&self.registers, edge.error)?,
            size: edge.size,
            catch: edge.catch,
        })
    }
}

/// Where a callee's result goes in its caller: its call's destination,
/// and the raise edge a raising call takes.
struct Continuation {
    dest: Option<Slot>,
    raises: Option<Raise>,
    /// The call's result register when it holds an attribute.
    attribute: Option<Reg>,
}

/// A call's raise edge in its caller's frame: the `Bool` register a raise
/// sets, and the address and size of the error slot it writes.
#[derive(Clone, Copy)]
struct Raise {
    flag: Slot,
    error: u64,
    size: usize,
    catch: Option<load::Trace>,
}

/// How a frame ended: a return of its result's bytes or of the attribute
/// it holds, or a raise of its error's.
enum Outcome {
    Returned(Held),
    Attribute(CtValue),
    Raised(Held),
}

/// A frame's register block as the region cursor sees it: the bytes each
/// register holds, with their init mask.
struct Registers<'f> {
    block: &'f mut Block,
    attributes: &'f mut HashMap<u32, CtValue>,
    slots: &'f [Option<Slot>],
}

impl<'f> Registers<'f> {
    /// The register block `block` and attribute table `attributes` of a
    /// frame of `function`.
    fn of(
        block: &'f mut Block,
        attributes: &'f mut HashMap<u32, CtValue>,
        function: &'f LoadedFunction,
    ) -> Self {
        Self {
            block,
            attributes,
            slots: &function.registers,
        }
    }
}

/// What a region transfer carries of one register: its bytes, or the
/// attribute it holds.
enum Carried {
    Bytes(Held),
    Attribute(Option<CtValue>),
}

impl RegisterFile for Registers<'_> {
    type Value = Carried;

    fn get(&self, reg: Reg) -> Carried {
        match self.slots[reg.0 as usize] {
            Some(slot) => Carried::Bytes(self.block.held(slot)),
            None => Carried::Attribute(self.attributes.get(&reg.0).cloned()),
        }
    }

    fn set(&mut self, reg: Reg, value: Carried) {
        match (self.slots[reg.0 as usize], value) {
            (Some(slot), Carried::Bytes(value)) => self.block.put_at(slot.offset, &value),
            (None, Carried::Attribute(Some(value))) => {
                self.attributes.insert(reg.0, value);
            }
            _ => {}
        }
    }

    fn holds_true(&self, reg: Reg) -> Result<bool, RuntimeError> {
        match self.slots[reg.0 as usize] {
            Some(slot) if !self.block.holds(slot) => Err(RuntimeError::TypeError(
                crate::runtime::UNINIT_READ.to_string(),
            )),
            slot => Ok(slot.is_some_and(|slot| self.block[slot.offset] & 1 == 1)),
        }
    }
}

/// Run the straight-line op `op` over the register block `registers`.
fn execute(op: &Op, registers: &mut Block) -> Result<(), RuntimeError> {
    match op {
        Op::Nothing => {}
        Op::Region(_) | Op::Call { .. } => {
            return Err(RuntimeError::Unsupported(
                "vm: a region op or call reached the straight-line path".to_string(),
            ));
        }
        Op::Unsupported(what) => return Err(RuntimeError::Unsupported(what.clone())),
        Op::Uninit { dest } => registers.uninit(*dest),
        Op::Const { dest, bytes } => registers[dest.range()].copy_from_slice(bytes),
        Op::Assemble { dest, parts } => {
            registers.uninit(*dest);
            for Part { offset, source } in parts {
                match source {
                    Source::Register(src) => registers.copy_to(*src, dest.offset + offset),
                    Source::Bytes(bytes) => registers.write_at(dest.offset + offset, bytes),
                }
            }
        }
        Op::Replace {
            src,
            value,
            offset,
            dest,
        } => {
            registers.copy_to(*src, dest.offset);
            registers.copy_to(*value, dest.offset + offset);
        }
        Op::Extract { src, dest } => copy(registers, *src, *dest)?,
        Op::VariantGet {
            variant,
            tag,
            payload,
            dest,
            names,
        } => {
            let held = tag_of(registers, *variant)?;
            if held != *tag {
                let name = |tag: u32| names.get(tag as usize).map_or("<invalid>", String::as_str);
                return Err(RuntimeError::TypeError(format!(
                    "Variant holds '{}', not '{}'",
                    name(held),
                    name(*tag)
                )));
            }
            copy(registers, *payload, *dest)?;
        }
        Op::VariantIs { variant, tag, dest } => {
            let holds = tag_of(registers, *variant)? == *tag;
            registers[dest.range()].fill(0);
            registers[dest.offset..dest.offset + 1].fill(u8::from(holds));
        }
        Op::VariantTag { variant, dest } => {
            let tag = i64::from(tag_of(registers, *variant)?);
            registers[dest.range()].copy_from_slice(&tag.to_le_bytes());
        }
        Op::Copy { src, dest } => copy(registers, *src, *dest)?,
        Op::Select {
            condition,
            on_true,
            on_false,
            dest,
        } => {
            let source = if registers[condition.offset] & 1 == 1 {
                on_true
            } else {
                on_false
            };
            copy(registers, *source, *dest)?;
        }
        Op::Binary {
            op,
            a,
            b,
            dest,
            flag,
        } => {
            let undefined = || {
                RuntimeError::TypeError(format!(
                    "operator {op:?} is not defined for {} lanes",
                    a.shape.dtype.name()
                ))
            };
            let width = a.shape.width.max(b.shape.width);
            let lanes = (0..width)
                .map(|index| {
                    mojito_types::mlir::binary_lane(
                        *op,
                        a.shape.dtype,
                        lane_at(registers, *a, index),
                        lane_at(registers, *b, index),
                    )
                    .map_err(|fault| lane_fault(fault, &undefined))
                })
                .collect::<Result<Vec<_>, _>>()?;
            write_lanes(registers, *dest, &lanes);
            clear_flag(registers, *flag);
        }
        Op::Unary { op, a, dest, flag } => {
            let undefined = || {
                RuntimeError::TypeError(format!(
                    "unary '{op:?}' is not defined for {} lanes",
                    a.shape.dtype.name()
                ))
            };
            let lanes = (0..a.shape.width)
                .map(|index| {
                    mojito_types::mlir::unary_lane(
                        *op,
                        a.shape.dtype,
                        lane_at(registers, *a, index),
                    )
                    .map_err(|fault| lane_fault(fault, &undefined))
                })
                .collect::<Result<Vec<_>, _>>()?;
            write_lanes(registers, *dest, &lanes);
            clear_flag(registers, *flag);
        }
        Op::Pop { op, operands, dest } => {
            let lanes = pop_lanes(*op, operands, registers)?;
            write_lanes(registers, *dest, &lanes);
        }
        op => {
            return vector::execute(op, registers).unwrap_or_else(|| {
                Err(RuntimeError::Unsupported(
                    "vm: a memory op reached the register path".to_string(),
                ))
            });
        }
    }
    Ok(())
}

/// The lanes of the `pop` op `op` over `operands`, each lane by its
/// dtype's evaluator.
fn pop_lanes(
    op: mojito_types::mlir::PopOp,
    operands: &[LaneSlot],
    registers: &Block,
) -> Result<Vec<Lane>, RuntimeError> {
    let mismatch = || {
        RuntimeError::TypeError(format!(
            "'pop.{}' takes operands of one SIMD type",
            op.mnemonic()
        ))
    };
    let first = operands.first().ok_or_else(mismatch)?;
    let dtype = first.shape.dtype;
    let width = operands
        .iter()
        .map(|operand| operand.shape.width)
        .max()
        .unwrap_or(1);
    (0..width)
        .map(|index| {
            let lanes: Vec<Lane> = operands
                .iter()
                .map(|operand| lane_at(registers, *operand, index))
                .collect();
            if dtype.is_float() {
                let lanes = lanes
                    .iter()
                    .map(|lane| match lane {
                        Lane::Float(value) => Some(*value),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(mismatch)?;
                mojito_types::mlir::pop_float_lane(op, dtype, &lanes)
                    .map(Lane::Float)
                    .ok_or_else(mismatch)
            } else if dtype == mojito_ast::ast::Dtype::Bool {
                match lanes.as_slice() {
                    [Lane::Bool(a), Lane::Bool(b)] => mojito_types::mlir::pop_bool_lane(op, *a, *b)
                        .map(Lane::Bool)
                        .ok_or_else(mismatch),
                    _ => Err(mismatch()),
                }
            } else {
                let lanes = lanes
                    .iter()
                    .map(|lane| match lane {
                        Lane::Int(value) => Some(*value),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(mismatch)?;
                let lane =
                    mojito_types::mlir::pop_int_lane(op, dtype, &lanes).ok_or_else(|| {
                        if matches!(
                            op,
                            mojito_types::mlir::PopOp::Div | mojito_types::mlir::PopOp::Rem
                        ) {
                            RuntimeError::TypeError(
                                "integer division or modulo by zero".to_string(),
                            )
                        } else {
                            mismatch()
                        }
                    })?;
                Ok(if op.is_compare() {
                    Lane::Bool(lane != 0)
                } else {
                    Lane::Int(lane)
                })
            }
        })
        .collect()
}

/// Copy register `src`'s bytes and init mask into `dest`, which has its
/// layout.
fn copy(registers: &mut Block, src: Slot, dest: Slot) -> Result<(), RuntimeError> {
    if src.size != dest.size {
        return Err(RuntimeError::Unsupported(format!(
            "vm: a copy of {} bytes into a {}-byte register",
            src.size, dest.size
        )));
    }
    registers.copy_to(src, dest.offset);
    Ok(())
}

/// Whether `op` computes over a register holding no value in some byte,
/// in which case its results now hold none and it must not run, as LLVM's
/// poison propagates through an operation instead of trapping: optimized
/// MIR computes speculatively (an `Optional`'s payload selected before the
/// loop tests it, a raising call's result added to before the raise is
/// tested). A use whose undefined operand is undefined behavior natively
/// traps instead: an integer division by an undefined divisor, an access
/// through an undefined address, and an undefined operand of a heap or
/// host call. An op that only moves a value (a copy, an extraction, an
/// assembly, a store, a call's operand) carries its init mask.
fn poisoned(op: &Op, registers: &mut Block) -> Result<bool, RuntimeError> {
    let held = |slot: Slot| registers.holds(slot);
    let lanes = |slots: &[LaneSlot]| slots.iter().all(|lane| held(lane.lanes()));
    let trap = || {
        Err(RuntimeError::TypeError(
            crate::runtime::UNINIT_READ.to_string(),
        ))
    };
    let dests: Vec<Slot> = match op {
        Op::Binary {
            op: binary,
            a,
            b,
            dest,
            ..
        } => {
            if lanes(&[*a, *b]) {
                return Ok(false);
            }
            let integer = !a.shape.dtype.is_float();
            if integer
                && matches!(binary, InfixOp::Div | InfixOp::FloorDiv | InfixOp::Mod)
                && !held(b.lanes())
            {
                return trap();
            }
            vec![dest.slot]
        }
        Op::Pop {
            op: pop,
            operands,
            dest,
        } => {
            if lanes(operands) {
                return Ok(false);
            }
            if matches!(
                pop,
                mojito_types::mlir::PopOp::Div | mojito_types::mlir::PopOp::Rem
            ) && operands
                .get(1)
                .is_some_and(|divisor| !held(divisor.lanes()))
            {
                return trap();
            }
            vec![dest.slot]
        }
        Op::Unary { a, dest, .. } | Op::Cast { a, dest } if !held(a.lanes()) => vec![dest.slot],
        Op::Select {
            condition, dest, ..
        } if !held(*condition) => vec![*dest],
        Op::LaneSelect { mask, dest, .. } if !held(mask.lanes()) => vec![dest.slot],
        Op::LaneExtract { index, dest, .. } | Op::LaneInsert { index, dest, .. }
            if !held(*index) =>
        {
            vec![dest.slot]
        }
        Op::Reduce { value, dest, .. } if !held(value.lanes()) => vec![dest.slot],
        Op::Intrinsic {
            operands, results, ..
        } if !lanes(operands) => results.iter().map(|result| result.slot).collect(),
        Op::Offset {
            pointer,
            delta,
            dest,
            ..
        } if !held(*pointer) || !held(*delta) => vec![*dest],
        Op::Load { pointer, .. } | Op::Store { pointer, .. } if !held(*pointer) => {
            return trap();
        }
        Op::Alloc { size, align, .. } if !lanes(&[*size, *align]) => return trap(),
        Op::Free { pointer } if !held(*pointer) => return trap(),
        Op::Atomic {
            reference: Some(reference),
            ..
        } if !held(*reference) => return trap(),
        Op::External { args, .. } if !args.iter().all(|arg| held(*arg)) => return trap(),
        _ => return Ok(false),
    };
    for dest in dests {
        registers.uninit(dest);
    }
    let flag = match op {
        Op::Binary { flag, .. } | Op::Unary { flag, .. } => *flag,
        _ => None,
    };
    clear_flag(registers, flag);
    Ok(true)
}

/// The alternative the `Variant` register `variant` holds: its `u32` tag,
/// a typed read.
fn tag_of(registers: &Block, variant: Slot) -> Result<u32, RuntimeError> {
    let tag = Slot {
        offset: variant.offset,
        size: 4,
    };
    if variant.size < 4 || !registers.holds(tag) {
        return Err(RuntimeError::TypeError(
            crate::runtime::UNINIT_READ.to_string(),
        ));
    }
    Ok(u32::from_le_bytes(
        registers[tag.range()].try_into().unwrap_or_default(),
    ))
}

/// Clear a completed op's error flag, a `Bool` register.
fn clear_flag(registers: &mut Block, flag: Option<Slot>) {
    if let Some(flag) = flag {
        registers[flag.range()].fill(0);
    }
}

/// The trap of a lane evaluator's fault.
fn lane_fault(fault: LaneFault, undefined: &impl Fn() -> RuntimeError) -> RuntimeError {
    match fault {
        LaneFault::ZeroDivisor => {
            RuntimeError::TypeError("integer division or modulo by zero".to_string())
        }
        LaneFault::Undefined => undefined(),
    }
}
