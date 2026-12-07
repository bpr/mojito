# `RawFileDescriptor` is a `Writer` over a raw descriptor: writes to descriptor
# 1 interleave in order with `print`, `print(file=)` routes through a
# `BorrowedFileDescriptor` view of it, and both a descriptor over an open
# `FileHandle` and `print(file=)` given the handle itself, which converts
# implicitly, write to that file.
from std.os import remove, rmdir
from std.os.path import join
from std.sys import stdout
from std.tempfile import mkdtemp


def main() raises:
    print("one")
    var out = RawFileDescriptor(1)
    out.write_string("two\n")
    out.write("three", 3, "\n")
    print(
        "four",
        file=BorrowedFileDescriptor[ImmStaticOrigin](unsafe_from_raw=out),
    )
    print("five", file=stdout)
    var scratch = mkdtemp(prefix="mojito_fd_")
    var path = join(scratch, "log.txt")
    var handle = open(path, "w")
    var into_file = RawFileDescriptor(handle)
    print("six", 6, file=handle)
    into_file.write_string("seven\n")
    handle^.close()
    var reader = open(path, "r")
    print(reader.read(), end="")
    reader^.close()
    remove(path)
    rmdir(scratch)
    print(RawFileDescriptor()._value, stdout._value._value)
