# A construction through a generic alias that leaves a type parameter
# unbound infers it from the constructor's arguments: `Al[origin=O](...)`
# is `Pointer[_, O](...)`, and `ImmPointer[origin=O](...)` also spells its
# defaulted `address_space`.
comptime Al[T: AnyType, origin: ImmOrigin] = Pointer[T, origin]


def through_alias(p: Pointer[Int, ImmStaticOrigin]) -> Int:
    return Al[origin=ImmStaticOrigin](_mlir_value=p._get_kgen_pointer())[]


def through_imm_pointer(p: Pointer[Int, ImmStaticOrigin]) -> Int:
    return ImmPointer[origin=ImmStaticOrigin](
        _mlir_value=p._get_kgen_pointer()
    )[]


def main():
    var x = 5
    var p = Pointer[Int, ImmStaticOrigin](
        _mlir_value=Pointer(to=x)._get_kgen_pointer()
    )
    print(through_alias(p))
    print(through_imm_pointer(p))
