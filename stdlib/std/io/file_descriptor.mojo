"""Higher level abstraction for file streams: the raw `RawFileDescriptor`, the
owning `FileDescriptor`, and the non-owning `BorrowedFileDescriptor` view.

`_FieldNicheable` and `UnsafeSingleNicheable` are absent from the bundle, so
an `Optional` over a descriptor is not niched (roadmap R1127). The closes, reads, and
duplication raise `Error` where upstream's raise `IOError` (roadmap R2954).
`isatty` and `fchdir` are not ported (roadmap R229).
"""

from std.ffi import c_int, c_ssize_t, external_call
from std.os import abort
from std.span import ImmSpan, MutSpan, Span
from std.string import String, StringSpan
from std.sys._libc import FcntlCommands, close as libc_close, fcntl
from std.sys._libc_errno import get_errno
from .file import FileHandle
from std.builtin.len import len


struct RawFileDescriptor(TrivialRegisterPassable, Writer):
    """File descriptor of a file.

    A file descriptor is always a non-negative integer, so `-1` is never a
    valid descriptor.
    """

    var _value: c_int
    """The underlying value of the file descriptor."""

    def __init__(out self, value: c_int = 1):
        """Constructs the file descriptor from an integer.

        Args:
            value: The file identifier (Default 1 = stdout).
        """
        if value < 0:
            abort(
                "invalid file descriptor: file descriptors are non-negative;"
                " use Optional[RawFileDescriptor] to represent an absent"
                " descriptor"
            )
        self._value = value

    @doc_hidden
    def __init__(out self, *, unsafe_unchecked_value: c_int):
        """Constructs the file descriptor without validating the value."""
        self._value = unsafe_unchecked_value

    def __init__(out self, f: FileHandle):
        """Constructs the file descriptor from a file handle.

        Args:
            f: The file handle.
        """
        self = f._get_raw_fd()

    @inline(.always)
    def _raw(self) -> c_int:
        return self._value

    @inline(.always)
    def write_bytes(mut self, bytes: Span[Byte, _]):
        """Write a span of bytes to the file.

        Args:
            bytes: The byte span to write to this file.
        """
        var written = external_call["write", c_ssize_t](
            self._value, bytes.unsafe_ptr(), len(bytes)
        )
        if written != len(bytes):
            abort("expected amount of bytes not written")

    def write_string(mut self, string: StringSpan):
        """Write a `StringSpan` to this `RawFileDescriptor`.

        Args:
            string: The `StringSpan` to write to this `RawFileDescriptor`.
        """
        self.write_bytes(string.as_bytes())

    @inline(.always)
    def read_bytes(mut self, buffer: MutSpan[Byte, _]) raises -> Int:
        """Read a number of bytes from the file into a buffer.

        Args:
            buffer: A `Span[Byte]` to read bytes into. Read up to
                `len(buffer)` number of bytes.

        Returns:
            Actual number of bytes read.

        Raises:
            If the operation fails.
        """
        var read = external_call["read", c_ssize_t](
            self._value, buffer.unsafe_ptr(), len(buffer)
        )
        if read < 0:
            raise Error(String("read: ") + String(get_errno()))
        return read

    def close(self) raises:
        """Closes the file descriptor.

        Raises:
            If the descriptor is not open, or if the close fails. A failed
            close can mean buffered writes never reached the file.
        """
        if libc_close(self._value) == -1:
            raise Error(String("Failed to close file: ") + String(get_errno()))


