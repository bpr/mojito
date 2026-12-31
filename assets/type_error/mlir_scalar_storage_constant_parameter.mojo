# A constant of a KGEN storage type is a value of that type alone: it is no
# `UInt8`, so it binds no `UInt8` parameter.
# expect: type mismatch for value parameter 'm': expected UInt8
comptime M = __mlir_attr.`#kgen.simd<5> : !kgen.scalar<ui8>`


def f[m: UInt8]() -> UInt8:
    return m


def main():
    print(f[M]())
