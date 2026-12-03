"""Core I/O operations: file handling, the standard streams, `print`, and
`input` (subset of upstream's `io`; `Writable` and `Writer` are
`std.format`'s)."""

from .file import FileHandle, open
from .file_descriptor import RawFileDescriptor
from .io import input, print
