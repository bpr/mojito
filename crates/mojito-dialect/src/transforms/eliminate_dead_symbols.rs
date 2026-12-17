//! `eliminate-dead-symbols`, upstream's `EliminateDeadSymbols`, over the
//! elaborator's output: every `kgen.func` and `lit.struct_decl` no live
//! symbol names goes.
//!
//! Upstream follows the symbol uses of each live symbol from the exported
//! ones (`getUsedSymbols`), an `AttrTypeWalker` visiting every attribute
//! and type an op holds. Pliron has no such walker, so each type,
//! constant, and declaration is read as the MIR value it stands for and
//! searched by MIR's [`SymbolTable`], each once
//! (`docs/notes/dialect-lowering.md`, "Passes before the lowering").
//!
//! Only the run after elaboration is here, where every call names its
//! callee: a body holds no drop, move, method call, or witness call
//! (`mojito_mir`'s `verify_concrete`), and a declaration is nested in
//! none.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::utils::table::HSet;

use mojito_checked::declaration::StructDeclaration;
use mojito_common::timing;
use mojito_mir::mir::{MODULE_INITIALIZER, SymbolTable, relocated_types};
use mojito_types::types::Ty;

use crate::export::export_function_declaration;
use crate::kgen::call::{CallIndirectOp, CallOp, callee_symbol};
use crate::kgen::constant::{Constant, ParamConstantOp, export_constant};
use crate::kgen::func::export_generator;
use crate::kgen::ops::{FuncOp, Signature};
use crate::kgen::param::ParamKey;
use crate::kgen::pog::OptionalType;
use crate::kgen::types::GeneratorType;
use crate::kgen::variant::VariantCreateOp;
use crate::lit::structs::{StructDeclOp, export_struct};
use crate::mojito::call::{OptionalParam, PayloadParamArg, name_of};
use crate::mojito::lifecycle::ValueCopyOp;
use crate::mojito::scalar::OperatorCallOp;
use crate::mojito::{ATTR_KEY_MOJITO_STRUCT_DECL, StructDeclAttr};
use crate::pop::memory::GlobalConstantOp;
use crate::types::{ExportContext, PayloadTyArg, export_ty_args, export_type, read};

/// The pass's name, upstream's.
pub const PASS_NAME: &str = "eliminate-dead-symbols";

/// `eliminate-dead-symbols` over a `builtin.module`.
///
/// It erases each `kgen.func` and `lit.struct_decl` that neither `main`,
/// the module initializer, nor an exported symbol reaches, and each live
/// struct's member table entry for one of them. The rest keep their order.
///
/// A live function makes live every symbol its ops, its values' types, and
/// its declaration name, and the copy constructor of every struct it may
/// copy with no call naming it. A live struct makes live every symbol its
/// declaration names but its own members.
#[derive(Debug, Default, Clone)]
pub struct EliminateDeadSymbolsPass {
    exports: Vec<String>,
}

impl EliminateDeadSymbolsPass {
    /// The pass over a module exporting `exports` beside its entry roots.
    pub fn new(exports: &[String]) -> Self {
        Self {
            exports: exports.to_vec(),
        }
    }
}

impl Pass for EliminateDeadSymbolsPass {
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
        let symbols = ModuleSymbols::of(ctx, module)?;
        let live = Walk::new(ctx, &symbols).live(&self.exports)?;
        let is_live = |name: &str| live.contains(name);
        let dead: HashSet<&str> = symbols
            .functions
            .iter()
            .map(|(name, _)| name.as_str())
            .filter(|name| !is_live(name))
            .collect();
        let mut erased: Vec<Ptr<Operation>> = symbols
            .functions
            .iter()
            .filter(|(name, _)| !is_live(name))
            .map(|(_, func)| func.get_operation())
            .collect();
        timing::count("dead_functions", erased.len() as u64);
        for (name, structure) in &symbols.structs {
            if is_live(name) {
                drop_members(ctx, *structure, &dead);
            } else {
                erased.push(structure.get_operation());
            }
        }
        timing::count("dead_structs", (erased.len() - dead.len()) as u64);
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::from(!erased.is_empty());
        for op in erased {
            Operation::erase(op, ctx);
        }
        Ok(result)
    }
}

