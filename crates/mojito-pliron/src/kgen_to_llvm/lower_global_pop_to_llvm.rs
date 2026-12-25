//! `lower-global-pop-to-llvm`, upstream's third pass of the lowering to
//! LLVM: the constants whose data lives in `llvm.global` ops, and the calls
//! of external functions, which the module declares.
//!
//! It runs on the module after `lower-kgen-to-llvm`, before
//! `lower-pop-to-llvm`, as upstream's pipeline orders them. That pass and
//! the ones after it run on one function at a time, so what a function needs
//! of the module is added here, as upstream adds it:
//!
//! - `pop.external_call` ([`externs`]) is a C call of its libc callee, each
//!   operand and the result resized between its checked width and its C
//!   kind, against an `llvm.func` declared once in the module;
//! - `mjrt_trap` is declared when a check `lower-pop-to-llvm` writes calls
//!   it ([`traps`]), found by a walk before the conversion, as upstream
//!   inserts the functions its `pop.cast` lowering calls.
//!
//! Each constant materializes at its type ([`ConstantData`],
//! [`materialized`]) and lowers by the native ABI's layout of the value it
//! stands for, its result cast back for the ops that read it:
//!
//! - `pop.global_constant`, is the address of a read-only global holding its
//!   value's image at the pointer's element type.
//! - A `kgen.param_constant` of a type the native ABI holds as its
//!   storage's address (a struct, a `!kgen.string` descriptor, a vector, a
//!   callable) is fresh entry-block storage its image is copied into from
//!   an interned constant global (`store_image`). Its
//!   `#interp.uninitmem` is the storage, unwritten.
//! - A `kgen.param_constant` of a pointer type is the address its image's
//!   one relocation names, or null.
//!
//! Each address an image holds is a relocation: interned text
//! (`mjstr_<n>`), compile-time memory a frozen `#lit.store_to_mem`
//! addresses (`mjcomptime_<n>`, writable), or a frozen pointer's memory.
//! Memory a pointer borrows, as a `StaticString`'s text, is compile-time
//! memory too, shared by content; memory the program owns, and so frees, is
//! a fresh `mjrt_alloc` its own image is written into, stored over the slot
//! after the copy. A constant image's symbols
//! are `mjconst_<n>` globals, deduplicated by content. Each name skips
//! the symbols the module already holds, the static messages
//! `lower-kgen-to-llvm` interns among them. A function value's address is
//! its target's `invoke` thunk ([`Thunks`]), by the native signature
//! `lower-kgen-to-llvm` recorded.

mod externs;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use pliron::builtin::op_interfaces::{
    CallOpCallable, SingleBlockRegionInterface, SymbolOpInterface,
};
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::graph::walkers::interruptible::immutable::walk_op;
use pliron::graph::walkers::interruptible::{walk_advance, walk_break};
use pliron::graph::walkers::{IRNode, WALKCONFIG_PREORDER_FORWARD};
use pliron::identifier::Identifier;
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::irbuild::dialect_conversion::{
    DialectConversion, DialectConversionRewriter, OperandsInfo, apply_dialect_conversion,
};
use pliron::linked_list::ContainsLinkedList;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed, TypedHandle};
use pliron::value::Value;
use pliron_llvm::op_interfaces::CastOpInterface;
use pliron_llvm::ops::{
    AddrSpaceCastOp, AddressOfOp, CallOp, FuncOp, GepIndex, GetElementPtrOp, GlobalOp, StoreOp,
    UndefOp, ZeroOp,
};
use pliron_llvm::types::FuncType;

use mojito_ast::ast::Dtype;
use mojito_dialect::hlcf::interfaces::op_name;
use mojito_dialect::pop::call::ExternalCallOp;
use mojito_dialect::pop::memory::GlobalConstantOp;
use mojito_native_core::materialize::{Image, Relocation, Target};
use mojito_types::ct::CtValue;
use mojito_types::types::Ty;

