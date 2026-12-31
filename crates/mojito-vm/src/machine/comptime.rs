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

use super::lanes::Shape;
use super::load::{Binding, LoadedProgram, Op};
use super::memory::{AllocationKind, Held};
use super::registers::Block;
use super::{Bound, VmBackend, lane_at};
use crate::backend::ConcreteProgram;
use crate::runtime::RuntimeError;
use mojito_ast::ast::{ArgConvention, Dtype};
use mojito_ast::lang_items::LangItem;
use mojito_dialect::call_bindings::entry_value;
use mojito_dialect::display::source;
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::param::aggregate::{StructAttr, VariantAttr};
use mojito_dialect::kgen::param::constants::DTypeConstantAttr;
use mojito_dialect::kgen::param::domain::{is_function, is_string, is_struct, literal_slot};
use mojito_dialect::kgen::param::lane::CtLane;
use mojito_dialect::kgen::param::memory::static_reference;
use mojito_dialect::kgen::param::order::same_type;
use mojito_dialect::kgen::param::value::{PayloadCell, PayloadMemory, PayloadValue, constant};
use mojito_dialect::kgen::types::{DTypeType, NoneType, StringType, VariantType};
use mojito_dialect::layout::{DeclaredFields, LayoutCx, StructFieldIndex};
use mojito_dialect::lit::attrs::{LITStructAttr, PayloadField};
use mojito_dialect::lit::type_decl_info::literal_elements;
use mojito_dialect::lit::types::{self as lit, RefType};
use mojito_dialect::materialize::materialize;
use mojito_dialect::mlir::Lane;
use mojito_dialect::mojito::IndexType;
use mojito_dialect::pliron::context::Context;
use mojito_dialect::pliron::r#type::TypeHandle;
use mojito_dialect::pop::attrs::ArrayAttr;
use mojito_dialect::pop::memory::address_parts;
use mojito_dialect::pop::types::ArrayType;
use mojito_dialect::types::{dyn_cast, isa};
use mojito_native_core::target::NativeTarget;
use std::cell::Cell;
use std::collections::HashSet;

/// A compile-time fragment's functions as the engine loaded them, and the
/// address of its first function's code in the engine's address space:
/// function `i`'s code is the allocation `i` ids past it.
pub struct LoadedFragment {
    program: LoadedProgram,
    /// Every struct's fields, which the fragment lays values out by.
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

    /// Whether the fragment declares the struct instance `name`.
    pub(crate) fn declares_struct(&self, name: &str) -> bool {
        self.structs.get(name).is_some()
    }
}

