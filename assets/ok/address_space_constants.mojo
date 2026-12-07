# Upstream's `AddressSpace` (`std.memory.address_space`), exported from
# `std.memory` and the prelude: its named cases print by name and any other
# space as `AddressSpace(N)`, `Int` reads its index, and `==`/`!=` compare
# indices. A parameter defaulted to `.generic` resolves against its type.
# Upstream prints `AddressSpace.generic`, `0`, `True`, `True`,
# `AddressSpace.global`, `AddressSpace.shared`, `AddressSpace.local`,
# `AddressSpace(8)`, `AddressSpace(9)`, `3`, and `0`.
from std.memory import AddressSpace


def index_of[a: AddressSpace = .generic]() -> Int:
    return Int(a)


def main():
    var a = AddressSpace.generic
    print(a)
    print(Int(a))
    print(a == AddressSpace.generic)
    print(a != AddressSpace.global)
    print(AddressSpace.global)
    print(AddressSpace.shared)
    print(AddressSpace.local)
    print(AddressSpace.buffer_resource)
    print(AddressSpace(9))
    print(index_of[AddressSpace.shared]())
    print(index_of())
