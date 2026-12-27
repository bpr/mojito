//! The VM's runtime vocabulary.
//!
//! Its errors and trap messages, and the host text its libc emulation
//! writes. A value itself is bytes at the native layout (`crate::machine`);
//! nothing here holds one.

use std::fmt;

use mojito_ast::ast::Dtype;

/// The trap a typed read of uninitialized memory raises: an `!pop.array`
/// element no store has written, or `#interp.uninitmem`.
pub const UNINIT_READ: &str = "vm: read of uninitialized memory";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeError {
    UndefinedVariable(String),
    TypeError(String),
    NotCallable(String),
    ArityMismatch {
        name: String,
        expected: usize,
        got: usize,
    },
    /// A closure value tried to escape its defining scope (e.g. by being
    /// returned). Mojo does not support escaping closures — downward funargs
    /// only. See the strict-subset design notes.
    ClosureEscape,
    /// An error raised by `raise` that no `try`/`except` caught, by its
    /// message, as the native runtime's `mjrt_unhandled_error` prints it.
    Raised(String),
    /// A valid-Mojo construct that reaches a compiler/backend boundary whose
    /// semantics Mojito does not implement. Carries a feature description.
    Unsupported(String),
    /// An uncatchable trap: `os.abort` under the CPU-default assertion
    /// configuration (strict slice bounds, explicit assertion failures).
    /// Unlike `Raised`, no `try`/`except` observes it; it always propagates
    /// to the top and ends the program.
    Abort(String),
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UndefinedVariable(name) => write!(f, "Undefined variable '{name}'"),
            Self::TypeError(msg) => write!(f, "Type error: {msg}"),
            Self::NotCallable(name) => write!(f, "'{name}' is not callable"),
            Self::ArityMismatch {
                name,
                expected,
                got,
            } => {
                write!(f, "'{name}' expects {expected} argument(s), got {got}")
            }
            Self::ClosureEscape => {
                write!(
                    f,
                    "closures cannot escape their defining scope (downward funargs only)"
                )
            }
            Self::Raised(value) => write!(f, "unhandled error: {value}"),
            Self::Unsupported(what) => write!(f, "unsupported feature: {what}"),
            Self::Abort(message) => write!(f, "abort: {message}"),
        }
    }
}

impl std::error::Error for RuntimeError {}

/// glibc's `strerror` text for `code`: Rust sources its OS error message
/// from `strerror_r`, so stripping std's ` (os error N)` suffix yields the
/// same bytes the native executable prints.
pub fn strerror_text(code: i32) -> String {
    let text = std::io::Error::from_raw_os_error(code).to_string();
    match text.rfind(" (os error ") {
        Some(index) => text[..index].to_string(),
        None => text,
    }
}

/// The display text of a `Float64`: Rust's shortest round-trip `{:?}` (which
/// keeps a decimal point or exponent and spells infinities `inf`/`-inf`),
/// with NaN spelled `nan` as Mojo prints it.
pub fn float_display(value: f64) -> String {
    if value.is_nan() {
        "nan".to_string()
    } else {
        format!("{value:?}")
    }
}

/// The `(bits, signed)` lane shape of an integer SIMD dtype, or `None` for
/// the float and bool dtypes. Shared with the native backends so their width
/// tables cannot drift from the VM's.
pub const fn integer_dtype_bits(dtype: Dtype) -> Option<(u32, bool)> {
    Some(match dtype {
        Dtype::Int => (64, true),
        Dtype::Int8 => (8, true),
        Dtype::Int16 => (16, true),
        Dtype::Int32 => (32, true),
        Dtype::Int64 => (64, true),
        Dtype::UInt8 => (8, false),
        Dtype::UInt16 => (16, false),
        Dtype::UInt32 => (32, false),
        Dtype::UInt | Dtype::UInt64 => (64, false),
        Dtype::UInt1 => (1, false),
        Dtype::UInt2 => (2, false),
        Dtype::UInt4 => (4, false),
        Dtype::UInt128 => (128, false),
        Dtype::Int128 => (128, true),
        Dtype::UInt256 => (256, false),
        Dtype::Int256 => (256, true),
        Dtype::Float16
        | Dtype::Float32
        | Dtype::Float64
        | Dtype::Bool
        | Dtype::Float4E2M1Fn
        | Dtype::Float6E2M3Fn
        | Dtype::Float6E3M2Fn
        | Dtype::Float8E8M0Fnu
        | Dtype::Float8E3M4
        | Dtype::Float8E4M3Fn
        | Dtype::Float8E4M3Fnuz
        | Dtype::Float8E5M2
        | Dtype::Float8E5M2Fnuz
        | Dtype::BFloat16 => return None,
    })
}

/// Convert a signed index into a bounds-checked `usize`, or a runtime error.
pub fn bounds_check(idx: i64, len: usize, what: &str) -> Result<usize, RuntimeError> {
    if idx < 0 || idx as usize >= len {
        return Err(RuntimeError::TypeError(format!(
            "{what} index {idx} out of range 0..{len}"
        )));
    }
    Ok(idx as usize)
}

/// The message field of upstream's `Error`, whose `String` an uncaught
/// error's report reads.
pub(crate) const ERROR_MESSAGE_FIELD: &str = "_error";
