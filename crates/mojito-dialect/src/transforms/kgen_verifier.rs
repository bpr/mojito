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

use std::collections::{HashMap, HashSet};

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::operation::{Operation, verify_operation};
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::{input_err, verify_err};

use crate::kgen::ops::FuncOp;
use crate::kgen::param::domain::{known_dtype, known_width, vector};
use crate::kgen::param::spelled_param;
use crate::kgen::types::{FuncType, SimdDtypeSlot, SimdType, StructType, VariantType};
use crate::lit::type_decl_info::TypeDeclInfo;
use crate::lit::types::RefPackType;
use crate::mojito::RuntimePackType;
use crate::pop::memory::address_element;
use crate::pop::types::ArrayType;
use crate::rewriter::{nested_ops, region_blocks};
use crate::types::dyn_cast;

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
    info: TypeDeclInfo,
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
    /// As [`TypeDeclInfo::of`].
    pub fn new(ctx: &Context, module: ModuleOp) -> Result<Self> {
        Ok(Self {
            info: TypeDeclInfo::of(ctx, module)?,
            refused: HashMap::new(),
        })
    }

    /// Verify the function `func` and each op beneath it.
    ///
    /// # Errors
    ///
    /// The first vector length refused, in op order, and otherwise the first
    /// finding of an op's verifier.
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
                let refused = refused_vector(ctx, ty, &self.info, &mut HashSet::new());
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
}

/// The longest vector LLVM lowers: `SelectionDAG`'s operand limit.
const MAX_SIMD_LENGTH: i64 = 1 << 15;

/// The first vector a value of `ty` holds, or points to, whose length LLVM
/// lowers none of, as upstream spells it. `walked` holds each struct type
/// met, since a struct may point to itself.
fn refused_vector(
    ctx: &Context,
    ty: TypeHandle,
    info: &TypeDeclInfo,
    walked: &mut HashSet<TypeHandle>,
) -> Option<String> {
    let storage = dyn_cast::<SimdType>(ctx, ty).map(|storage| storage.clone());
    if let Some(vector) = storage.or_else(|| vector(ctx, ty)) {
        return refused_length(ctx, &vector).map(|width| {
            let lane = match &vector.dtype {
                SimdDtypeSlot::Address => "address".to_string(),
                SimdDtypeSlot::Known(dtype) => dtype.0.kgen_mnemonic().to_string(),
                SimdDtypeSlot::Expr(dtype) => known_dtype(ctx, &vector).map_or_else(
                    || spelled_param(ctx, *dtype),
                    |dtype| dtype.kgen_mnemonic().to_string(),
                ),
            };
            format!("!kgen.simd<{width}, {lane}>")
        });
    }
    if let Some(element) = address_element(ctx, ty) {
        return refused_vector(ctx, element, info, walked);
    }
    let held = if let Some(array) = dyn_cast::<ArrayType>(ctx, ty) {
        vec![array.element]
    } else if let Some(elements) = dyn_cast::<StructType>(ctx, ty) {
        elements.0.clone()
    } else if let Some(elements) = dyn_cast::<RuntimePackType>(ctx, ty) {
        elements.0.clone()
    } else if let Some(alternatives) = dyn_cast::<VariantType>(ctx, ty) {
        alternatives.0.clone()
    } else if let Some(pack) = dyn_cast::<RefPackType>(ctx, ty) {
        pack.elements.clone()
    } else if let Some(func) = dyn_cast::<FuncType>(ctx, ty) {
        let values = dyn_cast::<FunctionType>(ctx, func.values)?;
        [values.arg_types(), values.res_types()].concat()
    } else {
        let fields = info.field_types(ctx, ty)?;
        walked.insert(ty).then_some(())?;
        fields.into_iter().map(|(_, field)| field).collect()
    };
    held.into_iter()
        .find_map(|ty| refused_vector(ctx, ty, info, walked))
}

/// The length of `vector` when it is known and LLVM lowers no vector of it.
fn refused_length(ctx: &Context, vector: &SimdType) -> Option<i64> {
    known_width(ctx, vector)
        .filter(|width| !(1..=MAX_SIMD_LENGTH).contains(width) || width.count_ones() != 1)
}
