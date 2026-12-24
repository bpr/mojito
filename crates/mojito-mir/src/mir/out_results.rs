//! An initializer's `out self` as its result.
//!
//! Upstream's `out` argument is the signature's result argument, never one
//! of its inputs (`Signatures.cpp`): a register-passable result of a
//! function that does not raise is returned as its value, the body holding
//! it in a local (`VarDeclKind::InitOutArg` for an initializer's), and any
//! other is a trailing `byref_result` input
//! ([`MirFunctionDeclaration::byref_result`]). An initializer's body binds
//! its `out self` in the slot after its parameters: the last parameter slot
//! when the result is passed in memory, the first local otherwise.
