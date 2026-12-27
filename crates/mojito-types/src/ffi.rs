//! The closed libc callee table behind the `external_call` builtin, with
//! the runtime entry points the bundled library calls: its heap, its float
//! display, and its reporting trap.
//!
//! Mojito accepts upstream's `external_call[callee, return_type, ...](*args)`
//! spelling only for the callees listed here (a strict subset of Mojo's
//! open-ended FFI): the checker rejects any other callee name, validates
//! each argument and the declared return type against the row, the VM
//! executes the row in Rust, and the native backend declares the row as an
//! external C function and calls it. All three phases read this one table
//! so the accepted shapes cannot drift.
//!
//! The rows describe the Linux x86-64 glibc ABI (the native target); the VM
//! reproduces the same observable behavior — return values, `errno`, and the
//! byte images written through pointer arguments — on top of Rust's standard
//! library.

use crate::types::TyKind;
use crate::types::{Ty, scalar_simd_dtype, struct_template};
use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;

/// One C parameter or return kind.
///
/// Integer kinds name the C type so both backends widen or narrow Mojo scalars
/// to it; pointer kinds are one opaque address at the ABI and differ only in
/// what the checker accepts and what the VM reads or writes through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CType {
    /// `int`.
    Int,
    /// `unsigned int` / `mode_t`.
    UInt,
    /// `size_t`.
    SizeT,
    /// `ssize_t`.
    SSizeT,
    /// `off_t`.
    OffT,
    /// `double`.
    Double,
    /// `const char *`: a NUL-terminated string (a `CStringSpan` or a
    /// `Pointer` to `Int8`/`UInt8` bytes).
    ConstCharPtr,
    /// `char *`: a byte buffer the callee writes, or a NUL-terminated
    /// string the callee returns.
    CharPtr,
    /// `void *`: any pointer (a byte buffer, a struct the callee fills, or
    /// an opaque handle the callee returned earlier).
    VoidPtr,
    /// `int *` (`__errno_location`).
    IntPtr,
    /// No return value.
    Void,
}

impl CType {
    /// Whether the kind is passed and returned as a C integer.
    pub const fn is_integer(self) -> bool {
        matches!(
            self,
            Self::Int | Self::UInt | Self::SizeT | Self::SSizeT | Self::OffT
        )
    }

    /// Whether the kind is an address.
    pub const fn is_pointer(self) -> bool {
        matches!(
            self,
            Self::ConstCharPtr | Self::CharPtr | Self::VoidPtr | Self::IntPtr
        )
    }

    /// The C ABI width in bits of a scalar kind (`int` is 32-bit, the
    /// `size_t` family and `double` 64-bit on the LP64 target).
    pub const fn bits(self) -> u32 {
        match self {
            Self::Int | Self::UInt => 32,
            _ => 64,
        }
    }

    /// The type vocabulary a diagnostic names for the kind.
    pub fn describe(self) -> String {
        let pointer = LangItem::Pointer.name();
        let integer = |c_type: &str, scalar: LangItem| {
            format!("a C {c_type} ({} or an integer scalar)", scalar.name())
        };
        match self {
            Self::Int => integer("int", LangItem::Int32),
            Self::UInt => integer("unsigned int", LangItem::UInt32),
            Self::SizeT => integer("size_t", LangItem::UInt),
            Self::SSizeT => integer("ssize_t", LangItem::Int),
            Self::OffT => integer("off_t", LangItem::Int64),
            Self::Double => format!("a C double ({})", LangItem::Float64.name()),
            Self::ConstCharPtr => format!(
                "a C string ({} or {pointer}[{}]/{pointer}[{}])",
                LangItem::CStringSpan.name(),
                LangItem::Int8.name(),
                LangItem::UInt8.name()
            ),
            Self::CharPtr => format!("a byte {pointer}"),
            Self::VoidPtr => format!("a {pointer}"),
            Self::IntPtr => format!("{pointer}[{}, _]", LangItem::Int32.name()),
            Self::Void => LangItem::NoneType.name().to_string(),
        }
    }
}

/// One allowlisted libc function: its symbol, fixed parameters, the
/// optional trailing variadic parameters (`open`'s `mode`, `fcntl`'s
/// argument), the return kind, and whether a pointer return may be null.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FfiCallee {
    pub name: &'static str,
    pub params: &'static [CType],
    pub variadic_extra: &'static [CType],
    pub ret: CType,
    pub nullable_ret: bool,
}

