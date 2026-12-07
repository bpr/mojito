# `Optional`'s and `OptionalReg`'s cases matched as the pin's enum cases:
# the payload-free `none` written bare through a parameter, a `for`
# reference, and an imported `OptionalReg`; a bare `.some` testing only the
# case; a nested `.some(.none)`; and a `guard case`.
from std.collections import OptionalReg

def describe(value: Optional[Int]) -> String:
    match value:
        case .none:
            return String("none")
        case .some(number):
            return String("some(", number, ")")

def main():
    print(describe(Optional[Int]()))
    print(describe(Optional[Int](7)))
    for item in [Optional[Int](3), Optional[Int]()]:
        match item:
            case .none:
                print("loop none")
            case .some:
                print("loop some")
    var register = OptionalReg[Int]()
    match register:
        case .none:
            print("register none")
        case .some(_):
            print("register some")
    var r2 = OptionalReg[Int](5)
    if case .some(v) = r2:
        print("reg", v)
    var nested = Optional(Optional[Int]())
    match nested:
        case .some(.none):
            print("some(none)")
        case .some(.some(x)):
            print(x)
        case .none:
            print("none")
    guard case .some(k) = Optional(9) else:
        return
    print(k)
