//! The symbols a concrete program's ops use, as MLIR's
//! `SymbolTable::getSymbolUses` and upstream's `AttrTypeWalker` find them
//! by visiting every attribute and type an op holds.
//!
//! Pliron has no walker over a type's parts, so each type, constant, and
//! declaration is read as the value it stands for and searched by
//! [`SymbolTable`], each once: a pass here asks which symbols something
//! uses, not how often (`docs/notes/dialect-lowering.md`, "Passes before
//! the lowering").
//!
//! A program the elaborator left ([`SymbolUses::function`]) names each
//! call's callee: a body holds no drop, move, method call, or witness call
//! (`mojito_mir`'s `verify_concrete`), and a declaration is nested in
//! none. A generator ([`SymbolUses::generator`]) is read by every part of
//! its ops' attributes instead ([`crate::attr_type_walker`]).

use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::input_err;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::uniqued_any::Uniqued;
use pliron::utils::table::HSet;

use mojito_checked::declaration::{FunctionDeclaration, StructDeclaration, TraitDeclaration};
use mojito_ir::Const;
use mojito_ir::symbol_table::SymbolTable;
use mojito_types::types::Ty;

use crate::attr_type_walker::{AttrPart, attribute_parts};
use crate::export::export_function_declaration;
use crate::kgen::call::{ATTR_KEY_CALLEE, CallIndirectOp, CallOp, FuncSymbolAttr, callee_symbol};
use crate::kgen::conformance::ATTR_KEY_VALUE;
use crate::kgen::constant::{Constant, ConstantAttr, ParamConstantOp, export_constant};
use crate::kgen::func::export_generator;
use crate::kgen::ops::{FuncOp, Signature};
use crate::kgen::param::value::PayloadValue;
use crate::kgen::param::{ParamAttr, ParamKey, ParamPayload, PayloadNode};
use crate::kgen::pog::OptionalType;
use crate::kgen::types::GeneratorType;
use crate::kgen::variant::VariantCreateOp;
use crate::lit::structs::StructDeclOp;
use crate::lit::traits::TraitDeclOp;
use crate::mojito::OptionalName;
use crate::mojito::aggregate::ClosureMakeOp;
use crate::mojito::call::{ATTR_KEY_MOJITO_CALL_INDIRECT, OptionalParam, PayloadParamArg, name_of};
use crate::mojito::constant::PayloadConstForm;
use crate::mojito::lifecycle::ValueCopyOp;
use crate::mojito::scalar::{ATTR_KEY_MOJITO_OPERATOR_CALL, OperatorCallOp};
use crate::mojito::variant::ATTR_KEY_MOJITO_CONSTRUCTOR;
use crate::pop::memory::GlobalConstantOp;
use crate::rewriter::{arguments, nested_ops, region_blocks};
use crate::transforms::callee_reads::op_values;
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

