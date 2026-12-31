# A closed `i1` is a parameter's argument at `__mlir_type.i1` and, through
# `Bool`'s implicit constructor, at `Bool`.


struct Flag[b: __mlir_type.i1]:
    comptime value = Bool(Self.b)

    @staticmethod
    def read() -> Bool:
        return Bool(Self.b)


struct Truth[b: Bool]:
    @staticmethod
    def read() -> Bool:
        return Self.b


def raw[b: __mlir_type.i1]() -> Bool:
    return Bool(b)


def truth[b: Bool]() -> Bool:
    return b


def required[a: Bool]() where a:
    print("required")


def main():
    print(Flag[True.__mlir_i1__()].read(), Flag[False.__mlir_i1__()].value)
    print(Truth[False.__mlir_i1__()].read())
    print(raw[False.__mlir_i1__()](), truth[True.__mlir_i1__()]())
    required[True.__mlir_i1__()]()