impl VmBackend {
    /// Evaluate the compile-time application of `name` in `program` to
    /// `args` under `fuel`: the result frozen at the function's result
    /// type, and the fuel left.
    pub fn evaluate(
        &mut self,
        ctx: &Context,
        program: &ConcreteProgram,
        name: &str,
        args: &[ParamKey],
        fuel: usize,
    ) -> Result<(ParamKey, usize), RuntimeError> {
        let target = self.native_target()?;
        let fragment = program.loaded();
        let values = Values {
            ctx,
            target: &target,
            structs: &fragment.structs,
        };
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
        let contract = &loaded.contracts[index];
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
        for (slot, arg) in args.iter().copied().enumerate() {
            let entry = entries.get(slot).map(|entry| entry_value(ctx, *entry));
            let ty = contract.operands.slot_ty(slot, entry).ok_or_else(|| {
                RuntimeError::Unsupported(format!("vm: the untyped parameter {slot} of `{name}`"))
            })?;
            // A `ref` parameter takes the reference the application spells
            // (`mojito.store_to_mem`), never a value.
            let convention = contract
                .operands
                .slot(slot)
                .and_then(|(_, input)| input.convention);
            if ArgConvention::is_reference(convention)
                && !matches!(arg.value(ctx), Some(PayloadValue::StoreToMem(_)))
            {
                return Err(RuntimeError::Unsupported(format!(
                    "compile-time application of '{name}' passes a value to its reference \
                     parameter {slot}"
                )));
            }
            bound.push(self.thaw(values, loaded, arg, ty, bindings[slot])?);
        }
        if out == 1 {
            bound.push(Bound::Out);
        }
        self.fuel = Some(fuel);
        self.attribute = None;
        let result = self.call(ctx, loaded, index, &bound);
        let remaining = self.fuel.take().unwrap_or(0);
        let result = result?;
        if let Some(value) = self.attribute.take() {
            return Ok((value, remaining));
        }
        // A result passed in memory is the storage the call binds.
        let ty = if out == 1 {
            contract.operands.result.map(|result| result.ty)
        } else {
            contract.results.map(|results| results.returned)
        }
        .ok_or_else(|| RuntimeError::Unsupported(format!("vm: the untyped result of `{name}`")))?;
        let mut freezer = Freezer {
            engine: self,
            values,
            loaded,
            active: HashSet::new(),
        };
        // A `ref` result is the address of its referent.
        let value = if contract
            .results
            .is_some_and(|results| results.returns_reference)
        {
            let address = word(held(&result.bytes, &result.init)?);
            freezer.referent(address, ty, static_reference(ctx, ty))?
        } else {
            freezer.freeze(&result.bytes, &result.init, ty)?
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
        values: Values<'_>,
        loaded: &LoadedProgram,
    ) -> Vec<(String, ParamKey)> {
        let captured = std::mem::take(&mut self.captured);
        let mut freezer = Freezer {
            engine: self,
            values,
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
                let value = freezer.freeze(&held.bytes, &held.init, ty).ok()?;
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
            self.held.insert(address >> 32, *held);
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
    pub(super) fn native_target(&self) -> Result<NativeTarget, RuntimeError> {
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
        values: Values<'_>,
        loaded: &LoadedProgram,
        arg: ParamKey,
        ty: TypeHandle,
        binding: Binding,
    ) -> Result<Bound, RuntimeError> {
        let (ctx, cx) = (values.ctx, values.layout());
        let image = |value: ParamKey, ty| materialize(ctx, cx, value, ty).map_err(unsupported);
        let (value, ty) = match (binding, arg.value(ctx)) {
            (Binding::Value, _) => {
                return Ok(Bound::Bytes(self.realize(&image(arg, ty)?, loaded)?));
            }
            (Binding::Address, Some(PayloadValue::StoreToMem(referent)))
                if referent.is_constant(ctx) =>
            {
                let held = dyn_cast::<RefType>(ctx, ty).map(|reference| reference.referent);
                (*referent, held.unwrap_or(ty))
            }
            (Binding::Address, _) => (arg, ty),
            (Binding::Out, _) => {
                return Err(RuntimeError::Unsupported(
                    "vm: an argument bound to a `byref_result`".to_string(),
                ));
            }
        };
        let align = cx.layout_of(ctx, ty).map_err(unsupported)?.align;
        let address = self.fresh(&image(value, ty)?, align, AllocationKind::Comptime, loaded)?;
        self.held.insert(address >> 32, ty);
        Ok(Bound::Address(address))
    }
}

/// What a value crossing the engine is read by: its context, and the layout
/// and the fields of the structs its types name.
#[derive(Clone, Copy)]
pub(super) struct Values<'v> {
    pub(super) ctx: &'v Context,
    pub(super) target: &'v NativeTarget,
    pub(super) structs: &'v StructFieldIndex,
}

impl<'v> Values<'v> {
    const fn layout(self) -> LayoutCx<'v> {
        LayoutCx {
            target: self.target,
            structs: self.structs,
        }
    }
}

/// The freezing of one compile-time result: its typed bytes read back into
/// the compile-time value they hold, each pointer's allocation walked.
struct Freezer<'f> {
    engine: &'f VmBackend,
    values: Values<'f>,
    loaded: &'f LoadedProgram,
    /// The allocations a pointer being frozen walks, which a cycle meets
    /// again.
    active: HashSet<u64>,
}

