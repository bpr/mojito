//! Compile-time evaluation on the VM: upstream's
//! `IREvaluator::evaluateApplyLike`, which runs a concrete function on its
//! interpreter and writes the result back as an attribute
//! (`docs/vm-memory-plan.md`, F7).
//!
//! An application's arguments cross in through the one materializer, each
//! image written into the parameter slot its convention binds (a `ref`
//! argument's `#lit.store_to_mem` referent into fresh compile-time
//! memory), and the result crosses out frozen from its typed bytes, a
//! pointer walking the allocation it addresses. The evaluation burns the
//! compilation's fuel per frame, op, and block transfer, and the ops whose
//! meaning depends on running under the interpreter (`atomic`, the LLVM
//! intrinsics LLVM cannot fold, a float-to-integer cast that leaves the
//! target's range, `is_run_in_comptime_interpreter`) take it.

use super::load::{Binding, LoadedProgram, Op};
use super::memory::{AllocationKind, Held};
use super::registers::Block;
use super::{Bound, VmBackend, lane_at};
use crate::backend::ConcreteProgram;
use crate::runtime::RuntimeError;
use mojito_ast::ast::Dtype;
use mojito_dialect::kgen::param::value::{PayloadValue, export_value, import_value};
use mojito_dialect::layout::{LayoutCx, StructFieldIndex, TyLayoutCx};
use mojito_dialect::pliron::context::Context;
use mojito_dialect::pliron::printable::Printable;
use mojito_dialect::types::ExportContext;
use mojito_types::ct::{CtLane, CtValue, FuncSymbolRef};
use mojito_types::mlir::Lane;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyKind};
use std::cell::Cell;
use std::collections::HashSet;

/// A compile-time fragment's functions as the engine loaded them, and the
/// address of its first function's code in the engine's address space:
/// function `i`'s code is the allocation `i` ids past it.
pub struct LoadedFragment {
    program: LoadedProgram,
    /// Every struct's field types, which the fragment lays values out by.
    structs: StructFieldIndex,
    code: Cell<u64>,
}

impl LoadedFragment {
    /// The fragment `program` is, laying values out by `structs`.
    pub(super) const fn new(program: LoadedProgram, structs: StructFieldIndex) -> Self {
        Self {
            program,
            structs,
            code: Cell::new(0),
        }
    }
}

impl VmBackend {
    /// Evaluate the compile-time application of `name` in `program` to
    /// `args` under `fuel`: the result frozen at the function's result
    /// type, and the fuel left. The engine's own values are still
    /// [`CtValue`]s, which each argument and the result cross to here (R3562).
    pub fn evaluate_application(
        &mut self,
        ctx: &Context,
        program: &ConcreteProgram,
        name: &str,
        args: &[PayloadValue],
        fuel: usize,
    ) -> Result<(PayloadValue, usize), RuntimeError> {
        let unread = |error: mojito_dialect::pliron::result::Error| {
            RuntimeError::Unsupported(format!("vm: `{name}`: {}", error.disp(ctx)))
        };
        let exports = ExportContext::default();
        let args = args
            .iter()
            .map(|arg| export_value(ctx, &exports, arg))
            .collect::<Result<Vec<_>, _>>()
            .map_err(unread)?;
        let (value, remaining) = self.evaluate(ctx, program, name, (&args, fuel))?;
        let value = import_value(ctx, &value).map_err(unread)?;
        Ok((value, remaining))
    }