impl FfiCallee {
    /// Whether the C declaration is variadic (`int open(const char *, int, ...)`).
    pub const fn variadic(&self) -> bool {
        !self.variadic_extra.is_empty()
    }

    /// The parameter kind at argument position `index`, counting the
    /// variadic tail after the fixed parameters.
    pub fn param(&self, index: usize) -> Option<CType> {
        self.params
            .get(index)
            .or_else(|| self.variadic_extra.get(index - self.params.len()))
            .copied()
    }

    /// The accepted argument-count range.
    pub const fn arity(&self) -> (usize, usize) {
        let fixed = self.params.len();
        (fixed, fixed + self.variadic_extra.len())
    }
}

/// Every callee `external_call` accepts, in stable order. The rows mirror
/// the glibc prototypes the pinned upstream stdlib calls.
pub const CALLEES: &[FfiCallee] = &[
    FfiCallee {
        name: "open",
        params: &[CType::ConstCharPtr, CType::Int],
        variadic_extra: &[CType::UInt],
        ret: CType::Int,
        nullable_ret: false,
    },
    FfiCallee {
        name: "read",
        params: &[CType::Int, CType::VoidPtr, CType::SizeT],
        variadic_extra: &[],
        ret: CType::SSizeT,
        nullable_ret: false,
    },
    FfiCallee {
        name: "write",
        params: &[CType::Int, CType::VoidPtr, CType::SizeT],
        variadic_extra: &[],
        ret: CType::SSizeT,
        nullable_ret: false,
    },
    FfiCallee {
        name: "close",
        params: &[CType::Int],
        variadic_extra: &[],
        ret: CType::Int,
        nullable_ret: false,
    },
    FfiCallee {
        name: "fcntl",
        params: &[CType::Int, CType::Int],
        variadic_extra: &[CType::Int],
        ret: CType::Int,
        nullable_ret: false,
    },
    FfiCallee {
        name: "lseek",
        params: &[CType::Int, CType::OffT, CType::Int],
        variadic_extra: &[],
        ret: CType::OffT,
        nullable_ret: false,
    },
    FfiCallee {
        name: "unlink",
        params: &[CType::ConstCharPtr],
        variadic_extra: &[],
        ret: CType::Int,
        nullable_ret: false,
    },
    FfiCallee {
        name: "mkdir",
        params: &[CType::ConstCharPtr, CType::UInt],
        variadic_extra: &[],
        ret: CType::Int,
        nullable_ret: false,
    },
    FfiCallee {
        name: "rmdir",
        params: &[CType::ConstCharPtr],
        variadic_extra: &[],
        ret: CType::Int,
        nullable_ret: false,
    },
    FfiCallee {
        name: "opendir",
        params: &[CType::ConstCharPtr],
        variadic_extra: &[],
        ret: CType::VoidPtr,
        nullable_ret: true,
    },
    FfiCallee {
        name: "readdir",
        params: &[CType::VoidPtr],
        variadic_extra: &[],
        ret: CType::VoidPtr,
        nullable_ret: true,
    },
    FfiCallee {
        name: "closedir",
        params: &[CType::VoidPtr],
        variadic_extra: &[],
        ret: CType::Int,
        nullable_ret: false,
    },
    FfiCallee {
        name: "getcwd",
        params: &[CType::CharPtr, CType::SizeT],
        variadic_extra: &[],
        ret: CType::CharPtr,
        nullable_ret: true,
    },
    FfiCallee {
        name: "getenv",
        params: &[CType::ConstCharPtr],
        variadic_extra: &[],
        ret: CType::CharPtr,
        nullable_ret: true,
    },
    FfiCallee {
        name: "setenv",
        params: &[CType::ConstCharPtr, CType::ConstCharPtr, CType::Int],
        variadic_extra: &[],
        ret: CType::Int,
        nullable_ret: false,
    },
    FfiCallee {
        name: "unsetenv",
        params: &[CType::ConstCharPtr],
        variadic_extra: &[],
        ret: CType::Int,
        nullable_ret: false,
    },
    FfiCallee {
        name: "strerror",
        params: &[CType::Int],
        variadic_extra: &[],
        ret: CType::CharPtr,
        nullable_ret: false,
    },
    FfiCallee {
        name: "__errno_location",
        params: &[],
        variadic_extra: &[],
        ret: CType::IntPtr,
        nullable_ret: false,
    },
    FfiCallee {
        name: "memcpy",
        params: &[CType::VoidPtr, CType::VoidPtr, CType::SizeT],
        variadic_extra: &[],
        ret: CType::VoidPtr,
        nullable_ret: false,
    },
    FfiCallee {
        name: "strlen",
        params: &[CType::ConstCharPtr],
        variadic_extra: &[],
        ret: CType::SizeT,
        nullable_ret: false,
    },
    FfiCallee {
        name: "__xstat",
        params: &[CType::Int, CType::ConstCharPtr, CType::VoidPtr],
        variadic_extra: &[],
        ret: CType::Int,
        nullable_ret: false,
    },
    FfiCallee {
        name: "__lxstat",
        params: &[CType::Int, CType::ConstCharPtr, CType::VoidPtr],
        variadic_extra: &[],
        ret: CType::Int,
        nullable_ret: false,
    },
    // The runtime's heap (`mojito_native_core::rt_abi::RT_SYMBOLS`), which
    // `std.memory.memory`'s `_malloc` and `_free` call.
    FfiCallee {
        name: "mjrt_alloc",
        params: &[CType::SizeT, CType::SizeT],
        variadic_extra: &[],
        ret: CType::VoidPtr,
        nullable_ret: false,
    },
    FfiCallee {
        name: "mjrt_free",
        params: &[CType::VoidPtr],
        variadic_extra: &[],
        ret: CType::Void,
        nullable_ret: false,
    },
    // The runtime's float display, which `std.builtin._format_float`'s
    // `_write_float` calls, and its reporting trap, which `std.os.abort`
    // calls.
    FfiCallee {
        name: "mjrt_fmt_f64",
        params: &[CType::Double, CType::CharPtr],
        variadic_extra: &[],
        ret: CType::SizeT,
        nullable_ret: false,
    },
    FfiCallee {
        name: "mjrt_abort",
        params: &[CType::CharPtr, CType::SizeT],
        variadic_extra: &[],
        ret: CType::Void,
        nullable_ret: false,
    },
];