/// The symbols a module defines, by name, in its order.
struct ModuleSymbols {
    functions: Vec<(String, FuncOp)>,
    structs: Vec<(String, StructDeclOp)>,
}

impl ModuleSymbols {
    fn of(ctx: &Context, module: ModuleOp) -> Result<Self> {
        use pliron::builtin::op_interfaces::SingleBlockRegionInterface;

        let mut symbols = Self {
            functions: Vec::new(),
            structs: Vec::new(),
        };
        for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
            if let Some(func) = Operation::get_op::<FuncOp>(op, ctx) {
                symbols
                    .functions
                    .push((Signature::of(ctx, op)?.symbol, func));
            } else if let Some(structure) = Operation::get_op::<StructDeclOp>(op, ctx) {
                let Some(name) = structure.symbol(ctx) else {
                    return input_err!(
                        structure.loc(ctx),
                        "a `lit.struct_decl` carries its MIR symbol"
                    );
                };
                symbols.structs.push((name, structure));
            }
        }
        Ok(symbols)
    }
}

/// The liveness walk over a module's symbols.
struct Walk<'s, 'c> {
    ctx: &'c Context,
    params: ExportContext,
    functions: HashMap<&'s str, FuncOp>,
    structs: HashMap<&'s str, DeclaredStruct>,
    table: SymbolTable<'s>,
    /// The symbols named and not yet walked.
    pending: Vec<&'s str>,
    /// The types values of the live bodies have, each searched once.
    value_types: HSet<TypeHandle>,
    /// The types and expressions the attributes of the live bodies hold,
    /// each searched once.
    attribute_types: HSet<TypeHandle>,
    expressions: HSet<ParamKey>,
}

impl<'s, 'c> Walk<'s, 'c> {
    fn new(ctx: &'c Context, symbols: &'s ModuleSymbols) -> Self {
        let functions: HashMap<_, _> = symbols
            .functions
            .iter()
            .map(|(name, func)| (name.as_str(), *func))
            .collect();
        let structs: HashMap<_, _> = symbols
            .structs
            .iter()
            .map(|(name, op)| {
                let structure = DeclaredStruct {
                    op: *op,
                    declaration: OnceCell::new(),
                };
                (name.as_str(), structure)
            })
            .collect();
        let table = SymbolTable::new(functions.keys().chain(structs.keys()).copied());
        Self {
            ctx,
            params: ExportContext::default(),
            functions,
            structs,
            table,
            pending: Vec::new(),
            value_types: HSet::default(),
            attribute_types: HSet::default(),
            expressions: HSet::default(),
        }
    }

