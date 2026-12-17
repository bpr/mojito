//! The symbols a concrete program's ops use, as MLIR's
//! `SymbolTable::getSymbolUses` and upstream's `AttrTypeWalker` find them
//! by visiting every attribute and type an op holds.
//!
//! Pliron has no such walker, so each type, constant, and declaration is
//! read as the MIR value it stands for and searched by MIR's
//! [`SymbolTable`], each once: a pass here asks which symbols something
//! uses, not how often (`docs/notes/dialect-lowering.md`, "Passes before
//! the lowering").
//!
//! Only a program the elaborator left is read, where every call names its
//! callee: a body holds no drop, move, method call, or witness call
//! (`mojito_mir`'s `verify_concrete`), and a declaration is nested in
//! none.

use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::utils::table::HSet;

use mojito_checked::declaration::{StructDeclaration, TraitDeclaration};
use mojito_mir::mir::SymbolTable;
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
use crate::lit::structs::StructDeclOp;
use crate::lit::traits::TraitDeclOp;
use crate::mojito::call::{OptionalParam, PayloadParamArg, name_of};
use crate::mojito::lifecycle::ValueCopyOp;
use crate::mojito::scalar::OperatorCallOp;
use crate::pop::memory::GlobalConstantOp;
use crate::types::{ExportContext, PayloadTyArg, export_ty_args, export_type, read};

/// The symbols a module defines, by name, in its order, and the traits it
/// declares.
pub struct ModuleSymbols {
    pub functions: Vec<(String, FuncOp)>,
    pub structs: Vec<(String, StructDeclOp)>,
    pub traits: Vec<TraitDeclOp>,
}

impl ModuleSymbols {
    pub fn of(ctx: &Context, module: ModuleOp) -> Result<Self> {
        use pliron::builtin::op_interfaces::SingleBlockRegionInterface;

        let mut symbols = Self {
            functions: Vec::new(),
            structs: Vec::new(),
            traits: Vec::new(),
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
            } else {
                symbols
                    .traits
                    .extend(Operation::get_op::<TraitDeclOp>(op, ctx));
            }
        }
        Ok(symbols)
    }
}

/// The uses found of a table's symbols, by the ops and declarations read
/// so far. A reader takes what it has read from the lists.
pub struct SymbolUses<'s, 'c> {
    ctx: &'c Context,
    /// The expressions the declarations and types read hold.
    pub params: ExportContext,
    table: SymbolTable<'s>,
    /// Each `kgen.call` read, with the symbol it calls.
    pub calls: Vec<(&'s str, CallOp)>,
    /// The symbols anything else names, a call's compile-time arguments
    /// among them.
    pub named: Vec<&'s str>,
    /// The type of each value copied with no call naming its constructor.
    pub copied: Vec<Ty>,
    /// The types values have, each searched once.
    value_types: HSet<TypeHandle>,
    /// The types and expressions attributes hold, each searched once.
    attribute_types: HSet<TypeHandle>,
    expressions: HSet<ParamKey>,
}

impl<'s, 'c> SymbolUses<'s, 'c> {
    /// No use yet of the symbols `names`.
    pub fn new(ctx: &'c Context, names: impl IntoIterator<Item = &'s str>) -> Self {
        Self {
            ctx,
            params: ExportContext::default(),
            table: SymbolTable::new(names),
            calls: Vec::new(),
            named: Vec::new(),
            copied: Vec::new(),
            value_types: HSet::default(),
            attribute_types: HSet::default(),
            expressions: HSet::default(),
        }
    }

    /// The table's symbol `name`, when it holds one.
    pub fn lookup(&self, name: &str) -> Option<&'s str> {
        self.table.lookup(name)
    }

    /// Read `func`, its declaration and its body.
    pub fn function(&mut self, func: FuncOp) -> Result<()> {
        let ctx = self.ctx;
        let op = func.get_operation();
        let signature = Signature::of(ctx, op)?;
        if let Some(declaration) = export_function_declaration(ctx, &self.params, op, &signature)? {
            self.named.extend(self.table.uses(&declaration));
        }
        self.regions(op)
    }