/// The row for `name`, when it is allowlisted.
pub fn callee(name: &str) -> Option<&'static FfiCallee> {
    CALLEES.iter().find(|row| row.name == name)
}

/// The allowlisted names, comma-separated, for diagnostics.
pub fn callee_names() -> String {
    CALLEES
        .iter()
        .map(|row| row.name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Whether a checked argument type may be passed at a parameter of kind
/// `kind`.
///
/// Integer kinds take `Int`, `UInt`, `Bool`, an integer literal, or any
/// width-1 integer SIMD scalar (the backends resize to the C width); pointer
/// kinds take any `Pointer` (a byte element for `const char *`) or the
/// `CStringSpan` view struct.
///
/// The verifier of `pop.external_call` has the copy over a type handle, and a
/// change to one goes in both.
pub fn accepts_arg(kind: CType, ty: &Ty) -> bool {
    match kind {
        CType::Int | CType::UInt | CType::SizeT | CType::SSizeT | CType::OffT => {
            is_integer_scalar(ty)
        }
        CType::ConstCharPtr => match ty.kind() {
            kind if let Some(element) = kind.pointer_element() => is_byte(element),
            TyKind::Struct(name, _) => is_c_string_span_struct(name),
            _ => false,
        },
        CType::CharPtr | CType::VoidPtr | CType::IntPtr => match ty.kind() {
            kind if kind.is_pointer() => true,
            TyKind::Struct(name, _) => is_c_string_span_struct(name),
            _ => false,
        },
        CType::Double => ty.is_float64() || matches!(scalar_simd_dtype(ty), Some(Dtype::Float64)),
        CType::Void => false,
    }
}

/// Whether the declared `return_type` may receive a result of kind `kind`.
///
/// Integer kinds need an integer scalar type, pointer kinds a `Pointer`
/// (`Pointer[Int32, _]` for `int *`), and `Void` `None` or `NoneType`.
///
/// The verifier of `pop.external_call` has the copy, as of [`accepts_arg`].
pub fn accepts_ret(kind: CType, ty: &Ty) -> bool {
    match kind {
        CType::Int | CType::UInt | CType::SizeT | CType::SSizeT | CType::OffT => {
            (ty.kind().is_int() || ty.kind().is_uint())
                || matches!(scalar_simd_dtype(ty), Some(dtype) if is_integer_dtype(dtype))
        }
        CType::IntPtr => ty.pointer_element().is_some_and(|element| {
            matches!(
                scalar_simd_dtype(element),
                Some(Dtype::Int32 | Dtype::UInt32)
            )
        }),
        CType::ConstCharPtr | CType::CharPtr | CType::VoidPtr => ty.is_pointer(),
        CType::Double => ty.is_float64() || matches!(scalar_simd_dtype(ty), Some(Dtype::Float64)),
        CType::Void => ty.kind().is_none_or_none_type(),
    }
}

/// Whether `name` is the stdlib `CStringSpan` view (qualified or bare),
/// or an elaborated instance of it.
pub fn is_c_string_span_struct(name: &str) -> bool {
    let declared = LangItem::CStringSpan.name();
    let name = struct_template(name);
    name == declared
        || name
            .strip_suffix(declared)
            .is_some_and(|head| head.ends_with('$'))
}

fn is_integer_scalar(ty: &Ty) -> bool {
    ty.is_int_literal()
        || ty.is_bool()
        || ty.kind().is_int()
        || ty.kind().is_uint()
        || matches!(scalar_simd_dtype(ty), Some(dtype) if is_integer_dtype(dtype))
}

const fn is_integer_dtype(dtype: Dtype) -> bool {
    !dtype.is_float() && !matches!(dtype, Dtype::Bool)
}

fn is_byte(ty: &Ty) -> bool {
    matches!(scalar_simd_dtype(ty), Some(Dtype::Int8 | Dtype::UInt8))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::symbol_ref::SymbolRef;
    use crate::types::canonical_simd_ty;

    #[test]
    fn callee_names_are_unique_and_identifier_safe() {
        for (index, row) in CALLEES.iter().enumerate() {
            assert!(
                row.name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_'),
                "{}",
                row.name
            );
            assert!(
                !CALLEES[..index].iter().any(|other| other.name == row.name),
                "duplicate callee {}",
                row.name
            );
        }
    }

    #[test]
    fn open_and_fcntl_are_the_variadic_rows() {
        let variadic: Vec<_> = CALLEES.iter().filter(|row| row.variadic()).collect();
        assert_eq!(variadic.len(), 2);
        assert_eq!(variadic[0].name, "open");
        assert_eq!(variadic[0].arity(), (2, 3));
        assert_eq!(variadic[0].param(2), Some(CType::UInt));
        assert_eq!(variadic[0].param(3), None);
        assert_eq!(variadic[1].name, "fcntl");
        assert_eq!(variadic[1].arity(), (2, 3));
        assert_eq!(variadic[1].param(2), Some(CType::Int));
    }

    #[test]
    fn argument_and_return_acceptance() {
        let int32 = canonical_simd_ty(Dtype::Int32, 1);
        let byte_ptr = Ty::pointer(
            canonical_simd_ty(Dtype::UInt8, 1),
            crate::origin::Origin::Untracked { mutable: true },
            &crate::origin::Mutability::Mutable,
            crate::types::AddressSpaceSlot::GENERIC,
        );
        assert!(accepts_arg(CType::Int, &int32));
        assert!(accepts_arg(CType::Int, &Ty::int()));
        assert!(!accepts_arg(CType::Int, &Ty::string_literal_of("s")));
        assert!(accepts_arg(CType::ConstCharPtr, &byte_ptr));
        assert!(accepts_arg(
            CType::ConstCharPtr,
            &Ty::new(TyKind::Struct(
                SymbolRef::new("__module$std$ffi$CStringSpan"),
                Vec::new()
            ))
        ));
        assert!(!accepts_arg(CType::ConstCharPtr, &Ty::int()));
        assert!(accepts_ret(CType::Int, &int32));
        assert!(accepts_ret(CType::SizeT, &Ty::uint()));
        assert!(accepts_ret(CType::CharPtr, &byte_ptr));
        assert!(!accepts_ret(CType::IntPtr, &byte_ptr));
        assert!(!accepts_ret(
            CType::Int,
            &Ty::pointer(
                Ty::int(),
                crate::origin::Origin::Untracked { mutable: false },
                &crate::origin::Mutability::Immutable,
                crate::types::AddressSpaceSlot::GENERIC,
            )
        ));
    }
}
