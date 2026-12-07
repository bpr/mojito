"""The libc entry points the library calls by name (subset of upstream's
`std/sys/_libc.mojo`: `close` and `fcntl`)."""

from std.ffi import c_int, external_call


@inline(.always)
def close(fd: c_int) -> c_int:
    """[`close()`](https://pubs.opengroup.org/onlinepubs/9799919799/functions/close.html)
    — close a file descriptor.
    """
    return external_call["close", c_int](fd)


# The bundle has no `platform_map`, so each command takes its Linux value.
struct FcntlCommands:
    comptime F_GETFD: c_int = 1
    comptime F_SETFD: c_int = 2
    comptime F_DUPFD_CLOEXEC: c_int = 1030


# One argument where upstream's spreads a `*Ts: Intable` pack: an
# `external_call` argument cannot be a pack spread (roadmap R2130).
@inline(.always)
def fcntl(fd: c_int, cmd: c_int, arg: c_int) -> c_int:
    """[`fcntl()`](https://pubs.opengroup.org/onlinepubs/9799919799/functions/fcntl.html)
    — file control.
    """
    return external_call["fcntl", c_int, num_fixed_args=2](fd, cmd, arg)
