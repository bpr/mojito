# A `Float64`'s `_mlir_value` is a `!kgen.scalar<f64>` parameter: a constant
# base folds to its storage, and the storage creates the `Float64` back.


struct Held[value: __mlir_type.`!kgen.scalar<f64>`](Copyable, Movable):
    def __init__(out self):
        pass

    def get(self) -> Float64:
        return Float64(mlir_value=Self.value)


def held[x: Float64]() -> Held[x._mlir_value]:
    return Held[x._mlir_value]()


def main():
    print(held[2.5]().get())
    print(held[-0.5]().get())
