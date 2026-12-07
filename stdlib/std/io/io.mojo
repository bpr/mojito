"""Upstream's `std/io/io.mojo` subset: `print` and `input`."""

from std.builtin.len import len
from std.collections.list import List
from std.format._utils import _FlushingWriteBuffer
from std.range import range
from std.string import String, StringSlice
from std.span import Span
from std.sys import stdin, stdout
from .file_descriptor import BorrowedFileDescriptor


@inline(.never)
def print[
    *Ts: Writable
](
    *values: *Ts,
    sep: StringSlice = " ",
    end: StringSlice = "\n",
    flush: Bool = False,
    var file: BorrowedFileDescriptor[_] = stdout,
):
    """Prints elements to the text stream. Each element is separated by `sep`
    and followed by `end`.

    Parameters:
        Ts: The elements types.

    Args:
        values: The elements to print.
        sep: The separator used between elements.
        end: The String to write after printing the elements.
        flush: If set to true, then the stream is forcibly flushed.
        file: The output stream. May be `stdout` (default) for normal
            output or `stderr` for diagnostics.
    """

    comptime assert Ts.all_conforms_to[
        Writable
    ]()  # satisfy _write_to where clause.

    # Upstream's plugin `print_emit_fn` and GPU branches are not ported, as
    # `std._plugin` omits the hook (R1884); the CPU branch is the comptime
    # interpreter's too.
    var buffer = _FlushingWriteBuffer(file._value)
    # Upstream's `values._write_to(buffer, sep=sep, end=end)`: a bare
    # `StringSlice` parameter declares a `mut` binder beside its origin, so
    # `sep` and `end` do not convert to `_write_to`'s `ImmOrigin` spans
    # (R1916).
    comptime for i in range(values.__len__()):
        comptime if i > 0:
            buffer.write(sep)
        values[i].write_to(buffer)
    buffer.write(end)

    buffer.flush()
    # Upstream's `if flush: _flush(file=file)` waits on the libc stream
    # callees `_flush` needs (R1883); nothing here writes through C stdio.


def input(prompt: String = "") raises -> String:
    """Reads a line of input from the user.

    Reads a line from standard input, converts it to a string, and returns that string.
    If the prompt argument is present, it is written to standard output without a trailing newline.

    Args:
        prompt: An optional string to be printed before reading input.

    Returns:
        A string containing the line read from the user input.

    Raises:
        If the operation fails.
    """
    if prompt != "":
        print(prompt, end="")
    # Upstream reads the line through `_fdopen["r"](stdin).readline()`, an
    # unbuffered C stream over libc's `fdopen`, `setvbuf`, and `getdelim`,
    # which the callee table lacks. This reads standard input a byte at a
    # time through `read`, as that unbuffered stream does, and raises `EOF`
    # where `getdelim` fails, when the input ends before any byte.
    var fd = stdin._value
    var byte = List[Byte](length=1, fill=0)
    var line = List[Byte]()
    var read_any = False
    while fd.read_bytes(Span(byte)) == 1:
        read_any = True
        var next: Byte = byte[0]
        if next == 10:
            break
        line.append(next)
    if not read_any:
        raise Error("EOF")
    if len(line) > 0 and line[len(line) - 1] == 13:
        _ = line.pop()
    return String(StringSlice(unsafe_from_utf8=Span(line)))
