//! `kgen-verifier`: upstream's `KGENVerifierPass`
//! (`lib/Transforms/KGENVerifier.cpp`), over a module's `kgen.func` ops.
//!
//! Upstream runs it at the head of the pipeline after elaboration, in every
//! build. It verifies each op, and refuses a vector of a length LLVM lowers
//! none of: a parser that drops the assertions of a folded
//! `@always_inline("builtin")` function lets one through to an instance.
//!
//! The elaborator asks it of each instance it made
//! ([`KgenVerifier::function`]), so a refusal fails that instance.
//!
//! Upstream's struct type spells its fields, so its walk of a type reaches a
//! vector in one and none in an argument no field reads. A type here names
//! its struct, whose fields are its declaration's.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::operation::{Operation, verify_operation};
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::{input_err, verify_err};

use mojito_checked::declarations::field_types_in;
use mojito_types::types::{SimdWidth, Ty, TyKind, kgen_simd_slots};

use crate::kgen::module::struct_decls;
use crate::kgen::ops::FuncOp;
use crate::lifecycle_rules::StructDeclarations;
use crate::lit::structs::DeclaredStruct;
use crate::rewriter::{nested_ops, region_blocks};
use crate::types::{ExportContext, export_type};

/// The name the pass is registered under.
pub const PASS_NAME: &str = "kgen-verifier";

/// The pass over a module, changing nothing.
pub struct KgenVerifierPass;

impl Pass for KgenVerifierPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a `builtin.module`"
            );
        };
        let mut verifier = KgenVerifier::new(ctx, module)?;
        for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
            if Operation::is_op::<FuncOp>(op, ctx) {
                verifier.function(ctx, op)?;
            }
        }
        Ok(PassResult::default())
    }
}

/// The verification of each `kgen.func` a module declaring its structs holds.
pub struct KgenVerifier {
    params: ExportContext,
    /// The structs a value's type names, each instance under its own name.
    structs: HashMap<String, DeclaredStruct>,
    /// The vector each type met so far holds of a length LLVM lowers none
    /// of, as it is spelled, if it holds one.
    refused: HashMap<TypeHandle, Option<String>>,
}

impl KgenVerifier {
    /// The verification of the functions of `module`, which declares each
    /// struct instance their types name.
    ///
    /// # Errors
    ///
    /// A `lit.struct_decl` without its symbol.
    pub fn new(ctx: &Context, module: ModuleOp) -> Result<Self> {
        Ok(Self {
            structs: struct_decls(ctx, module)?
                .into_iter()
                .map(|(name, structure)| (name, DeclaredStruct::new(structure)))
                .collect(),
            params: ExportContext::default(),
            refused: HashMap::new(),
        })
    }

    /// Verify the function `func` and each op beneath it.
    ///
    /// # Errors
    ///
    /// The first vector length refused, in op order, and otherwise the first
    /// finding of an op's verifier; or a type or a struct declaration that does
    /// not export.
    pub fn function(&mut self, ctx: &Context, func: Ptr<Operation>) -> Result<()> {
        for op in std::iter::once(func).chain(nested_ops(ctx, func)) {
            self.vector_lengths(ctx, op)?;
        }
        verify_operation(func, ctx)
    }

    /// Refuse `op` when an operand, a result, or an argument of one of its
    /// blocks holds a vector of a refused length (`verifySIMDLengths`).
    fn vector_lengths(&mut self, ctx: &Context, op: Ptr<Operation>) -> Result<()> {
        let mut types: Vec<TypeHandle> = {
            let operation = op.deref(ctx);
            let operands = operation.operands().map(|operand| operand.get_type(ctx));
            let results = operation.results().map(|result| result.get_type(ctx));
            operands.chain(results).collect()
        };
        for block in region_blocks(ctx, op) {
            types.extend(
                block
                    .deref(ctx)
                    .arguments()
                    .map(|value| value.get_type(ctx)),
            );
        }
        for ty in types {
            if !self.refused.contains_key(&ty) {
                let refused = self.refused(ctx, ty)?;
                self.refused.insert(ty, refused);
            }
            if let Some(Some(vector)) = self.refused.get(&ty) {
                return verify_err!(
                    op.deref(ctx).loc(),
                    "SIMD vector length must be a power of two between 1 and 2^15, found '{vector}'"
                );
            }
        }
        Ok(())
    }

    /// The vector of a refused length `ty` holds ([`refused_vector`]).
    fn refused(&self, ctx: &Context, ty: TypeHandle) -> Result<Option<String>> {
        let unread = RefCell::new(None);
        let structure = |name: &str| {
            let structure = self.structs.get(name)?;
            structure
                .declaration(ctx, &self.params)
                .map_err(|error| unread.replace(Some(error)))
                .ok()
        };
        let exported = export_type(ctx, &self.params, ty)?;
        let refused = refused_vector(&exported, &structure, &mut HashSet::new());
        unread.into_inner().map_or(Ok(refused), Err)
    }
}

/// The longest vector LLVM lowers: `SelectionDAG`'s operand limit.
const MAX_SIMD_LENGTH: i64 = 1 << 15;

/// The first vector a value of `ty` holds, or points to, whose length LLVM
/// lowers none of, as upstream spells it. `walked` holds each struct type
/// met, since a struct may point to itself.
fn refused_vector(
    ty: &Ty,
    structs: &StructDeclarations<'_>,
    walked: &mut HashSet<Ty>,
) -> Option<String> {
    let kind = ty.kind();
    if let Some((dtype, width)) = kind.as_simd().or_else(|| kgen_simd_slots(kind)) {
        let lane = dtype.known().map_or_else(
            || dtype.to_string(),
            |dtype| dtype.kgen_mnemonic().to_string(),
        );
        return refused_length(&width).map(|width| format!("!kgen.simd<{width}, {lane}>"));
    }
    if let Some((element, _)) = kind.address_parts() {
        return refused_vector(element, structs, walked);
    }
    match kind {
        TyKind::KgenAddressSimd { width } => {
            refused_length(width).map(|width| format!("!kgen.simd<{width}, address>"))
        }
        TyKind::PopArray { element, .. } => refused_vector(element, structs, walked),
        TyKind::Tuple(elements)
        | TyKind::RuntimePack(elements)
        | TyKind::Variant(elements)
        | TyKind::LitRefPack { elements, .. } => elements
            .iter()
            .find_map(|element| refused_vector(element, structs, walked)),
        TyKind::Func(func) => func
            .params
            .iter()
            .chain(&func.variadic)
            .chain(&func.kw_variadic)
            .chain([&func.ret])
            .chain(&func.error)
            .find_map(|ty| refused_vector(ty, structs, walked)),
        _ => {
            let fields = field_types_in(ty, structs)?;
            walked.insert(ty.clone()).then_some(())?;
            fields
                .iter()
                .find_map(|(_, field)| refused_vector(field, structs, walked))
        }
    }
}

/// The length `width` when it is known and LLVM lowers no vector of it.
fn refused_length(width: &SimdWidth) -> Option<i64> {
    width
        .known()
        .filter(|width| !(1..=MAX_SIMD_LENGTH).contains(width) || width.count_ones() != 1)
}
