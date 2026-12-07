"""Environment variables (`getenv`, `setenv`, `unsetenv`)."""

from std.ffi import c_int, external_call
from std.string import String


def setenv(var name: String, var value: String, overwrite: Bool = True) -> Bool:
    var status = external_call["setenv", Int32](
        name.as_c_string_span(),
        value.as_c_string_span(),
        Int32(1 if overwrite else 0),
    )
    return Bool(status == 0)


def unsetenv(var name: String) -> Bool:
    return Bool(external_call["unsetenv", c_int](name.as_c_string_span()) == 0)


def getenv(var name: String, default: String = "") -> String:
    # Upstream's `guard case .some(ptr)` over an
    # `Optional[Pointer[UInt8, ImmUntrackedOrigin]]` result: the result is a
    # plain pointer here, and null reads as address 0 (R230).
    var ptr = external_call["getenv", Pointer[UInt8, ImmUntrackedOrigin]](
        name.as_c_string_span()
    )
    if Int(ptr) == 0:
        return default
    return String(unsafe_from_utf8_ptr=ptr)