    /// [`Self::evaluate_application`] over the engine's own values.
    fn evaluate(
        &mut self,
        ctx: &Context,
        program: &ConcreteProgram,
        name: &str,
        (args, fuel): (&[CtValue], usize),
    ) -> Result<(CtValue, usize), RuntimeError> {
        let target = self.native_target()?;
        let fragment = program.loaded();
        let cx = LayoutCx {
            target: &target,
            structs: &fragment.structs,
        }
        .over_ty(ctx);
        let loaded = &fragment.program;
        if fragment.code.get() == 0 {
            fragment.code.set(self.load_code(loaded.functions.len())?);
        }
        self.code = fragment.code.get();
        self.functions = loaded.functions.len();
        let index = loaded
            .index_of(name)
            .ok_or_else(|| RuntimeError::UndefinedVariable(name.to_string()))?;
        let entries = &loaded.entries[index];
        let signature = loaded.declarations.signature(name);
        let bindings = loaded.bindings(index);
        let out = usize::from(bindings.last() == Some(&Binding::Out));
        if args.len() + out != bindings.len() {
            return Err(RuntimeError::ArityMismatch {
                name: name.to_string(),
                expected: bindings.len() - out,
                got: args.len(),
            });
        }
        let mut bound = Vec::with_capacity(bindings.len());
        for (slot, arg) in args.iter().enumerate() {
            let entry = |slot: usize| {
                entries
                    .get(slot)
                    .cloned()
                    .flatten()
                    .map(|ty| mojito_checked::declarations::entry_parameter_ty(&ty).clone())
            };
            let ty = signature.param_ty_with(slot, entry).ok_or_else(|| {
                RuntimeError::Unsupported(format!("vm: the untyped parameter {slot} of `{name}`"))
            })?;
            // A `ref` parameter takes the reference the application spells
            // (`mojito.store_to_mem`), never a value.
            if signature.is_ref(slot) && !matches!(arg, CtValue::StoreToMem(_)) {
                return Err(RuntimeError::Unsupported(format!(
                    "compile-time application of '{name}' passes a value to its reference \
                     parameter {slot}"
                )));
            }
            bound.push(self.thaw(cx, loaded, arg, &ty, bindings[slot])?);
        }
        if out == 1 {
            bound.push(Bound::Out);
        }
        self.fuel = Some(fuel);
        self.attribute = None;
        let result = self.call(loaded, index, &bound);
        let remaining = self.fuel.take().unwrap_or(0);
        let result = result?;
        if let Some(value) = self.attribute.take() {
            return Ok((value, remaining));
        }
        // A result passed in memory is the storage the call binds.
        let ty = if out == 1 {
            signature
                .declaration()
                .map(|declaration| declaration.ret_ty.clone())
        } else {
            signature.declaration().map(|_| signature.ret_ty())
        }
        .ok_or_else(|| RuntimeError::Unsupported(format!("vm: the untyped result of `{name}`")))?;
        let mut freezer = Freezer {
            engine: self,
            cx,
            loaded,
            active: HashSet::new(),
        };
        // A `ref` result is the address of its referent.
        let value = if signature.returns_reference() {
            freezer.referent(word(held(&result.bytes, &result.init)?), &ty)?
        } else {
            freezer.freeze(&result.bytes, &result.init, &ty)?
        };
        Ok((value, remaining))
    }
}

impl VmBackend {
    /// Freeze the named allocations of `__toplevel__` the run captured as
    /// it returned, by name: every one holding a value of a type the
    /// freezer reads, but synthetic `$…` temporaries.
    pub(super) fn freeze_bindings(
        &mut self,
        cx: TyLayoutCx<'_>,
        loaded: &LoadedProgram,
    ) -> Vec<(String, CtValue)> {
        let captured = std::mem::take(&mut self.captured);
        let mut freezer = Freezer {
            engine: self,
            cx,
            loaded,
            active: HashSet::new(),
        };
        captured
            .into_iter()
            .filter_map(|(name, ty, held)| {
                if name.starts_with('$')
                    || (!held.init.is_empty() && !held.init.iter().any(|init| *init))
                {
                    return None;
                }
                let value = freezer.freeze(&held.bytes, &held.init, &ty).ok()?;
                Some((name, value))
            })
            .collect()
    }

    /// Record the type the allocation `op` made holds, when `op` is an
    /// `mjrt_alloc` or a `mojito.store_to_mem`, whose result `registers`
    /// holds.
    pub(super) fn record_held(&mut self, op: &Op, registers: &Block) -> Result<(), RuntimeError> {
        let (dest, held) = match op {
            Op::Alloc {
                dest,
                element: Some(element),
                ..
            } => (*dest, element),
            Op::StoreToMem {
                dest,
                held: Some(held),
                ..
            } => (*dest, held),
            _ => return Ok(()),
        };
        let address = super::access::address_in(registers, dest)?;
        if address >> 32 != 0 {
            self.held.insert(address >> 32, held.clone());
        }
        Ok(())
    }

