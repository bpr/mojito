# A struct's own `comptime` member constructs the struct through an
# initializer whose parameter is typed by another of its `comptime` type
# members (`Self._mlir_type`), as upstream's `struct DType` builds its
# members.
struct DT(ImplicitlyCopyable):
    comptime _mlir_type = __mlir_type.`!kgen.dtype`
    var _mlir_value: Self._mlir_type
    comptime bool = DT(mlir_value=__mlir_attr.`#kgen.dtype.constant<bool> : !kgen.dtype`)
    comptime int64 = DT(mlir_value=__mlir_attr.`#kgen.dtype.constant<si64> : !kgen.dtype`)

    def __init__(out self, *, mlir_value: Self._mlir_type):
        self._mlir_value = mlir_value

    def dtype(self) -> DType:
        return DType(mlir_value=self._mlir_value)

def main():
    var d = DT.bool
    var e = DT.int64
    print(d.dtype(), e.dtype())
    comptime f = DT.int64
    print(f.dtype())
