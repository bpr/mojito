# expect: use of invalidated interior reference 'v["value"]'
# `Variant.unsafe_get` returns a reference at the `v["value"]` interior, so
# reassigning the Variant to another alternative stales it: the reference
# would otherwise read an `Int` out of a `String` payload.
from std.utils import Variant


def main():
    var v = Variant[Int, String](5)
    ref x = v.unsafe_get[Int]()
    v = String("a")
    print(x)