    /// Spend one step of the compile-time evaluation's fuel, when one runs.
    pub(super) fn burn(&mut self) -> Result<(), RuntimeError> {
        if let Some(fuel) = &mut self.fuel {
            *fuel = fuel.checked_sub(1).ok_or_else(|| {
                RuntimeError::Unsupported(
                    "compile-time execution exceeded the VM CTFE fuel quota".to_string(),
                )
            })?;
        }
        Ok(())
    }

    /// Run `op` when its meaning depends on whether a compile-time
    /// evaluation runs it: `is_run_in_comptime_interpreter`, and the ops
    /// the interpreter refuses, which run as any other op at run time.
    /// `false` for any other op, and for a refused op at run time.
    pub(super) fn gated(&self, op: &Op, registers: &mut Block) -> Result<bool, RuntimeError> {
        let evaluating = self.fuel.is_some();
        match op {
            Op::InComptimeInterpreter { dest } => {
                registers[dest.range()].fill(0);
                registers.write_at(dest.offset, &[u8::from(evaluating)]);
                return Ok(true);
            }
            _ if !evaluating => {}
            Op::Atomic { op, .. } => {
                return Err(RuntimeError::Unsupported(format!(
                    "the comptime interpreter does not run '{}'",
                    op.name()
                )));
            }
            Op::Intrinsic { intrinsic, .. } => {
                if let Some(reason) = intrinsic.compile_time_error() {
                    return Err(RuntimeError::Unsupported(reason));
                }
            }
            Op::Cast { a, dest } if a.shape.dtype.is_float() && dest.shape.dtype.is_integral() => {
                float_to_int(
                    dest.shape.dtype,
                    (0..a.shape.width).map(|index| lane_at(registers, *a, index)),
                )?;
            }
            _ => {}
        }
        Ok(false)
    }

    /// The target the engine lays memory out for.
    pub(super) fn native_target(
        &self,
    ) -> Result<mojito_native_core::target::NativeTarget, RuntimeError> {
        self.target.clone().ok_or_else(|| {
            RuntimeError::Unsupported(
                "vm: the engine lays memory out for a native target, which this \
                 compilation has none of"
                    .to_string(),
            )
        })
    }

    /// One `Code` allocation per function of a program of `functions`,
    /// at consecutive ids, and the first one's address.
    pub(super) fn load_code(&mut self, functions: usize) -> Result<u64, RuntimeError> {
        let mut first = 0;
        for index in 0..functions {
            let code = self.memory.allocate(AllocationKind::Code, 0, 1)?;
            if index == 0 {
                first = code;
            }
        }
        Ok(first)
    }

    /// What the parameter slot of `ty`, bound by `binding`, binds to the
    /// compile-time argument `arg`: its image for a by-value slot, and for
    /// a by-address one the address of fresh compile-time memory holding
    /// it, or holding a `ref` argument's `#lit.store_to_mem` referent.
    fn thaw(
        &mut self,
        cx: TyLayoutCx<'_>,
        loaded: &LoadedProgram,
        arg: &CtValue,
        ty: &Ty,
        binding: Binding,
    ) -> Result<Bound, RuntimeError> {
        let image = |value: &CtValue, ty: &Ty| {
            cx.materialize(value, ty)
                .map_err(|error| RuntimeError::Unsupported(format!("vm: {error}")))
        };
        let (value, ty) = match (binding, arg) {
            (Binding::Value, arg) => {
                return Ok(Bound::Bytes(self.realize(&image(arg, ty)?, loaded)?));
            }
            (Binding::Address, CtValue::StoreToMem(referent)) => match ty.kind() {
                TyKind::Ref(reference) => (&**referent, &reference.referent),
                _ => (&**referent, ty),
            },
            (Binding::Address, arg) => (arg, ty),
            (Binding::Out, _) => {
                return Err(RuntimeError::Unsupported(
                    "vm: an argument bound to a `byref_result`".to_string(),
                ));
            }
        };
        let align = layout_align(cx, ty)?;
        let address = self.fresh(&image(value, ty)?, align, AllocationKind::Comptime, loaded)?;
        self.held.insert(address >> 32, ty.clone());
        Ok(Bound::Address(address))
    }
}