impl Freezer<'_> {
    /// The value of `ty` that `bytes` hold where `init` says they do, a
    /// constant typed by the value alone, as an aggregate, a variant, or frozen
    /// memory holds it.
    fn freeze(
        &mut self,
        bytes: &[u8],
        init: &[bool],
        ty: TypeHandle,
    ) -> Result<ParamKey, RuntimeError> {
        let ctx = self.values.ctx;
        // A literal is the empty struct whose number or text its type
        // carries.
        if literal_slot(ctx, ty).is_some() {
            return crate::crossing::literal_value(ctx, ty).ok_or_else(|| {
                RuntimeError::TypeError(format!(
                    "a literal register of type {} carries no closed value",
                    source(ctx, ty)
                ))
            });
        }
        if isa::<NoneType>(ctx, ty) {
            return Ok(ParamKey::none(ctx));
        }
        if is_struct(ctx, ty, LangItem::Bool) {
            return Ok(ParamKey::boolean(ctx, held(bytes, init)?[0] & 1 == 1));
        }
        let referent = dyn_cast::<RefType>(ctx, ty).map(|reference| reference.referent);
        if let Some(referent) = referent {
            return self.referent(word(held(bytes, init)?), referent, ty);
        }
        if let Some((element, _)) = address_parts(ctx, ty) {
            return self.pointer(word(held(bytes, init)?), element, ty);
        }
        if is_string(ctx, ty) {
            held(bytes, init)?;
            let value = Held {
                bytes: bytes.to_vec(),
                init: init.to_vec(),
            };
            let text = self.engine.string_text(&value, 0)?;
            return Ok(ParamKey::string_literal(ctx, text));
        }
        // A `bool` vector holds its lanes packed in its first bytes, one bit
        // each; the rest of its layout holds nothing.
        if let Some(shape) = Shape::of(ctx, ty) {
            let used = shape.lanes_size().min(bytes.len());
            let bytes = held(&bytes[..used], &init[..used])?;
            return Ok(lanes(ctx, bytes, isa::<IndexType>(ctx, ty), shape));
        }
        if isa::<DTypeType>(ctx, ty) {
            let code = held(bytes, init)?[0];
            let dtype = Dtype::from_code(code).ok_or_else(|| {
                RuntimeError::TypeError(format!("vm: no dtype has the code {code}"))
            })?;
            return Ok(DTypeConstantAttr::get(ctx, dtype));
        }
        if isa::<StringType>(ctx, ty) {
            return self.string(held(bytes, init)?);
        }
        if is_function(ctx, ty) {
            return self.function(held(bytes, init)?, ty);
        }
        if let Some(types) = literal_elements(ctx, ty) {
            let elements = self.fields(bytes, init, &types)?;
            return Ok(StructAttr::get(ctx, elements));
        }
        let alternatives = dyn_cast::<VariantType>(ctx, ty).map(|held| held.0.clone());
        if let Some(alternatives) = alternatives {
            return self.variant(bytes, init, alternatives);
        }
        let element = dyn_cast::<ArrayType>(ctx, ty).map(|held| held.element);
        if let Some(element) = element {
            return self.array(bytes, init, element);
        }
        let name = dyn_cast::<lit::StructType>(ctx, ty)
            .map(|applied| applied.symbol.clone())
            .ok_or_else(|| {
                RuntimeError::Unsupported(format!(
                    "vm: a compile-time result of type `{}`",
                    source(ctx, ty)
                ))
            })?;
        self.structure(bytes, init, (name, ty))
    }

    /// The text of the `!kgen.string` whose descriptor `bytes` hold.
    fn string(&self, bytes: &[u8]) -> Result<ParamKey, RuntimeError> {
        let (data, len) = (word(&bytes[..8]), word(&bytes[8..16]));
        let len = usize::try_from(len)
            .map_err(|_| RuntimeError::TypeError("vm: a string of negative size".to_string()))?;
        let text = if len == 0 {
            &[][..]
        } else {
            self.engine.memory.read_init(data, len)?
        };
        let text = String::from_utf8_lossy(text);
        Ok(ParamKey::kgen_string(self.values.ctx, text))
    }

    /// The function of the type `ty` whose callable `bytes` hold.
    fn function(&self, bytes: &[u8], ty: TypeHandle) -> Result<ParamKey, RuntimeError> {
        let (invoke, env) = (word(&bytes[..8]), word(&bytes[8..16]));
        if env != 0 {
            return Err(RuntimeError::Unsupported(
                "VM CTFE returned unsupported runtime value <closure>".to_string(),
            ));
        }
        let index = self.engine.function_at(invoke).ok_or_else(|| {
            RuntimeError::NotCallable("a function value addressing no function".to_string())
        })?;
        let value = PayloadValue::FuncSymbol {
            symbol: self.loaded.functions[index].name.clone(),
            arguments: Vec::new(),
        };
        Ok(constant(self.values.ctx, ty, value))
    }

    /// The `Variant` of `alternatives` that `bytes` hold.
    fn variant(
        &mut self,
        bytes: &[u8],
        init: &[bool],
        alternatives: Vec<TypeHandle>,
    ) -> Result<ParamKey, RuntimeError> {
        let ctx = self.values.ctx;
        let layout = self
            .values
            .layout()
            .variant_layout(ctx, &alternatives)
            .map_err(unsupported)?;
        let tag = u32::from_le_bytes(
            held(&bytes[..4], &init[..4])?
                .try_into()
                .unwrap_or_default(),
        );
        let alternative = *alternatives.get(tag as usize).ok_or_else(|| {
            RuntimeError::TypeError(format!("vm: a Variant of no alternative {tag}"))
        })?;
        let payload = if is_struct(ctx, alternative, LangItem::NoneType) {
            ParamKey::none(ctx).retyped(ctx, alternative)
        } else {
            let size = self.size(alternative)?;
            let at = layout.payload_offset as usize;
            self.freeze(&bytes[at..at + size], &init[at..at + size], alternative)?
                .retyped(ctx, alternative)
        };
        Ok(VariantAttr::get(ctx, payload, tag.into(), alternatives))
    }

    /// The `!pop.array` of `element`s that `bytes` hold.
    fn array(
        &mut self,
        bytes: &[u8],
        init: &[bool],
        element: TypeHandle,
    ) -> Result<ParamKey, RuntimeError> {
        let stride = self.size(element)?;
        let count = bytes.len().checked_div(stride).unwrap_or(0);
        let elements = (0..count)
            .map(|index| {
                let at = index * stride;
                let value =
                    self.freeze(&bytes[at..at + stride], &init[at..at + stride], element)?;
                Ok(value.retyped(self.values.ctx, element))
            })
            .collect::<Result<_, _>>()?;
        Ok(ArrayAttr::get(self.values.ctx, elements, element))
    }

    /// The value of the declared struct `name` that `bytes` hold.
    fn structure(
        &mut self,
        bytes: &[u8],
        init: &[bool],
        (name, ty): (String, TypeHandle),
    ) -> Result<ParamKey, RuntimeError> {
        let structs = self.values.structs;
        let (Some(names), Some(types)) = (structs.names(&name), structs.get(&name)) else {
            return Err(RuntimeError::Unsupported(format!(
                "vm: the struct `{name}` the fragment does not declare"
            )));
        };
        // A nominal `Tuple` freezes as its pack storage's elements.
        if crate::crossing::is_nominal_tuple(&name)
            && let [storage] = types
            && literal_elements(self.values.ctx, *storage).is_some()
        {
            return self.freeze(bytes, init, *storage);
        }
        let fields = names
            .iter()
            .zip(self.fields(bytes, init, types)?)
            .map(|(name, value)| PayloadField {
                name: name.clone(),
                value,
            })
            .collect();
        Ok(LITStructAttr::constant(self.values.ctx, ty, fields))
    }

    /// The values of a C struct of `types` that `bytes` hold.
    fn fields(
        &mut self,
        bytes: &[u8],
        init: &[bool],
        types: &[TypeHandle],
    ) -> Result<Vec<ParamKey>, RuntimeError> {
        let offsets = self.offsets(types)?;
        types
            .iter()
            .zip(offsets)
            .map(|(ty, at)| {
                let size = self.size(*ty)?;
                self.freeze(&bytes[at..at + size], &init[at..at + size], *ty)
            })
            .collect()
    }

    /// The frozen reference of the type `reference` to the `ty` at `address`: its
    /// referent, in memory a compile-time value may designate (compile-time
    /// memory, the heap, constant data).
    fn referent(
        &mut self,
        address: u64,
        ty: TypeHandle,
        reference: TypeHandle,
    ) -> Result<ParamKey, RuntimeError> {
        let (kind, _) = self.engine.memory.extent(address)?;
        if matches!(kind, AllocationKind::Stack | AllocationKind::Code) {
            return Err(RuntimeError::Unsupported(
                "cannot freeze a reference to run-time storage".to_string(),
            ));
        }
        let size = self.size(ty)?;
        let held = self.engine.memory.read_held(address, size)?;
        let referent = self.freeze(&held.bytes, &held.init, ty)?;
        let value = PayloadValue::StoreToMem(referent);
        Ok(constant(self.values.ctx, reference, value))
    }

    /// The frozen pointer of the type `ty` to `element`s at `address`: its allocation's
    /// every element slot, empty where it holds no value, and its offset
    /// in elements. A pointer to the one element of compile-time memory is
    /// the reference to it.
    fn pointer(
        &mut self,
        address: u64,
        element: TypeHandle,
        ty: TypeHandle,
    ) -> Result<ParamKey, RuntimeError> {
        let ctx = self.values.ctx;
        let pointer = |memory, offset| {
            let value = PayloadValue::Pointer { memory, offset };
            Ok(constant(ctx, ty, value))
        };
        if address >> 32 == 0 {
            return pointer(PayloadMemory::Dangling, 0);
        }
        let (kind, size) = self.engine.memory.extent(address).map_err(|_| {
            RuntimeError::Unsupported(
                "cannot freeze a pointer to a dead or invalid allocation".to_string(),
            )
        })?;
        let held = self.engine.held.get(&(address >> 32)).copied();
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
                let array = match held {
                    Some(held) if !same_type(self.values.ctx, held, element) => {
                        self.array_at(held, offset)?
                    }
                    _ => None,
                };
                match array {
                    Some((start, end, held)) if self.size(held)? == self.size(element)? => {
                        (start, end, held)
                    }
                    _ => return self.referent(address, element, ty),
                }
            }
            // An element type the elaborator erased (a zero-sized pointee)
            // reads at the type the allocation was made for.
            _ => match held {
                Some(held) if self.size(element)? == 0 => (0, size, held),
                _ => (0, size, element),
            },
        };
        let stride = self.size(element)?;
        // Zero-sized elements hold nothing.
        if stride == 0 {
            return pointer(PayloadMemory::Slots(Vec::new()), 0);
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
                        .map(PayloadCell::Written)
                } else {
                    Ok(PayloadCell::Empty)
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.active.remove(&base);
        pointer(
            PayloadMemory::Slots(slots),
            ((offset - start) / stride) as i64,
        )
    }

    /// The `!pop.array` of a value of `ty` that byte `offset` of it falls
    /// in: its byte range in the value, and its element type. `None` when
    /// the byte falls in no array.
    fn array_at(
        &self,
        ty: TypeHandle,
        offset: usize,
    ) -> Result<Option<(usize, usize, TypeHandle)>, RuntimeError> {
        let (ctx, structs) = (self.values.ctx, self.values.structs);
        if let Some(array) = dyn_cast::<ArrayType>(ctx, ty) {
            let size = self.size(ty)?;
            return Ok((offset < size).then_some((0, size, array.element)));
        }
        let fields = match literal_elements(ctx, ty) {
            Some(elements) => elements,
            None => match structs.declared_fields(ctx, ty).map_err(unsupported)? {
                Some(fields) => fields.into_owned(),
                None => return Ok(None),
            },
        };
        for (field, at) in fields.iter().zip(self.offsets(&fields)?) {
            if (at..at + self.size(*field)?).contains(&offset) {
                return Ok(self
                    .array_at(*field, offset - at)?
                    .map(|(start, end, element)| (at + start, at + end, element)));
            }
        }
        Ok(None)
    }

    /// The byte offset of each field of a C struct of `types`.
    fn offsets(&self, types: &[TypeHandle]) -> Result<Vec<usize>, RuntimeError> {
        let layout = self.values.layout().struct_layout(self.values.ctx, types);
        let offsets = layout.map_err(unsupported)?.offsets;
        Ok(offsets.into_iter().map(|at| at as usize).collect())
    }

    /// The size of `ty`'s layout.
    fn size(&self, ty: TypeHandle) -> Result<usize, RuntimeError> {
        self.values
            .layout()
            .layout_of(self.values.ctx, ty)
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

/// The compile-time value of the lanes of `shape` that `bytes` hold: an
/// `index` the integer it is, one `bool` lane the `Bool`, and a vector its lanes.
fn lanes(ctx: &Context, bytes: &[u8], index: bool, shape: Shape) -> ParamKey {
    let lanes: Vec<Lane> = (0..shape.width).map(|at| shape.lane(bytes, at)).collect();
    match (shape.dtype, lanes.as_slice()) {
        (_, [Lane::Int(value)]) if index => ParamKey::index(ctx, *value as i64),
        (_, [Lane::Bool(value)]) => ParamKey::boolean(ctx, *value),
        (dtype, lanes) => {
            let lanes: Vec<CtLane> = lanes
                .iter()
                .map(|lane| match lane {
                    Lane::Int(value) => CtLane::Int(*value),
                    Lane::Float(value) => CtLane::Float(value.to_bits()),
                    Lane::Bool(value) => CtLane::Bool(*value),
                })
                .collect();
            ParamKey::vector(ctx, dtype, &lanes)
        }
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

/// The refusal of a value whose type has no layout.
fn unsupported(error: impl std::fmt::Display) -> RuntimeError {
    RuntimeError::Unsupported(format!("vm: {error}"))
}
