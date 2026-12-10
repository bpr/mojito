# An argument bound to a `ref` parameter ranks below one bound `read`, `var`
# without a copy, or through a type parameter, on every candidate, as the pin
# ranks it: below a copy into `var` and a conversion, above the signature
# length. `pick` is upstream's two `rebind` overloads' shape.
def pick[S: TrivialRegisterPassable, //, D: TrivialRegisterPassable](x: S):
    print("pick by value")


def pick[S: AnyType, //, D: AnyType](ref x: S):
    print("pick by ref")


def through_any[T: AnyType](ref x: T):
    pick[T](x)


def through_trp[T: TrivialRegisterPassable](x: T):
    pick[T](x)


def concrete_ref(ref x: Int):
    print("concrete ref")


def concrete_ref[T: AnyType](x: T):
    print("generic read")


def bounded_ref[S: TrivialRegisterPassable](ref x: S):
    print("bounded ref")


def bounded_ref[S: AnyType](x: S):
    print("any read")


def exact_ref(ref x: Int):
    print("exact ref")


def exact_ref(x: Float64):
    print("converting read")


def take(ref x: String):
    print("take ref")


def take(var x: String):
    print("take var")


def main():
    var i = 3
    var s = String("s")
    pick[Int](i)
    pick[String](s)
    through_any(i)
    through_trp(i)
    pick[Int](3)
    concrete_ref(i)
    bounded_ref(i)
    exact_ref(i)
    take(s)
    take(String("t"))