/// The freezing of one compile-time result: its typed bytes read back into
/// the compile-time value they hold, each pointer's allocation walked.
struct Freezer<'f> {
    engine: &'f VmBackend,
    cx: TyLayoutCx<'f>,
    loaded: &'f LoadedProgram,
    /// The allocations a pointer being frozen walks, which a cycle meets
    /// again.
    active: HashSet<u64>,
}

impl Freezer<'_> {
    /// The value of `ty` that `bytes` hold where `init` says they do.
    fn freeze(&mut self, bytes: &[u8], init: &[bool], ty: &Ty) -> Result<CtValue, RuntimeError> {
        // A literal is the empty struct whose number or text its type
        // carries.
        if ty.is_numeric_literal() || ty.is_string_literal() {
            return crate::crossing::literal_vm_to_ct(ty)
                .ok_or_else(|| crate::runtime::literal_type_error(Some(ty)));
        }
        let kind = ty.kind();
        if matches!(kind, TyKind::None) {
            return Ok(CtValue::None);
        }
        if kind.is_bool() {
            return Ok(CtValue::Bool(held(bytes, init)?[0] & 1 == 1));
        }
        if let TyKind::Ref(reference) = kind {
            let address = word(held(bytes, init)?);
            return self.referent(address, &reference.referent);
        }
        if let Some((element, _)) = kind.address_parts() {
            return self.pointer(word(held(bytes, init)?), element);
        }
        if let TyKind::Struct(name, _) = kind
            && mojito_types::types::is_stdlib_string_struct(name)
        {
            held(bytes, init)?;
            let value = Held {
                bytes: bytes.to_vec(),
                init: init.to_vec(),
            };
            return self.engine.string_text(&value, 0).map(CtValue::Str);
        }
        // A `bool` vector holds its lanes packed in its first bytes, one bit
        // each; the rest of its layout holds nothing.
        if let Some((dtype, width)) = self.cx.lane_shape(ty) {
            let used = if dtype == Dtype::Bool {
                width.div_ceil(8).min(bytes.len())
            } else {
                bytes.len()
            };
            return Ok(lanes(
                held(&bytes[..used], &init[..used])?,
                ty,
                dtype,
                width,
            ));
        }
        match kind {
            TyKind::KgenDtype => {
                let code = held(bytes, init)?[0];
                Dtype::from_code(code).map(CtValue::Dtype).ok_or_else(|| {
                    RuntimeError::TypeError(format!("vm: no dtype has the code {code}"))
                })
            }
            TyKind::KgenString => {
                let bytes = held(bytes, init)?;
                let (data, len) = (word(&bytes[..8]), word(&bytes[8..16]));
                let len = usize::try_from(len).map_err(|_| {
                    RuntimeError::TypeError("vm: a string of negative size".to_string())
                })?;
                let text = if len == 0 {
                    &[][..]
                } else {
                    self.engine.memory.read_init(data, len)?
                };
                Ok(CtValue::KgenString(
                    String::from_utf8_lossy(text).into_owned(),
                ))
            }
            TyKind::Func(_) | TyKind::GenericFunc(_) => {
                let bytes = held(bytes, init)?;
                let (invoke, env) = (word(&bytes[..8]), word(&bytes[8..16]));
                if env != 0 {
                    return Err(RuntimeError::Unsupported(
                        "VM CTFE returned unsupported runtime value <closure>".to_string(),
                    ));
                }
                let index = self.engine.function_at(invoke).ok_or_else(|| {
                    RuntimeError::NotCallable("a function value addressing no function".to_string())
                })?;
                let name = &self.loaded.functions[index].name;
                Ok(CtValue::FuncSymbol(FuncSymbolRef::bare(name.clone())))
            }
            TyKind::Variant(alternatives) => {
                let layout = self.cx.variant_layout(alternatives).map_err(unsupported)?;
                let tag = u32::from_le_bytes(
                    held(&bytes[..4], &init[..4])?
                        .try_into()
                        .unwrap_or_default(),
                ) as usize;
                let alternative = alternatives.get(tag).ok_or_else(|| {
                    RuntimeError::TypeError(format!("vm: a Variant of no alternative {tag}"))
                })?;
                let payload = if alternative.kind().is_none_type() {
                    None
                } else {
                    let size = self.size(alternative)?;
                    let at = layout.payload_offset as usize;
                    Some(Box::new(self.freeze(
                        &bytes[at..at + size],
                        &init[at..at + size],
                        alternative,
                    )?))
                };
                Ok(CtValue::Variant {
                    alternatives: alternatives.clone(),
                    index: tag,
                    payload,
                })
            }
            TyKind::Tuple(types) | TyKind::RuntimePack(types) => {
                self.fields(bytes, init, types).map(CtValue::Tuple)
            }
            TyKind::PopArray { element, .. } => {
                let stride = self.size(element)?;
                let count = bytes.len().checked_div(stride).unwrap_or(0);
                (0..count)
                    .map(|index| {
                        let at = index * stride;
                        self.freeze(&bytes[at..at + stride], &init[at..at + stride], element)
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .map(|elements| CtValue::PopArray {
                        element: element.clone(),
                        elements,
                    })
            }
            TyKind::Struct(name, _) => {
                let declaration = self.loaded.declarations.structure(name).ok_or_else(|| {
                    RuntimeError::Unsupported(format!(
                        "vm: the struct `{name}` the fragment does not declare"
                    ))
                })?;
                let types: Vec<Ty> = declaration
                    .fields
                    .iter()
                    .map(|(_, ty)| ty.clone())
                    .collect();
                // A nominal `Tuple` freezes as its pack storage's elements.
                if crate::crossing::is_nominal_tuple(name)
                    && let [storage @ (TyKind::Tuple(_) | TyKind::RuntimePack(_))] =
                        types.iter().map(Ty::kind).collect::<Vec<_>>().as_slice()
                {
                    return self.freeze(bytes, init, &Ty::new((*storage).clone()));
                }
                let values = self.fields(bytes, init, &types)?;
                Ok(CtValue::Struct {
                    name: SymbolRef::new(name.to_string()),
                    fields: declaration
                        .fields
                        .iter()
                        .map(|(field, _)| field.clone())
                        .zip(values)
                        .collect(),
                })
            }
            _ => Err(RuntimeError::Unsupported(format!(
                "vm: a compile-time result of type `{ty}`"
            ))),
        }
    }

    /// The values of a C struct of `types` that `bytes` hold.
    fn fields(
        &mut self,
        bytes: &[u8],
        init: &[bool],
        types: &[Ty],
    ) -> Result<Vec<CtValue>, RuntimeError> {
        let layout = self.cx.struct_layout(types).map_err(unsupported)?;
        types
            .iter()
            .zip(&layout.offsets)
            .map(|(ty, at)| {
                let (at, size) = (*at as usize, self.size(ty)?);
                self.freeze(&bytes[at..at + size], &init[at..at + size], ty)
            })
            .collect()
    }

    /// The frozen reference to the `ty` at `address`: its referent, in
    /// memory a compile-time value may designate (compile-time memory, the
    /// heap, constant data).
    fn referent(&mut self, address: u64, ty: &Ty) -> Result<CtValue, RuntimeError> {
        let (kind, _) = self.engine.memory.extent(address)?;
        if matches!(kind, AllocationKind::Stack | AllocationKind::Code) {
            return Err(RuntimeError::Unsupported(
                "cannot freeze a reference to run-time storage".to_string(),
            ));
        }
        let size = self.size(ty)?;
        let held = self.engine.memory.read_held(address, size)?;
        Ok(CtValue::StoreToMem(Box::new(self.freeze(
            &held.bytes,
            &held.init,
            ty,
        )?)))
    }

    /// The frozen pointer to `element`s at `address`: its allocation's
    /// every element slot, `None` where it holds no value, and its offset
    /// in elements. A pointer to the one element of compile-time memory is
    /// the reference to it.
    fn pointer(&mut self, address: u64, element: &Ty) -> Result<CtValue, RuntimeError> {
        if address >> 32 == 0 {
            return Ok(CtValue::Pointer {
                memory: None,
                offset: 0,
            });
        }
        let (kind, size) = self.engine.memory.extent(address).map_err(|_| {
            RuntimeError::Unsupported(
                "cannot freeze a pointer to a dead or invalid allocation".to_string(),
            )
        })?;
        let held = self.engine.held.get(&(address >> 32)).cloned();
        let offset = super::memory::offset_of(address) as usize;
        // The run of elements the pointer walks: its byte range in the
        // allocation, and their type.
        let (start, end, element) = match kind {
            AllocationKind::Stack | AllocationKind::Code => {
                return Err(RuntimeError::Unsupported(
                    "cannot freeze a reference to run-time storage".to_string(),
                ));
            }
            // A pointer into compile-time memory is the reference to its
            // pointee, unless it points into an array the memory holds,
            // whose elements it walks.
            AllocationKind::Comptime => {
                let array = match &held {
                    Some(held) if held != element => self.array_at(held, offset)?,
                    _ => None,
                };
                match array {
                    Some((start, end, held)) if self.size(&held)? == self.size(element)? => {
                        (start, end, held)
                    }
                    _ => return self.referent(address, element),
                }
            }
            // An element type the elaborator erased (a zero-sized pointee)
            // reads at the type the allocation was made for.
            _ => match held {
                Some(held) if self.size(element)? == 0 => (0, size, held),
                _ => (0, size, element.clone()),
            },
        };
        let element = &element;
        let stride = self.size(element)?;
        // Zero-sized elements hold nothing.
        if stride == 0 {
            return Ok(CtValue::Pointer {
                memory: Some(Vec::new()),
                offset: 0,
            });
        }
        if offset < start || !(offset - start).is_multiple_of(stride) {
            return Err(RuntimeError::Unsupported(format!(
                "vm: cannot freeze a pointer {offset} bytes into an allocation of \
                 {stride}-byte elements"
            )));
        }
        let base = address & !0xffff_ffff;
        if !self.active.insert(base) {
            return Err(RuntimeError::Unsupported(
                "cannot freeze cyclic pointer memory".to_string(),
            ));
        }
        let held = self
            .engine
            .memory
            .read_held(base + start as u64, end - start)?;
        let slots = (0..(end - start) / stride)
            .map(|index| {
                let range = index * stride..(index + 1) * stride;
                if held.init[range.clone()].iter().any(|init| *init) {
                    self.freeze(&held.bytes[range.clone()], &held.init[range], element)
                        .map(Some)
                } else {
                    Ok(None)
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.active.remove(&base);
        Ok(CtValue::Pointer {
            memory: Some(slots),
            offset: ((offset - start) / stride) as i64,
        })
    }

    /// The `!pop.array` of a value of `ty` that byte `offset` of it falls
    /// in: its byte range in the value, and its element type. `None` when
    /// the byte falls in no array.
    fn array_at(&self, ty: &Ty, offset: usize) -> Result<Option<(usize, usize, Ty)>, RuntimeError> {
        let fields: Vec<Ty> = match ty.kind() {
            TyKind::PopArray { element, .. } => {
                let size = self.size(ty)?;
                return Ok((offset < size).then(|| (0, size, element.clone())));
            }
            TyKind::Tuple(types) | TyKind::RuntimePack(types) => types.clone(),
            TyKind::Struct(..) => match self.loaded.declarations.field_types(ty) {
                Some(fields) => fields.iter().map(|(_, ty)| ty.clone()).collect(),
                None => return Ok(None),
            },
            _ => return Ok(None),
        };
        let layout = self.cx.struct_layout(&fields).map_err(unsupported)?;
        for (field, at) in fields.iter().zip(&layout.offsets) {
            let at = *at as usize;
            if (at..at + self.size(field)?).contains(&offset) {
                return Ok(self
                    .array_at(field, offset - at)?
                    .map(|(start, end, element)| (at + start, at + end, element)));
            }
        }
        Ok(None)
    }

    /// The size of `ty`'s layout.
    fn size(&self, ty: &Ty) -> Result<usize, RuntimeError> {
        self.cx
            .layout_of(ty)
            .map(|layout| layout.size as usize)
            .map_err(unsupported)
    }
}

/// Refuse the compile-time cast of `lanes` to the integer `target` when a
/// lane is NaN or outside the target's range, as the pin's interpreter
/// refuses the poison LLVM's `fptosi`/`fptoui` yields there.
fn float_to_int(target: Dtype, lanes: impl Iterator<Item = Lane>) -> Result<(), RuntimeError> {
    let bits = i32::try_from(target.bit_width()).unwrap_or(i32::MAX);
    let (low, high) = if target.is_signed() {
        (-(2f64.powi(bits - 1)), 2f64.powi(bits - 1))
    } else {
        (0.0, 2f64.powi(bits))
    };
    for lane in lanes {
        if let Lane::Float(lane) = lane
            && !(lane.is_finite() && lane.trunc() >= low && lane.trunc() < high)
        {
            return Err(RuntimeError::Unsupported(format!(
                "the conversion of {lane} to {} is not a compile-time value",
                target.name()
            )));
        }
    }
    Ok(())
}

/// The compile-time value of the lanes `bytes` hold of a lane type `ty`
/// of `width` lanes of `dtype`: an `index` or a one-lane `Int` the integer
/// it is, any other one-lane value the scalar of its dtype, and a vector
/// its lanes.
fn lanes(bytes: &[u8], ty: &Ty, dtype: Dtype, width: usize) -> CtValue {
    let shape = super::lanes::Shape { dtype, width };
    let lanes: Vec<CtLane> = (0..width)
        .map(|index| match shape.lane(bytes, index) {
            Lane::Int(value) => CtLane::Int(value),
            Lane::Float(value) => CtLane::Float(value.to_bits()),
            Lane::Bool(value) => CtLane::Bool(value),
        })
        .collect();
    match (ty.kind(), lanes.as_slice()) {
        (TyKind::Index, [CtLane::Int(value)]) => CtValue::Index(*value as i64),
        (_, [CtLane::Int(value)]) if dtype == Dtype::Int => CtValue::Int(*value as i64),
        (_, [CtLane::Int(value)]) if dtype == Dtype::UInt => CtValue::UInt(*value as u64),
        (_, [CtLane::Float(bits)]) if dtype == Dtype::Float64 => CtValue::Float(*bits),
        (_, [CtLane::Bool(value)]) => CtValue::Bool(*value),
        _ => CtValue::Simd { dtype, lanes },
    }
}

/// `bytes`, which must each hold a value: a typed scalar read.
fn held<'b>(bytes: &'b [u8], init: &[bool]) -> Result<&'b [u8], RuntimeError> {
    if init.iter().all(|init| *init) {
        Ok(bytes)
    } else {
        Err(RuntimeError::TypeError(
            crate::runtime::UNINIT_READ.to_string(),
        ))
    }
}

/// The little-endian word `bytes` begin with: an address or a length.
fn word(bytes: &[u8]) -> u64 {
    u64::from_le_bytes(bytes[..8].try_into().unwrap_or_default())
}

/// The alignment of `ty`'s layout.
fn layout_align(cx: TyLayoutCx<'_>, ty: &Ty) -> Result<u64, RuntimeError> {
    cx.layout_of(ty)
        .map(|layout| layout.align)
        .map_err(unsupported)
}

/// The refusal of a value whose type has no layout.
fn unsupported(error: impl std::fmt::Display) -> RuntimeError {
    RuntimeError::Unsupported(format!("vm: {error}"))
}