    /// The live functions and structs: the entry roots, `exports`, and
    /// everything they reach.
    fn live(mut self, exports: &[String]) -> Result<HashSet<&'s str>> {
        self.pending = ["main", MODULE_INITIALIZER]
            .into_iter()
            .chain(exports.iter().map(String::as_str))
            .filter_map(|root| self.functions.get_key_value(root))
            .map(|(&name, _)| name)
            .collect();
        let mut live = HashSet::new();
        while let Some(name) = self.pending.pop() {
            if !live.insert(name) {
                continue;
            }
            if let Some(&func) = self.functions.get(name) {
                self.function(func)?;
            }
            if let Some(structure) = self.structs.get(name) {
                let declaration = structure.declaration(self.ctx, &self.params)?;
                self.pending.extend(self.table.struct_uses(declaration));
            }
        }
        Ok(live)
    }

    /// Name every symbol `func` uses, in its declaration and its body.
    fn function(&mut self, func: FuncOp) -> Result<()> {
        let ctx = self.ctx;
        let op = func.get_operation();
        let signature = Signature::of(ctx, op)?;
        if let Some(declaration) = export_function_declaration(ctx, &self.params, op, &signature)? {
            self.pending.extend(self.table.uses(&declaration));
        }
        let mut copied = Vec::new();
        self.regions(op, &mut copied)?;
        if copied.is_empty() {
            return Ok(());
        }
        // A copied value's type names its struct, which is live by it, so
        // an export that fails here is reported where that struct is
        // walked.
        let (ctx, params, structs) = (self.ctx, &self.params, &self.structs);
        let declaration = |name: &str| structs.get(name)?.declaration(ctx, params).ok();
        let (reached, _) = relocated_types(copied, "__copyinit__", &declaration);
        let constructors: Vec<_> = reached
            .iter()
            .filter_map(|ty| ty.kind().as_non_simd_struct())
            .filter_map(|(name, _)| declaration(name.as_str())?.member("__copyinit__"))
            .filter_map(|constructor| self.table.lookup(constructor))
            .collect();
        self.pending.extend(constructors);
        Ok(())
    }

    /// Name every symbol the ops `op`'s regions nest use, adding to
    /// `copied` the type of each value they copy with no call naming its
    /// constructor.
    fn regions(&mut self, op: Ptr<Operation>, copied: &mut Vec<Ty>) -> Result<()> {
        let ctx = self.ctx;
        for region in op.deref(ctx).regions() {
            for block in region.deref(ctx).iter(ctx) {
                for argument in block.deref(ctx).arguments() {
                    self.value_type(argument.get_type(ctx))?;
                }
                for inner in block.deref(ctx).iter(ctx) {
                    for result in inner.deref(ctx).results() {
                        self.value_type(result.get_type(ctx))?;
                    }
                    self.operation(inner, copied)?;
                    self.regions(inner, copied)?;
                }
            }
        }
        Ok(())
    }

    /// Name every symbol the attributes of `op` hold.
    ///
    /// An op no arm names holds none: its attributes are closed scalars,
    /// strings, and enumerations. A callee's signature names only what its
    /// declaration does, which is walked as the callee's.
    fn operation(&mut self, op: Ptr<Operation>, copied: &mut Vec<Ty>) -> Result<()> {
        let ctx = self.ctx;
        if let Some(callee) = callee_symbol(ctx, op) {
            self.pending.extend(self.table.lookup(&callee.symbol));
            self.ty_args(&callee.arguments)?;
            if let Some(gap) = Operation::get_op::<CallOp>(op, ctx).and_then(|call| call.gap(ctx)) {
                self.optional_type(&gap.receiver)?;
                self.param_args(&gap.param_args)?;
            }
        } else if let Some(constant) = Operation::get_op::<ParamConstantOp>(op, ctx) {
            self.constant(constant.constant(ctx))?;
        } else if let Some(constant) = Operation::get_op::<GlobalConstantOp>(op, ctx) {
            self.constant(constant.constant(ctx))?;
        } else if let Some(gap) =
            Operation::get_op::<CallIndirectOp>(op, ctx).and_then(|call| call.gap(ctx))
        {
            if let Some(resolved) = name_of(&gap.resolved) {
                self.pending.extend(self.table.lookup(&resolved));
            }
            if let Some(generator) = read::<GeneratorType>(ctx, gap.param_decls) {
                let binders = export_generator(ctx, &self.params, &generator)?;
                self.pending.extend(self.table.uses(&binders));
            }
            self.ty_args(&gap.instantiated_args)?;
            self.optional_type(&gap.instantiated_contract)?;
            self.param_args(&gap.param_args)?;
        } else if let Some(gap) =
            Operation::get_op::<OperatorCallOp>(op, ctx).and_then(|call| call.gap(ctx))
        {
            self.pending.extend(self.table.lookup(&gap.resolved));
        } else if Operation::is_op::<ValueCopyOp>(op, ctx) {
            let copy = op.deref(ctx).get_result(0).get_type(ctx);
            copied.push(export_type(ctx, &self.params, copy)?);
        } else if Operation::is_op::<VariantCreateOp>(op, ctx) {
            let payload = op.deref(ctx).get_operand(0).get_type(ctx);
            copied.push(export_type(ctx, &self.params, payload)?);
        }
        Ok(())
    }

    fn constant(&mut self, constant: Option<Constant>) -> Result<()> {
        if let Some(constant) = constant {
            let constant = export_constant(self.ctx, &self.params, &constant)?;
            self.pending.extend(self.table.constant_uses(&constant));
        }
        Ok(())
    }

    fn value_type(&mut self, ty: TypeHandle) -> Result<()> {
        if self.value_types.insert(ty) {
            let ty = export_type(self.ctx, &self.params, ty)?;
            self.pending.extend(self.table.type_uses(&ty));
        }
        Ok(())
    }

    fn attribute_type(&mut self, ty: TypeHandle) -> Result<()> {
        if self.attribute_types.insert(ty) {
            let ty = export_type(self.ctx, &self.params, ty)?;
            self.pending.extend(self.table.uses(&ty));
        }
        Ok(())
    }

    fn optional_type(&mut self, ty: &OptionalType) -> Result<()> {
        match ty {
            OptionalType::Some(ty) => self.attribute_type(*ty),
            OptionalType::Absent => Ok(()),
        }
    }

    fn ty_args(&mut self, arguments: &[PayloadTyArg]) -> Result<()> {
        for argument in arguments {
            match argument {
                PayloadTyArg::Ty(ty) => self.attribute_type(*ty)?,
                PayloadTyArg::Val(value) => self.expression(*value)?,
                PayloadTyArg::Origin { .. } => {
                    let origin =
                        export_ty_args(self.ctx, &self.params, std::slice::from_ref(argument))?;
                    self.pending.extend(self.table.uses(&origin));
                }
            }
        }
        Ok(())
    }

    fn param_args(&mut self, arguments: &[PayloadParamArg]) -> Result<()> {
        for argument in arguments {
            if let OptionalParam::Some(expression) = argument.expr {
                self.expression(expression)?;
            }
        }
        Ok(())
    }

    fn expression(&mut self, key: ParamKey) -> Result<()> {
        if self.expressions.insert(key) {
            let expression = crate::kgen::param::export_key(self.ctx, &self.params, key)?;
            self.pending.extend(self.table.uses(&expression));
        }
        Ok(())
    }
}