use super::carried;
use super::constants::{ConstantData, is_constant, lowers_to_data, materialized};
use super::llvm_lowering_utils::{
    TRAP, byte_offset, declare_function, declare_runtime, declares, enclosing_function,
    entry_storage, erase_converted, insert, integer, mem_copy, pointer, replace_converted,
    runtime_type, symbol_name,
};
use super::lower_pop_to_llvm::traps;
use super::thunks::Thunks;
use super::type_converter::TypeConverter;
use crate::lower::{LowerTy, ScalarTy, StaticImage, image_global, string_global};
use crate::{PlironError, PlironErrorKind};

/// The pass's name, upstream's.
pub const PASS_NAME: &str = "lower-global-pop-to-llvm";

/// `lower-global-pop-to-llvm` by the module's type converter `converter`.
pub struct LowerGlobalPopToLlvmPass {
    converter: Rc<TypeConverter>,
    thunks: Rc<RefCell<Thunks>>,
}

impl LowerGlobalPopToLlvmPass {
    /// The pass, interning a function value's thunk in `thunks`.
    pub const fn new(converter: Rc<TypeConverter>, thunks: Rc<RefCell<Thunks>>) -> Self {
        Self { converter, thunks }
    }
}

impl Pass for LowerGlobalPopToLlvmPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a `builtin.module`"
            );
        };
        let mut conversion = GlobalPopToLlvm {
            converter: &self.converter,
            pool: ConstantPool::of(ctx, module),
            allocates: false,
            externs: Externs::new(),
            thunks: &self.thunks,
        };
        let trap = !declares(ctx, module, TRAP) && holds_trap(ctx, &self.converter, op);
        let converted = apply_dialect_conversion(ctx, &mut conversion, op)?;
        self.thunks.borrow_mut().append_to(ctx, module);
        let appended = conversion.pool.append(ctx, module);
        let mut declared = conversion.allocates && declare_runtime(ctx, module, ALLOC)?;
        declared |= trap && declare_runtime(ctx, module, TRAP)?;
        for (symbol, func_ty) in conversion.externs {
            declared |= declare_function(ctx, module, symbol, func_ty)?;
        }
        let mut result = PassResult::default();
        result.ir_changed = converted | IRStatus::from(appended || declared);
        Ok(result)
    }
}

/// The runtime function a frozen pointer's memory is allocated by.
const ALLOC: &str = "mjrt_alloc";

/// The external functions a conversion calls, each by its symbol, with
/// its type, which the module declares once after it.
type Externs = BTreeMap<&'static str, TypedHandle<FuncType>>;

/// The conversion of the data constants and the external calls, noting
/// whether a constant allocates and the functions the calls name.
struct GlobalPopToLlvm<'a> {
    converter: &'a TypeConverter,
    pool: ConstantPool,
    allocates: bool,
    externs: Externs,
    thunks: &'a RefCell<Thunks>,
}

impl DialectConversion for GlobalPopToLlvm<'_> {
    /// An external call, or a constant op whose value lowers to data, in an
    /// `llvm.func`.
    fn can_convert_op(&self, ctx: &Context, op: Ptr<Operation>) -> bool {
        let constant = is_constant(ctx, op);
        (constant || Operation::is_op::<ExternalCallOp>(op, ctx))
            && enclosing_function(ctx, op).is_some_and(|func| {
                !constant || lowers_to_data(ctx, self.converter, &symbol_name(ctx, func), op)
            })
    }

    fn rewrite(
        &mut self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        op: Ptr<Operation>,
        _operands_info: &OperandsInfo,
    ) -> Result<()> {
        let loc = op.deref(ctx).loc().clone();
        let Some(func) = enclosing_function(ctx, op) else {
            return input_err!(loc, "`{PASS_NAME}` converts the ops of an `llvm.func`");
        };
        let mut site = Site {
            converter: self.converter,
            thunks: self.thunks,
            pool: &mut self.pool,
            allocates: &mut self.allocates,
            externs: &mut self.externs,
            rewriter,
            loc,
            function: symbol_name(ctx, func),
            func,
            op,
        };
        let value = match Operation::get_op::<ExternalCallOp>(op, ctx) {
            Some(call) => site.lower_external_call(ctx, call)?,
            None => Some(site.lower(ctx)?),
        };
        if let Some(value) = value {
            let result = op.deref(ctx).get_result(0);
            let at = (site.converter, &site.loc);
            replace_converted(ctx, site.rewriter, at, result, value);
        }
        erase_converted(ctx, site.rewriter, op);
        Ok(())
    }
}

