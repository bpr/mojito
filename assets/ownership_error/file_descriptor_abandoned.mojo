# expect: 'copy' abandoned without being explicitly destroyed: close it with `fd^.close()`, since closing can fail
# A `FileDescriptor` owns its descriptor and is linear: one left without
# `fd^.close()` is rejected with the reason the type declares.
from std.io import FileDescriptor


def main() raises:
    var f = open("/dev/null", "r")
    var copy = FileDescriptor(copy_borrowed=f)
    print(copy._raw() >= 3)
    f^.close()