/// Rewrite, through `replace`, each reference an op nested in `op` holds,
/// MLIR's `SymbolTable::replaceAllSymbolUses` over the references an op
/// holds directly: a `kgen.call`'s and a `mojito.closure_make`'s callee, a
/// variant op's constructor, a `kgen.param_constant`'s function, and an
/// operator call's or indirect call's resolved method. `replace` answers a
/// symbol's new name, if it has one. Returns whether one was rewritten.
///
/// [`SymbolUses`] reads each of these as a call or in
/// [`SymbolUses::referenced`], and every other use in
/// [`SymbolUses::named`].
pub fn replace_symbol_uses(
    ctx: &Context,
    op: Ptr<Operation>,
    replace: &mut dyn FnMut(&str) -> Option<String>,
) -> bool {
    let mut changed = false;
    for region in op.deref(ctx).regions() {
        for block in region.deref(ctx).iter(ctx) {
            for inner in block.deref(ctx).iter(ctx) {
                changed |= replace_held(ctx, inner, replace);
                changed |= replace_symbol_uses(ctx, inner, replace);
            }
        }
    }
    changed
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
    /// The symbols an op other than a `kgen.call` holds as a reference
    /// [`replace_symbol_uses`] rewrites: a closure's function, a variant's
    /// constructor, a function constant's function, and an operator's or
    /// indirect call's resolved method.
    pub referenced: Vec<&'s str>,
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
            referenced: Vec::new(),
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

    /// Read the generator or function op `op` of a module before
    /// elaboration, so declared: every symbol its declaration, its ops'
    /// attributes, and its values' types name, each in
    /// [`Self::named`], since a generic body's calls are resolved later.
    pub fn generator(
        &mut self,
        op: Ptr<Operation>,
        declaration: Option<&FunctionDeclaration>,
    ) -> Result<()> {
        let ctx = self.ctx;
        if let Some(declaration) = declaration {
            self.named.extend(self.table.uses(declaration));
        }
        for block in region_blocks(ctx, op) {
            for argument in arguments(ctx, block) {
                self.value_type(argument.get_type(ctx))?;
            }
        }
        for inner in nested_ops(ctx, op) {
            for part in attribute_parts(ctx, &self.params, inner)? {
                self.named.extend(match &part {
                    AttrPart::Constant(constant) => self.table.constant_uses(constant),
                    part => self.table.uses(part),
                });
            }
            for value in op_values(ctx, inner) {
                self.value_type(value.get_type(ctx))?;
            }
        }
        Ok(())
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
                self.referenced.extend(symbol);
            }
        } else if let Some(constant) = Operation::get_op::<ParamConstantOp>(op, ctx) {
            self.constant(constant.constant(ctx), true)?;
        } else if let Some(constant) = Operation::get_op::<GlobalConstantOp>(op, ctx) {
            self.constant(constant.constant(ctx), false)?;
        } else if let Some(gap) =
            Operation::get_op::<CallIndirectOp>(op, ctx).and_then(|call| call.gap(ctx))
        {
            if let Some(resolved) = name_of(&gap.resolved) {
                self.referenced.extend(self.table.lookup(&resolved));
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
            self.referenced.extend(self.table.lookup(&gap.resolved));
        } else if Operation::is_op::<ValueCopyOp>(op, ctx) {
            let copy = op.deref(ctx).get_result(0).get_type(ctx);
            self.copied.push(export_type(ctx, &self.params, copy)?);
        } else if Operation::is_op::<VariantCreateOp>(op, ctx) {
            let payload = op.deref(ctx).get_operand(0).get_type(ctx);
            self.copied.push(export_type(ctx, &self.params, payload)?);
        }
        Ok(())
    }

    /// Read `constant`, whose function, when `referenced` and it is a
    /// function constant, is a reference [`replace_symbol_uses`] rewrites.
    fn constant(&mut self, constant: Option<Constant>, referenced: bool) -> Result<()> {
        let Some(constant) = constant else {
            return Ok(());
        };
        let constant = export_constant(self.ctx, &self.params, &constant)?;
        let mut uses = self.table.constant_uses(&constant);
        let function = match &constant {
            Const::Function(function) | Const::FunctionInstance { function, .. } if referenced => {
                self.table.lookup(function.as_str())
            }
            _ => None,
        };
        if let Some(at) = function.and_then(|function| uses.iter().position(|&s| s == function)) {
            self.referenced.push(uses.swap_remove(at));
        }
        self.named.append(&mut uses);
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

/// [`replace_symbol_uses`] over the references `op` itself holds.
fn replace_held(
    ctx: &Context,
    op: Ptr<Operation>,
    replace: &mut dyn FnMut(&str) -> Option<String>,
) -> bool {
    let mut changed = false;
    if Operation::is_op::<CallOp>(op, ctx) || Operation::is_op::<ClosureMakeOp>(op, ctx) {
        changed |= replace_function(ctx, op, &ATTR_KEY_CALLEE, replace);
    }
    changed |= replace_function(ctx, op, &ATTR_KEY_MOJITO_CONSTRUCTOR, replace);
    if let Some(constant) = Operation::get_op::<ParamConstantOp>(op, ctx) {
        changed |= replace_constant(ctx, constant, replace);
    } else if let Some(mut gap) =
        Operation::get_op::<CallIndirectOp>(op, ctx).and_then(|call| call.gap(ctx))
        && let Some(resolved) = name_of(&gap.resolved).and_then(|name| replace(&name))
    {
        gap.resolved = OptionalName::Some(resolved);
        let attributes = &mut op.deref_mut(ctx).attributes;
        attributes.set(ATTR_KEY_MOJITO_CALL_INDIRECT.clone(), gap);
        changed = true;
    } else if let Some(mut gap) =
        Operation::get_op::<OperatorCallOp>(op, ctx).and_then(|call| call.gap(ctx))
        && let Some(resolved) = replace(&gap.resolved)
    {
        gap.resolved = resolved;
        let attributes = &mut op.deref_mut(ctx).attributes;
        attributes.set(ATTR_KEY_MOJITO_OPERATOR_CALL.clone(), gap);
        changed = true;
    }
    changed
}

/// Rewrite the function the `#kgen.func.symbol` `op` holds under `key`
/// names, when `replace` answers one.
fn replace_function(
    ctx: &Context,
    op: Ptr<Operation>,
    key: &Identifier,
    replace: &mut dyn FnMut(&str) -> Option<String>,
) -> bool {
    let held = op.deref(ctx).attributes.get::<FuncSymbolAttr>(key).cloned();
    let Some(mut function) = held else {
        return false;
    };
    let Some(symbol) = replace(&function.symbol) else {
        return false;
    };
    function.symbol = symbol;
    op.deref_mut(ctx).attributes.set(key.clone(), function);
    true
}

/// Rewrite the function `constant` holds when it is a function constant,
/// MIR's `Const::Function` or `Const::FunctionInstance`, and `replace`
/// answers one.
fn replace_constant(
    ctx: &Context,
    constant: ParamConstantOp,
    replace: &mut dyn FnMut(&str) -> Option<String>,
) -> bool {
    let Some(Constant {
        value: ConstantAttr::Param(attr),
        form,
    }) = constant.constant(ctx)
    else {
        return false;
    };
    if !matches!(
        form.map(|form| form.0),
        None | Some(PayloadConstForm::FunctionInstance(_))
    ) {
        return false;
    }
    let payload = attr.payload(ctx).clone();
    let PayloadNode::Constant(PayloadValue::FuncSymbol { symbol, arguments }) = payload.node else {
        return false;
    };
    let Some(symbol) = replace(&symbol) else {
        return false;
    };
    let node = PayloadNode::Constant(PayloadValue::FuncSymbol { symbol, arguments });
    let value = ParamAttr(Uniqued::new(
        ctx,
        ParamPayload {
            ty: payload.ty,
            node,
        },
    ));
    let op = constant.get_operation();
    op.deref_mut(ctx)
        .attributes
        .set(ATTR_KEY_VALUE.clone(), value);
    true
}

#[cfg(test)]
mod tests;
