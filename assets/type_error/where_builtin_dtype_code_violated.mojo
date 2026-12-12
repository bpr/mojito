# expect: invalid call to 'f': violated constraint
# A concrete call whose dtype makes a `where` clause over a user struct's
# builtin `pop.dtype.to_ui8` read `False` violates the clause.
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


def main():
    comptime F = DT(__mlir_attr.`#kgen.dtype.constant<si64> : !kgen.dtype`)
    print(f[F]())
