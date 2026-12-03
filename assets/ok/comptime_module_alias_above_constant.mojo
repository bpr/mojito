# A module alias reads a module constant declared below it: the constant
# settles at the alias's first read, as upstream emits a declaration on
# demand.

comptime V4 = SIMD[D, 4]
comptime Pair = SIMD[D, W]
comptime D = DType.int16
comptime W = 2


def main():
    var v = V4(1, 2, 3, 4)
    print(v)
    print(v.reduce_add())
    var p = Pair(7, 8)
    print(p)
