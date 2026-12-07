# Upstream's `SIMD.try_cast`, the checked counterpart of `cast`: an element
# outside the target dtype's range, or a signedness change that flips a
# sign, raises `TryCastSIMDError`, a typed error a `raises TryCastSIMDError`
# function declares, as at the pin.
from std.simd import TryCastSIMDError

def narrow(x: Int64) raises TryCastSIMDError -> UInt16:
    return x.try_cast[.uint16]()

def main() raises:
    var count = Int64(300)
    print(count.try_cast[.uint16]())
    try:
        _ = SIMD[.int32, 4](1, 2, 3, 256).try_cast[.uint8]()
    except e:
        print(e)
    try:
        _ = Int8(-1).try_cast[.uint16]()
    except e:
        print("neg:", e)
    try:
        _ = UInt8(200).try_cast[.int8]()
    except e:
        print("wrap:", e)
    try:
        print(narrow(70000))
    except e:
        print("typed:", e)
    print(SIMD[.uint8, 2](1, 2).try_cast[.int64]())
