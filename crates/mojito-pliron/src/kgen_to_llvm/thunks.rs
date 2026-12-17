//! The `invoke` thunks of the function values the lowering through the
//! dialects builds, which its passes share.
//!
//! A function value, a `mojito.closure_make` or a constant of a
//! `#kgen.func.symbol`, is the two-word `{ invoke, env }` callable whose
//! `invoke` is a thunk adapting its function to the uniform indirect-call
//! ABI, as the MIR lowering's `ModuleShared::ensure_thunk` builds it
//! ([`thunk_function`]). `lower-kgen-to-llvm` records every function's
//! native signature here as it computes them, and the passes after it
//! intern a thunk by the function's MIR symbol. The thunks are named
//! `mjthunk_<n>`, as the MIR lowering names them, outside the `mj_`
//! mangle image, and join the module at the end of the pass that interned
//! them.

use std::collections::HashMap;

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::identifier::Identifier;
use pliron::op::Op;
use pliron::result::Result;
use pliron_llvm::ops::FuncOp;

use crate::lower::{FnSignature, thunk_function};

/// The native signature of each function and the thunks interned so far.
#[derive(Default)]
pub struct Thunks {
    signatures: HashMap<String, FnSignature>,
    interned: HashMap<(String, usize), Identifier>,
    functions: Vec<FuncOp>,
}

impl Thunks {
    /// Record `signature`, the native signature of the function `symbol`.
    pub fn record(&mut self, symbol: String, signature: FnSignature) {
        self.signatures.insert(symbol, signature);
    }

    /// The native signature of the function `symbol`, if the module
    /// defines it.
    pub fn signature(&self, symbol: &str) -> Option<&FnSignature> {
        self.signatures.get(symbol)
    }

    /// The thunk of the function `symbol` over `captures` leading capture
    /// parameters, interned on first use; `None` when the module defines
    /// no such function.
    ///
    /// # Errors
    ///
    /// A thunk name that is no identifier.
    pub fn ensure(
        &mut self,
        ctx: &mut Context,
        symbol: &str,
        captures: usize,
    ) -> Result<Option<Identifier>> {
        let Some(target) = self.signatures.get(symbol) else {
            return Ok(None);
        };
        let key = (target.mangled.clone(), captures);
        if let Some(name) = self.interned.get(&key) {
            return Ok(Some(name.clone()));
        }
        let name = Identifier::try_from(format!("mjthunk_{}", self.interned.len()).as_str())?;
        let func = thunk_function(ctx, name.clone(), target, captures);
        self.functions.push(func);
        self.interned.insert(key, name.clone());
        Ok(Some(name))
    }

    /// Append the thunks interned since the last call to `module`.
    pub fn append_to(&mut self, ctx: &mut Context, module: ModuleOp) {
        for func in self.functions.drain(..) {
            module.append_operation(ctx, func.get_operation(), 0);
        }
    }
}
