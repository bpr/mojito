# expect: use of invalidated interior reference 'o["value"]'
# `OwnedPointer.ptr()` points at the `o["value"]` interior, so reassigning
# the OwnedPointer, which frees the old pointee, stales the pointer.
from std.memory import OwnedPointer


def main():
    var o = OwnedPointer(5)
    var p = o.ptr()
    o = OwnedPointer(6)
    print(p[])
