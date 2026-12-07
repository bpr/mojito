# Omitted: upstream's `_null`, whose `origin` binder has a default
# (`docs/non-goals.md`).
"""C foreign-function interface over Mojito's closed libc callee table.

`external_call[callee, ReturnType, num_fixed_args=](*args)` is a compiler
builtin exported from this module: it accepts upstream's spelling for the
allowlisted libc functions only (open, read, write, close, lseek, unlink,
mkdir, rmdir, opendir, readdir, closedir, getcwd, getenv, setenv, unsetenv,
strerror, __errno_location, memcpy, strlen, __xstat, __lxstat), the
runtime's heap entry points `mjrt_alloc` and `mjrt_free`, its float display
`mjrt_fmt_f64`, and its reporting trap `mjrt_abort`. The VM executes each
callee in Rust with libc's return, `errno`, and buffer contract; the native
backend calls the C function directly.
"""

# C scalar aliases (Linux LP64).
comptime c_char = Int8
comptime c_uchar = UInt8
comptime c_int = Int32
comptime c_uint = UInt32
comptime c_short = Int16
comptime c_ushort = UInt16
comptime c_long = Int64
comptime c_ulong = UInt64
comptime c_long_long = Int64
comptime c_ulong_long = UInt64
comptime c_size_t = UInt
comptime c_ssize_t = Int
comptime c_float = Float32
comptime c_double = Float64
comptime c_pid_t = c_int


# `CStringSpan` is declared beside `StringSpan` in `std.string`, which
# loads first, and re-exported here under upstream's import path.
from std.string import CStringSpan

# `errno` access lives with the libc vocabulary in `std.sys._libc_errno` and
# is re-exported here as upstream does.
from std.sys._libc_errno import ErrNo, get_errno, set_errno
