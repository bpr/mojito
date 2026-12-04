# `Array` stores upstream's one field, `_array: !pop.array<length, T>`, so
# its size is its elements' and `unsafe_ptr` addresses the inline storage.
from std.sys import size_of


def main():
    print(size_of[Array[Int, 3]]())
    print(size_of[Array[UInt8, 5]]())
    comptime r = reflect[Array[Int, 3]]
    print(r.field_count())
    comptime for name in r.field_names():
        print(name)
    var a: Array[Int, 3] = [1, 2, 3]
    var p = a.unsafe_ptr()
    p.unsafe_offset(1)[] = 9
    print(a[1], a)