/// Whether a global can hold what `target` addresses: not memory the
/// program owns, nor borrowed memory whose own image addresses any or an
/// address past a symbol's start.
fn has_symbol(target: &Target) -> bool {
    let Target::Memory {
        image, borrowed, ..
    } = target
    else {
        return true;
    };
    *borrowed
        && image
            .relocations
            .iter()
            .all(|relocation| relocation.addend == 0 && has_symbol(&relocation.target))
}

/// Whether an op under `root` is one `lower-pop-to-llvm` gives a check that
/// traps ([`traps`]).
fn holds_trap(ctx: &Context, converter: &TypeConverter, root: Ptr<Operation>) -> bool {
    walk_op(
        ctx,
        &mut { converter },
        &WALKCONFIG_PREORDER_FORWARD,
        root,
        |ctx, converter, node| match node {
            IRNode::Operation(op) if traps(ctx, converter, op) => walk_break(()),
            _ => walk_advance(),
        },
    )
    .is_break()
}

/// A constant image's bytes, its symbol relocations, and its alignment,
/// by which the pool deduplicates it.
type ImageKey = (Vec<u8>, Vec<(u64, Identifier)>, u64);

/// A method of [`ConstantPool`] that makes a global of an image.
type InternImage = fn(&mut ConstantPool, &mut Context, StaticImage<'_>, u64) -> Result<Identifier>;

/// The module's constant pool: the globals the pass interns, each named
/// past the symbols the module already holds, appended once the
/// conversion ends.
struct ConstantPool {
    taken: HashSet<String>,
    next: HashMap<&'static str, usize>,
    strings: HashMap<Vec<u8>, Identifier>,
    images: HashMap<ImageKey, Identifier>,
    borrowed: HashMap<ImageKey, Identifier>,
    globals: Vec<GlobalOp>,
}

impl ConstantPool {
    /// The empty pool of `module`, whose symbols it does not reuse.
    fn of(ctx: &Context, module: ModuleOp) -> Self {
        let taken = module
            .get_body(ctx, 0)
            .deref(ctx)
            .iter(ctx)
            .filter_map(|op| {
                Operation::get_op::<FuncOp>(op, ctx)
                    .map(|func| func.get_symbol_name(ctx).to_string())
                    .or_else(|| {
                        Operation::get_op::<GlobalOp>(op, ctx)
                            .map(|global| global.get_symbol_name(ctx).to_string())
                    })
            })
            .collect();
        Self {
            taken,
            next: HashMap::new(),
            strings: HashMap::new(),
            images: HashMap::new(),
            borrowed: HashMap::new(),
            globals: Vec::new(),
        }
    }

    /// The private global holding `bytes` and a NUL, one per distinct
    /// text.
    fn intern_string(&mut self, ctx: &mut Context, bytes: &[u8]) -> Result<Identifier> {
        if let Some(name) = self.strings.get(bytes) {
            return Ok(name.clone());
        }
        let name = self.fresh("mjstr")?;
        self.globals.push(string_global(ctx, name.clone(), bytes));
        self.strings.insert(bytes.to_vec(), name.clone());
        Ok(name)
    }

    /// The private constant global of `align` holding `image`, one per
    /// distinct image and alignment.
    fn intern_image(
        &mut self,
        ctx: &mut Context,
        image: StaticImage<'_>,
        align: u64,
    ) -> Result<Identifier> {
        let key = (image.bytes.to_vec(), image.relocations.to_vec(), align);
        if let Some(name) = self.images.get(&key) {
            return Ok(name.clone());
        }
        let name = self.fresh("mjconst")?;
        let global = image_global(ctx, name.clone(), image, align);
        global.set_constant(ctx, true);
        self.globals.push(global);
        self.images.insert(key, name.clone());
        Ok(name)
    }

    /// A fresh private global holding `image`: compile-time memory the
    /// program may write and never frees.
    fn comptime_image(
        &mut self,
        ctx: &mut Context,
        image: StaticImage<'_>,
        align: u64,
    ) -> Result<Identifier> {
        let name = self.fresh("mjcomptime")?;
        self.globals
            .push(image_global(ctx, name.clone(), image, align));
        Ok(name)
    }

    /// The compile-time memory holding `image`, which the program's views
    /// borrow, one per distinct image and alignment.
    fn borrowed_image(
        &mut self,
        ctx: &mut Context,
        image: StaticImage<'_>,
        align: u64,
    ) -> Result<Identifier> {
        let key = (image.bytes.to_vec(), image.relocations.to_vec(), align);
        if let Some(name) = self.borrowed.get(&key) {
            return Ok(name.clone());
        }
        let name = self.comptime_image(ctx, image, align)?;
        self.borrowed.insert(key, name.clone());
        Ok(name)
    }

    /// The first `<prefix>_<n>` the module does not hold.
    fn fresh(&mut self, prefix: &'static str) -> Result<Identifier> {
        let next = self.next.entry(prefix).or_default();
        loop {
            let name = format!("{prefix}_{next}");
            *next += 1;
            if self.taken.insert(name.clone()) {
                return Identifier::try_from(name.as_str());
            }
        }
    }

    /// Append the interned globals to `module`, and return whether there
    /// were any.
    fn append(self, ctx: &mut Context, module: ModuleOp) -> bool {
        let any = !self.globals.is_empty();
        for global in self.globals {
            module.append_operation(ctx, global.get_operation(), 0);
        }
        any
    }
}

/// One data constant or external call being converted, in the `llvm.func`
/// `func` named `function`, its `llvm` ops inserted before it at its
/// location.
struct Site<'a, 'r> {
    converter: &'a TypeConverter,
    thunks: &'a RefCell<Thunks>,
    pool: &'r mut ConstantPool,
    allocates: &'r mut bool,
    externs: &'r mut Externs,
    rewriter: &'r mut DialectConversionRewriter,
    loc: Location,
    function: String,
    func: Ptr<Operation>,
    op: Ptr<Operation>,
}

impl Site<'_, '_> {
    /// The `llvm` value the constant lowers to.
    fn lower(&mut self, ctx: &mut Context) -> Result<Value> {
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        let data = ConstantData::of(ctx, self.converter, self.op)
            .map_err(|what| self.refuse(ctx, &what))?;
        let ty = self.converter.ty(ctx, result)?;
        if Operation::is_op::<GlobalConstantOp>(self.op, ctx) {
            return self.global_constant(ctx, data, &ty, result);
        }
        match (self.converter.lower(ctx, &self.function, result)?, data) {
            (LowerTy::Aggregate { layout, .. }, data) => {
                let entry = Operation::get_op::<FuncOp>(self.func, ctx)
                    .and_then(|func| func.get_entry_block(ctx));
                let Some(entry) = entry else {
                    return input_err!(self.loc.clone(), "an `llvm.func` has its entry block");
                };
                let storage = entry_storage(ctx, self.rewriter, entry, layout);
                if let ConstantData::Value(value) = data {
                    let image = self.image(ctx, &value, &ty)?;
                    self.store_image(ctx, storage, &image, layout.align)?;
                }
                Ok(storage)
            }
            (LowerTy::Scalar(ScalarTy::Ptr(space)), ConstantData::Uninit) => {
                let ty = ScalarTy::Ptr(space).handle(ctx);
                let undef = UndefOp::new(ctx, ty).get_operation();
                Ok(self.push(ctx, undef))
            }
            (LowerTy::Scalar(ScalarTy::Ptr(space)), ConstantData::Value(value)) => {
                let image = self.image(ctx, &value, &ty)?;
                let address = match image.relocations.as_slice() {
                    [] => {
                        let null = ZeroOp::new(ctx, pointer(ctx)).get_operation();
                        self.push(ctx, null)
                    }
                    [relocation] if relocation.offset == 0 => {
                        self.relocation_address(ctx, relocation)?
                    }
                    _ => {
                        return Err(self.refuse(ctx, "whose pointer holds more than one address"));
                    }
                };
                Ok(self.in_space(ctx, address, space))
            }
            _ => Err(self.refuse(ctx, "whose value `lower-pop-to-llvm` converts")),
        }
    }

    /// `pop.global_constant`: the address of a read-only global holding
    /// the closed value's image at the element type of the result's
    /// `!kgen.pointer`.
    fn global_constant(
        &mut self,
        ctx: &mut Context,
        data: ConstantData,
        ty: &Ty,
        result: TypeHandle,
    ) -> Result<Value> {
        let ConstantData::Value(value) = data else {
            return Err(self.refuse(ctx, "whose value is uninitialized memory"));
        };
        let Some((element, _)) = ty.kind().address_parts() else {
            return Err(self.refuse(ctx, "whose result is no `!kgen.pointer`"));
        };
        let image = self.image(ctx, &value, element)?;
        let align = self
            .converter
            .layout()
            .layout_of(element)
            .map_err(|error| {
                self.refuse(ctx, &format!("whose element does not lay out ({error})"))
            })?
            .align;
        let symbol = self.image_symbol(ctx, &image, align, ConstantPool::intern_image)?;
        let address = self.address_of(ctx, symbol);
        match self.converter.lower(ctx, &self.function, result)? {
            LowerTy::Scalar(ScalarTy::Ptr(space)) => Ok(self.in_space(ctx, address, space)),
            _ => Ok(address),
        }
    }

    /// The image of `value` at `ty`, or the constant's refusal.
    fn image(&self, ctx: &Context, value: &CtValue, ty: &Ty) -> Result<Image> {
        materialized(self.converter, value, ty).map_err(|what| self.refuse(ctx, &what))
    }

    /// Write `image` at `address`: its bytes and every address a symbol
    /// holds copied from its interned constant, then each address into
    /// owned memory, or past a symbol's start, stored over it.
    fn store_image(
        &mut self,
        ctx: &mut Context,
        address: Value,
        image: &Image,
        align: u64,
    ) -> Result<()> {
        let mut fixed = Vec::new();
        let mut patched = Vec::new();
        for relocation in &image.relocations {
            match &relocation.target {
                target if !has_symbol(target) => patched.push(relocation),
                _ if relocation.addend != 0 => patched.push(relocation),
                target => fixed.push((relocation.offset, self.relocation_symbol(ctx, target)?)),
            }
        }
        let pointer_size = self.converter.layout().target.triple.pointer_size();
        let global = self.pool.intern_image(
            ctx,
            StaticImage {
                bytes: &image.bytes,
                relocations: &fixed,
                pointer_size,
            },
            align,
        )?;
        let source = self.address_of(ctx, global);
        let size = image.bytes.len() as u64;
        mem_copy(ctx, self.rewriter, &self.loc, address, source, size);
        for relocation in patched {
            let target = self.relocation_address(ctx, relocation)?;
            let slot = byte_offset(ctx, self.rewriter, &self.loc, address, relocation.offset);
            let store = StoreOp::new(ctx, target, slot).get_operation();
            insert(ctx, self.rewriter, store, &self.loc);
        }
        Ok(())
    }

    /// The address `relocation` holds, `addend` bytes into its target: a
    /// symbol's, or a fresh allocation its image writes, which the program
    /// owns.
    fn relocation_address(&mut self, ctx: &mut Context, relocation: &Relocation) -> Result<Value> {
        let base = match &relocation.target {
            Target::Memory { image, align, .. } if !has_symbol(&relocation.target) => {
                let size = integer(ctx, self.rewriter, &self.loc, 64, image.bytes.len() as u64);
                let alignment = integer(ctx, self.rewriter, &self.loc, 64, *align);
                let call = CallOp::new(
                    ctx,
                    CallOpCallable::Direct(Identifier::try_from(ALLOC)?),
                    runtime_type(ctx, ALLOC),
                    vec![size, alignment],
                );
                let memory = self.push(ctx, call.get_operation());
                *self.allocates = true;
                self.store_image(ctx, memory, image, *align)?;
                memory
            }
            target => {
                let symbol = self.relocation_symbol(ctx, target)?;
                self.address_of(ctx, symbol)
            }
        };
        Ok(match relocation.addend {
            0 => base,
            addend => {
                let addend = integer(ctx, self.rewriter, &self.loc, 64, addend as u64);
                let byte = ScalarTy::Sized(Dtype::UInt8).handle(ctx);
                let gep = GetElementPtrOp::new(ctx, base, vec![GepIndex::Value(addend)], byte);
                self.push(ctx, gep.get_operation())
            }
        })
    }

    /// The global `intern` makes of `image`, with every address a
    /// symbol's. An address past a symbol's start has no such form.
    fn image_symbol(
        &mut self,
        ctx: &mut Context,
        image: &Image,
        align: u64,
        intern: InternImage,
    ) -> Result<Identifier> {
        let mut relocations = Vec::with_capacity(image.relocations.len());
        for relocation in &image.relocations {
            if relocation.addend != 0 {
                return Err(self.refuse(ctx, "whose static image addresses past a symbol's start"));
            }
            let symbol = self.relocation_symbol(ctx, &relocation.target)?;
            relocations.push((relocation.offset, symbol));
        }
        let image = StaticImage {
            bytes: &image.bytes,
            relocations: &relocations,
            pointer_size: self.converter.layout().target.triple.pointer_size(),
        };
        intern(self.pool, ctx, image, align)
    }

    /// The symbol a relocation's target is: interned text, the `invoke`
    /// thunk of a function's value, or the global holding compile-time
    /// or borrowed memory. Owned memory is a fresh allocation, never a
    /// symbol.
    fn relocation_symbol(&mut self, ctx: &mut Context, target: &Target) -> Result<Identifier> {
        match target {
            Target::Text(bytes) => self.pool.intern_string(ctx, bytes),
            Target::Comptime { image, align } => {
                self.image_symbol(ctx, image, *align, ConstantPool::comptime_image)
            }
            Target::Memory { image, align, .. } if has_symbol(target) => {
                self.image_symbol(ctx, image, *align, ConstantPool::borrowed_image)
            }
            Target::Function(symbol) => {
                let thunk = self.thunks.borrow_mut().ensure(ctx, symbol, 0)?;
                thunk.map_or_else(
                    || {
                        Err(self.refuse(
                            ctx,
                            &format!(
                                "a value of the function `{symbol}`, which the module defines no `kgen.func` for"
                            ),
                        ))
                    },
                    Ok,
                )
            }
            Target::Memory { .. } => {
                Err(self.refuse(ctx, "whose static image addresses owned memory"))
            }
        }
    }

    /// The address of the global `symbol`.
    fn address_of(&mut self, ctx: &mut Context, symbol: Identifier) -> Value {
        let address = AddressOfOp::new(ctx, symbol, 0).get_operation();
        self.push(ctx, address)
    }

    /// The generic-space `address` in the address space `space`.
    fn in_space(&mut self, ctx: &mut Context, address: Value, space: u32) -> Value {
        if space == 0 {
            return address;
        }
        let ty = ScalarTy::Ptr(space).handle(ctx);
        let cast = AddrSpaceCastOp::new(ctx, address, ty).get_operation();
        self.push(ctx, cast)
    }

    /// Insert `op` and return its one result.
    fn push(&mut self, ctx: &Context, op: Ptr<Operation>) -> Value {
        insert(ctx, self.rewriter, op, &self.loc);
        op.deref(ctx).get_result(0)
    }

    /// The refusal of the op, `what` saying why.
    fn refuse(&self, ctx: &Context, what: &str) -> pliron::result::Error {
        let name = op_name(ctx, self.op);
        carried(
            self.loc.clone(),
            PlironError {
                function: Some(self.function.clone()),
                kind: PlironErrorKind::Unsupported {
                    construct: format!("`{name}` in `{}`, {what}", self.function),
                },
                location: None,
            },
        )
    }
}
