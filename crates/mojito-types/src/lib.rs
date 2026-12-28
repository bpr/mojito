//! The semantic type vocabulary: the `Ty` lattice and its pure
//! coercion/contract predicates (`types`), origins and reference signatures
//! (`origin`), the closure traits a check's closure storage structs print as
//! (`closure_trait`), shape-decided trait conformance (`conformance`), compile-time
//! values (`ct`), the admitted `__mlir_op` operations (`mlir`) and LLVM
//! intrinsics (`llvm_intrinsic`), the typed
//! canonical parameter-expression attributes
//! (`param_expr`), the table that keeps one node for each type and parameter
//! (`uniquer`), the encoding of a symbol reference (`symbol_ref`), and the
//! package section that holds each type once (`type_section`). Sits above the
//! AST and below every checking/lowering phase.

pub mod closure_trait;
pub mod conformance;
pub mod ct;
pub mod ffi;
pub mod llvm_intrinsic;
pub mod mlir;
pub mod origin;
pub mod param_expr;
pub mod symbol_ref;
pub mod type_section;
pub mod types;
mod uniquer;
