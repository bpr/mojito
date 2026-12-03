//! The methods of compiler-private values the VM answers itself.
//!
//! A consumer that has to decide whether a method call resolves (the A1
//! shadow core's legality rule) reads this table rather than keeping its
//! own copy; the tests below pin each name to the dispatch source that
//! implements it.

/// The methods of compiler-private values a method call may name without
/// a checker-selected symbol.
///
/// They are the methods of strings, packs, SIMD vectors, and pointers: the
/// arms of `backend::vm::invoke::method_call` that run before struct
/// dispatch.
pub const INTRINSIC_METHODS: &[&str] = &["__floor__", "__ceil__", "__trunc__", "__len__", "copy"];

#[cfg(test)]
mod tests {
    use super::*;

    const EXEC: &str = include_str!("backend/vm/exec.rs");
    const INVOKE: &str = include_str!("backend/vm/invoke.rs");
    const RUNTIME: &str = include_str!("runtime.rs");

    fn quoted(source: &str, name: &str) -> bool {
        source.contains(&format!("\"{name}\""))
    }

    #[test]
    fn every_intrinsic_method_has_an_implementation() {
        for name in INTRINSIC_METHODS {
            let implemented = quoted(INVOKE, name) || quoted(EXEC, name) || quoted(RUNTIME, name);
            assert!(
                implemented,
                "`{name}` is implemented nowhere the VM dispatches"
            );
        }
    }
}