/// A struct's op, and the MIR declaration it stands for once the walk
/// reads it.
struct DeclaredStruct {
    op: StructDeclOp,
    declaration: OnceCell<StructDeclaration>,
}

impl DeclaredStruct {
    fn declaration(&self, ctx: &Context, params: &ExportContext) -> Result<&StructDeclaration> {
        if let Some(declaration) = self.declaration.get() {
            return Ok(declaration);
        }
        let declaration = export_struct(ctx, params, self.op)?;
        Ok(self.declaration.get_or_init(|| declaration))
    }
}

/// Drop from the member table of `structure` each entry naming a function
/// of `dead`.
fn drop_members(ctx: &Context, structure: StructDeclOp, dead: &HashSet<&str>) {
    let op = structure.get_operation();
    let mut held = op.deref_mut(ctx);
    let Some(extra) = held
        .attributes
        .get::<StructDeclAttr>(&ATTR_KEY_MOJITO_STRUCT_DECL)
    else {
        return;
    };
    let is_dead = |symbol: &str| dead.contains(symbol);
    if !extra.members.iter().any(|entry| is_dead(&entry.symbol)) {
        return;
    }
    let mut extra = extra.clone();
    extra.members.retain(|entry| !is_dead(&entry.symbol));
    held.attributes
        .set(ATTR_KEY_MOJITO_STRUCT_DECL.clone(), extra);
}
