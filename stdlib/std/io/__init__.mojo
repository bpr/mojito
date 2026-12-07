"""Core I/O operations: file handling, the standard streams, `print`, and
`input` (subset of upstream's `io`; `Writable` and `Writer` are
`std.format`'s)."""

from .error import IOError, IOErrorKind
from .file import FileHandle, open
from .file_descriptor import (
    BorrowedFileDescriptor,
    FileDescriptor,
    RawFileDescriptor,
)
from .io import input, print
