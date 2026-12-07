# `std.io`'s `IOError` and `IOErrorKind`: an operating-system error's text,
# `kind()`, and `repr`, with the path it concerns attached, a custom error,
# and `ErrNo`'s named constants. `set_errno` fixes the code each
# `last_os_error` reads, so the output is host-independent.
from std.ffi import ErrNo, get_errno, set_errno
from std.io import IOError, IOErrorKind


def describe(e: IOError) -> String:
    match e.kind():
        case .not_found:
            return "missing"
        case .already_exists:
            return "exists"
        case _:
            return "other"


def main():
    set_errno(ErrNo.ENOENT)
    var missing = IOError.last_os_error("unlink")._with_subject(
        .path(String("mojito_missing_dir/x.txt"))
    )
    print(missing)
    print(missing.kind() == .not_found, missing.kind() != .not_found)
    print(describe(missing))
    print(repr(missing))

    set_errno(ErrNo.EEXIST)
    var exists = IOError.last_os_error("mkdir")
    print(exists, describe(exists), exists.kind() == IOErrorKind.already_exists)

    var custom = IOError(.invalid_input, "bad mode", operation="open")
    print(custom, describe(custom))
    print(repr(custom))
    print(repr(IOErrorKind.would_block), IOErrorKind.timed_out)

    set_errno(ErrNo.success)
    print(get_errno() == ErrNo.success, ErrNo.ENOENT == ErrNo(2))
    print(ErrNo.EACCES, ErrNo.EACCES.value)
