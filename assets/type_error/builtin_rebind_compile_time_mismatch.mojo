# expect: rebind input type 'Bool' does not match result type 'Int'
# A builtin's `kgen.rebind` folds where its operand already has the result
# type, and is judged per instance otherwise: `g[Int, 5]` folds to `5`,
# while `g[Bool, True]` fails its instance, as the pin reports it.
@always_inline("builtin")
def rb[
    SrcType: TrivialRegisterPassable, //, DestType: TrivialRegisterPassable
](src: SrcType) -> DestType:
    return __mlir_op.`kgen.rebind`[_type=DestType](src)


def g[T: TrivialRegisterPassable, v: T]():
    comptime k = rb[Int](v)
    print(k)


def main():
    g[Int, 5]()
    g[Bool, True]()
