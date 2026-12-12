# A builtin body that reads a `!kgen.dtype`'s code through
# `pop.dtype.to_ui8` folds wherever its call is spelled, a user struct's as
# `DType`'s own: a `where` clause over it decides at a concrete call, and
# `DType._as_ui8` and `DType._from_ui8` fold closed and over a binder.
struct DT(TrivialRegisterPassable):
    var v: __mlir_type.`!kgen.dtype`

    @always_inline("builtin")
    def __init__(out self, v: __mlir_type.`!kgen.dtype`):
        self.v = v

    @always_inline("builtin")
    def code(self) -> UInt8:
        return UInt8(
            mlir_value=__mlir_op.`pop.cast_from_builtin`[
                _type=__mlir_type.`!kgen.scalar<ui8>`
            ](__mlir_op.`pop.dtype.to_ui8`(self.v))
        )

    @always_inline("builtin")
    def is_fp(self) -> Bool:
        return self.code() == UInt8(81)


def f[d: DT]() -> Int where d.is_fp():
    return 1


def code_of[d: DType]() -> Int:
    comptime assert DType._from_ui8(d._as_ui8()) == d
    comptime code = UInt8(mlir_value=d._as_ui8())
    return Int(code)


comptime UI8_139 = __mlir_attr.`#kgen.simd<139> : !kgen.scalar<ui8>`


def main():
    comptime F = DT(__mlir_attr.`#kgen.dtype.constant<f32> : !kgen.dtype`)
    print(f[F]())
    comptime assert DType._from_ui8(UI8_139) == DType.int32
    comptime I32 = DType._from_ui8(DType.int32._as_ui8())
    print(I32)
    print(code_of[DType.float32](), code_of[DType.uint8]())
    comptime assert DType.float32.is_floating_point()
    comptime assert not DType.int8.is_unsigned()
    comptime assert DType.uint.is_integral()
