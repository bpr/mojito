# The owning descriptors: a `FileHandle` owns a `FileDescriptor` and its
# `close()` consumes it, a `BorrowedFileDescriptor` writes through a handle it
# views, `FileDescriptor(copy_borrowed=)` duplicates a descriptor from 3 up
# and `fd^.close()` closes only the copy, and a `NamedTemporaryFile` is
# deleted when closed or destroyed. Nothing path-dependent prints.
from std.io import BorrowedFileDescriptor, FileDescriptor
from std.os import remove, rmdir
from std.os.path import exists, join
from std.tempfile import NamedTemporaryFile, mkdtemp


def main() raises:
    var scratch = mkdtemp(prefix="mojito_fd_own_")
    var path = join(scratch, "a.txt")
    var f = open(path, "w")
    f.write("hello", 1, "\n")
    var view = BorrowedFileDescriptor(f)
    view.write_string("via view\n")
    var copy = FileDescriptor(copy_borrowed=f)
    print(copy._raw() >= 3, copy._raw() != f._get_raw_fd()._raw())
    var raw = copy._value
    raw.write_string("via copy\n")
    copy^.close()
    f.write_string("after the copy closed\n")
    f^.close()
    var reader = open(path, "r")
    print(reader.read(), end="")
    reader^.close()
    with open(path, "r") as g:
        print(g.read().byte_length())
    var temp = NamedTemporaryFile(mode="rw", dir=scratch)
    var name = temp.name
    temp.write("temp data")
    _ = temp.seek(0)
    print(temp.read())
    print(exists(name))
    temp^.close()
    print(exists(name))
    with NamedTemporaryFile(mode="rw", dir=scratch) as scoped:
        name = scoped.name
        scoped.write("x")
    print(exists(name))
    var kept = NamedTemporaryFile(dir=scratch, delete=False)
    name = kept.name
    kept^.close()
    print(exists(name))
    remove(name)
    remove(path)
    rmdir(scratch)
    print(exists(scratch))