    /// Read the struct `declaration`, its member table included.
    pub fn structure(&mut self, declaration: &StructDeclaration) {
        self.named.extend(self.table.struct_uses(declaration));
    }

    /// Read the trait `declaration`.
    pub fn trait_declaration(&mut self, declaration: &TraitDeclaration) {
        self.named.extend(self.table.uses(declaration));
    }

    /// Read the ops `op`'s regions nest, and the types of their values.
    fn regions(&mut self, op: Ptr<Operation>) -> Result<()> {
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
                    self.operation(inner)?;
                    self.regions(inner)?;
                }
            }
        }
        Ok(())
    }

    /// Read the attributes of `op`.
    ///
    /// An op no arm names holds none: its attributes are closed scalars,
    /// strings, and enumerations. A callee's signature names only what its
    /// declaration does, which is walked as the callee's.
    fn operation(&mut self, op: Ptr<Operation>) -> Result<()> {
        let ctx = self.ctx;
        if let Some(callee) = callee_symbol(ctx, op) {
            let symbol = self.table.lookup(&callee.symbol);
            self.ty_args(&callee.arguments)?;
            if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
                self.calls.extend(symbol.map(|symbol| (symbol, call)));
                if let Some(gap) = call.gap(ctx) {
                    self.optional_type(&gap.receiver)?;
                    self.param_args(&gap.param_args)?;
                }
            } else {
                self.named.extend(symbol);
            }
        } else if let Some(constant) = Operation::get_op::<ParamConstantOp>(op, ctx) {
            self.constant(constant.constant(ctx))?;
        } else if let Some(constant) = Operation::get_op::<GlobalConstantOp>(op, ctx) {
            self.constant(constant.constant(ctx))?;
        } else if let Some(gap) =
            Operation::get_op::<CallIndirectOp>(op, ctx).and_then(|call| call.gap(ctx))
        {
            if let Some(resolved) = name_of(&gap.resolved) {
                self.named.extend(self.table.lookup(&resolved));
            }
            if let Some(generator) = read::<GeneratorType>(ctx, gap.param_decls) {
                let binders = export_generator(ctx, &self.params, &generator)?;
                self.named.extend(self.table.uses(&binders));
            }
            self.ty_args(&gap.instantiated_args)?;
            self.optional_type(&gap.instantiated_contract)?;
            self.param_args(&gap.param_args)?;
        } else if let Some(gap) =
            Operation::get_op::<OperatorCallOp>(op, ctx).and_then(|call| call.gap(ctx))
        {
            self.named.extend(self.table.lookup(&gap.resolved));
        } else if Operation::is_op::<ValueCopyOp>(op, ctx) {
            let copy = op.deref(ctx).get_result(0).get_type(ctx);
            self.copied.push(export_type(ctx, &self.params, copy)?);
        } else if Operation::is_op::<VariantCreateOp>(op, ctx) {
            let payload = op.deref(ctx).get_operand(0).get_type(ctx);
            self.copied.push(export_type(ctx, &self.params, payload)?);
        }
        Ok(())
    }

    fn constant(&mut self, constant: Option<Constant>) -> Result<()> {
        if let Some(constant) = constant {
            let constant = export_constant(self.ctx, &self.params, &constant)?;
            self.named.extend(self.table.constant_uses(&constant));
        }
        Ok(())
    }

    fn value_type(&mut self, ty: TypeHandle) -> Result<()> {
        if self.value_types.insert(ty) {
            let ty = export_type(self.ctx, &self.params, ty)?;
            self.named.extend(self.table.type_uses(&ty));
        }
        Ok(())
    }

    fn attribute_type(&mut self, ty: TypeHandle) -> Result<()> {
        if self.attribute_types.insert(ty) {
            let ty = export_type(self.ctx, &self.params, ty)?;
            self.named.extend(self.table.uses(&ty));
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
                    self.named.extend(self.table.uses(&origin));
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
            self.named.extend(self.table.uses(&expression));
        }
        Ok(())
    }
}
