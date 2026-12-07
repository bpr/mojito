# The library's constants and enum-like members are `snake_case`, as
# upstream renamed them in `62c558e94c`: `SIMD`'s and `Bool`'s `max`/`min`,
# `String`'s character classes, and the `FastMathFlag`, `Ordering`, and
# `AddressSpace` cases, whose `String()`, `repr()`, and case patterns use
# the new names. The uppercase names remain as deprecated aliases.
from std.atomic import Ordering
from std.memory import AddressSpace
from std.simd import FastMathFlag


def flag_name(flag: FastMathFlag) -> String:
    match flag:
        case .contract:
            return "contract"
        case .none:
            return "none"
        case _:
            return "other"


def space_name(space: AddressSpace) -> String:
    match space:
        case .global:
            return "global"
        case .shared:
            return "shared"
        case _:
            return "other"


def main():
    print(Int.max, Int.min, UInt8.max, Bool.max, Bool.min)
    print(Float32.max, Float32.min, Int8.max_finite, Int8.min_finite)
    print(Float32.max_finite == Float32(3.4028235e38))
    print(String.digits, String.hex_digits, String.oct_digits)
    print(String.ascii_lowercase, String.ascii_uppercase)
    print(String.ascii_letters)
    print(String.punctuation)
    print(String.printable.byte_length())
    print(String(FastMathFlag.contract), repr(FastMathFlag.fast))
    print(FastMathFlag.none, flag_name(.contract), flag_name(.none))
    print(flag_name(FastMathFlag.afn))
    print(Ordering.sequential, repr(Ordering.acquire_release))
    print(AddressSpace.generic, AddressSpace.global, AddressSpace.shared)
    print(AddressSpace.constant, AddressSpace.local)
    print(AddressSpace.shared_cluster, AddressSpace.buffer_resource)
    print(space_name(.global), space_name(.shared), space_name(.local))
    print(Int.MAX == Int.max, Bool.MIN == Bool.min, String.DIGITS)
    print(FastMathFlag.CONTRACT == FastMathFlag.contract)
    print(Ordering.RELAXED, AddressSpace.GENERIC)
    print(Float32(2.0).fma[FastMathFlag.contract](3.0, 1.0))
