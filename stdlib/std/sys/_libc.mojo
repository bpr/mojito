# Omitted: upstream's other libc functions, among them `mmap`, `msync`,
# `munmap`, `eventfd`, and the `timerfd` calls, whose callees the
# `external_call` table (`mojito_dialect::ffi`) does not list.
# The bundle has no `platform_map`
# (R1758), so each constant upstream maps per platform takes its Linux
# value.
"""The libc entry points the library calls by name (subset of upstream's
`std/sys/_libc.mojo`: `close` and `fcntl`, with the `stdint.h`, `time.h`,
`sys/types.h`, `sys/mman.h`, `sys/eventfd.h`, and `sys/timerfd.h` types
and constants)."""

from std.ffi import c_int, c_long, external_call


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


# ===-----------------------------------------------------------------------===#
# stdint.h — pointer-sized integers
# ===-----------------------------------------------------------------------===#

comptime uintptr_t = UInt
"""C `uintptr_t`: an unsigned integer as wide as a pointer."""

comptime intptr_t = Int
"""C `intptr_t`: a signed integer as wide as a pointer."""


# ===-----------------------------------------------------------------------===#
# time.h — times
# ===-----------------------------------------------------------------------===#

comptime time_t = c_long
"""C `time_t`: a time in whole seconds."""


@fieldwise_init
struct timespec(TrivialRegisterPassable, Writable):
    """C `struct timespec`: a time in seconds and nanoseconds."""

    var tv_sec: time_t
    var tv_nsec: c_long


comptime clockid_t = c_int
"""C `clockid_t`: the ID of a clock."""

comptime CLOCK_REALTIME: clockid_t = 0
"""The wall-clock time, which jumps when the system time is set. Linux only."""
comptime CLOCK_MONOTONIC: clockid_t = 1
"""A clock that never jumps and stops while the system is suspended. Linux
only."""
comptime CLOCK_BOOTTIME: clockid_t = 7
"""Like `CLOCK_MONOTONIC`, but it runs while the system is suspended. Linux
only."""


@fieldwise_init
struct itimerspec(TrivialRegisterPassable, Writable):
    """C `struct itimerspec`: a timer's interval and its next expiration.
    Linux only."""

    var it_interval: timespec
    var it_value: timespec


# ===-----------------------------------------------------------------------===#
# sys/types.h — system data types
# ===-----------------------------------------------------------------------===#

comptime off_t = c_long
"""C `off_t`: a file size or offset, in bytes."""


# ===-----------------------------------------------------------------------===#
# sys/mman.h — memory mapping
# ===-----------------------------------------------------------------------===#

comptime PROT_NONE: c_int = 0x0
"""The pages can't be accessed."""
comptime PROT_READ: c_int = 0x1
"""The pages can be read."""
comptime PROT_WRITE: c_int = 0x2
"""The pages can be written."""
comptime PROT_EXEC: c_int = 0x4
"""The pages can be executed."""

comptime MAP_SHARED: c_int = 0x01
"""Writes to the mapping are visible to other mappings of the object."""
comptime MAP_PRIVATE: c_int = 0x02
"""Writes to the mapping are private, copied on write."""
comptime MAP_FIXED: c_int = 0x10
"""Place the mapping exactly at `addr`."""
comptime MAP_ANONYMOUS: c_int = 0x20
"""The mapping is zero-filled memory rather than a file."""
comptime MAP_POPULATE: c_int = 0x08000
"""Prefault the mapping's pages. Linux only."""

comptime MS_ASYNC: c_int = 0x1
"""Schedule the writes and return without waiting for them."""
comptime MS_INVALIDATE: c_int = 0x2
"""Invalidate other mappings of the same file."""
comptime MS_SYNC: c_int = 0x4
"""Write the pages and wait for the writes to finish."""


# ===-----------------------------------------------------------------------===#
# sys/eventfd.h — event notification
# ===-----------------------------------------------------------------------===#

comptime EFD_SEMAPHORE: c_int = 0o1
"""Each read takes 1 from the counter, rather than all of it. Linux only."""
comptime EFD_CLOEXEC: c_int = 0o2000000
"""Set close-on-exec on the new descriptor. Linux only."""
comptime EFD_NONBLOCK: c_int = 0o4000
"""Make the new descriptor non-blocking. Linux only."""


# ===-----------------------------------------------------------------------===#
# sys/timerfd.h — timer notification
# ===-----------------------------------------------------------------------===#

comptime TFD_CLOEXEC: c_int = 0o2000000
"""Set close-on-exec on the new descriptor. Linux only."""
comptime TFD_NONBLOCK: c_int = 0o4000
"""Make the new descriptor non-blocking. Linux only."""

comptime TFD_TIMER_ABSTIME: c_int = 1 << 0
"""`it_value` is a time on the timer's clock, not a delay. Linux only."""
comptime TFD_TIMER_CANCEL_ON_SET: c_int = 1 << 1
"""Fail reads of an absolute `CLOCK_REALTIME` timer with `ECANCELED` when the
clock is set. Linux only."""