struct FileDescriptor(
    not Deinitable else "close it with `fd^.close()`, since closing can fail",
    Movable,
):
    """Owning file descriptor that is closed explicitly with `close()`.

    Movable but not copyable, so exactly one value owns the descriptor.
    """

    var _value: RawFileDescriptor

    def __init__(out self, *, unsafe_raw_fd: RawFileDescriptor):
        """Takes ownership of a raw file descriptor.

        Args:
            unsafe_raw_fd: The descriptor to own. Nothing else may close it,
                so never pass `stdin`, `stdout`, `stderr` or the descriptor
                behind a `FileHandle`.
        """
        self._value = unsafe_raw_fd

    def __init__(
        out self, *, copy_borrowed: BorrowedFileDescriptor[_]
    ) raises:
        """Constructs a new owner by duplicating a borrowed descriptor.

        The new `FileDescriptor` owns a fresh descriptor that refers to the
        same open file description as `copy_borrowed`, so the two share the
        file offset and status flags but are closed independently. The copy
        is close-on-exec, so child processes don't inherit it.

        Args:
            copy_borrowed: The descriptor to duplicate.

        Raises:
            If the duplication fails.
        """
        # From 3 up, so the copy can't take the place of a closed standard
        # stream.
        var fd = fcntl(
            copy_borrowed._value._value,
            FcntlCommands.F_DUPFD_CLOEXEC,
            c_int(3),
        )
        if fd == -1:
            raise Error(String("fcntl: ") + String(get_errno()))
        self._value = RawFileDescriptor(unsafe_unchecked_value=fd)

    def close(deinit self) raises:
        """Closes the owned file descriptor.

        Raises:
            If the close fails. A failed close can mean buffered writes never
            reached the file.
        """
        self._value.close()

    @inline(.always)
    def _raw(self) -> c_int:
        return self._value._raw()

    def unsafe_into_raw(deinit self) -> RawFileDescriptor:
        """Releases ownership of the descriptor without closing it.

        Use this to hand the descriptor to an API that takes ownership of it,
        such as `fdopen`, which closes it on `fclose`.

        Returns:
            The raw descriptor.

        Safety:
            The caller becomes responsible for closing the descriptor exactly
            once.
        """
        return self._value


struct BorrowedFileDescriptor[origin: ImmOrigin](TrivialRegisterPassable, Writer):
    """Copyable, non-owning view of a `FileDescriptor`.

    The view carries the owner's origin, so it cannot outlive the owner, and
    it never closes the descriptor.

    Parameters:
        origin: The origin of the `FileDescriptor` this view refers to.
    """

    var _value: RawFileDescriptor
    """The viewed descriptor; the owning `FileDescriptor` closes it."""

    @implicit
    def __init__(out self, ref[Self.origin] fd: FileDescriptor):
        """Constructs a view of a `FileDescriptor`.

        Args:
            fd: The owning descriptor to view.
        """
        self._value = fd._value

    @implicit
    def __init__(out self, ref[Self.origin] f: FileHandle):
        """Constructs a view of the descriptor behind a `FileHandle`.

        Args:
            f: The file handle whose descriptor to view.
        """
        self._value = f._get_raw_fd()

    @doc_hidden
    def __init__(out self, *, unsafe_from_raw: RawFileDescriptor):
        """Constructs a view of a descriptor that no owner tracks.

        The standard streams are built with this: they stay open for the
        whole program, so a view with a static origin is sound.

        Args:
            unsafe_from_raw: The descriptor to view.

        Safety:
            The descriptor must stay open for as long as `origin` lives.
        """
        self._value = unsafe_from_raw

    @inline(.always)
    def _raw(self) -> c_int:
        return self._value._raw()

    @inline(.always)
    def write_bytes(mut self, bytes: ImmSpan[Byte, _]):
        """Writes a span of bytes to the descriptor.

        Writing through a view is sound because `write` needs no exclusive
        access to the descriptor.

        Args:
            bytes: The bytes to write.
        """
        self._value.write_bytes(bytes)

    def write_string(mut self, string: StringSpan):
        """Writes a `StringSpan` to the descriptor.

        Args:
            string: The string to write.

        Examples:
            ```mojo
            var out = stdout
            out.write("Hello, ", 42)
            ```
        """
        self._value.write_string(string)
