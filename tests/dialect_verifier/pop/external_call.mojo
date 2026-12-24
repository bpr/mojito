# A call of a libc function that returns a value, and of one that returns
# none, `mjrt_free`, Mojito's own runtime's, which the pin does not link. The
# `external_call_*` error cases are this module with the callee, the
# operands, or the result edited.
from std.ffi import c_int, external_call


def closes(fd: c_int) -> c_int:
    return external_call["close", c_int](fd)


def frees(p: Pointer[UInt8, MutUntrackedOrigin]):
    external_call["mjrt_free", NoneType](p)


def main():
    print(closes(c_int(-1)))
