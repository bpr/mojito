# `guard case .some(x) = o` over the bundled `Optional`: a read binding,
# a `ref` binding written through, a `var` binding over a call result, and
# the payload-free `none` case.
def double(o: Optional[Int]) -> Int:
    guard case .some(x) = o else:
        return -1
    return x * 2


def raising(o: Optional[Int]) raises -> Int:
    guard case .some(v) = o else:
        raise "none"
    return v


def bump() -> Int:
    var maybe = Optional(10)
    guard case .some(ref v) = maybe else:
        return -1
    v += 5
    return maybe.value()


def make(n: Int) -> Optional[String]:
    if n > 0:
        return String("x") * n
    return None


def owned(n: Int) -> String:
    guard case .some(var s) = make(n) else:
        return "empty"
    s += "!"
    return s


def is_none(o: Optional[Int]) -> Bool:
    guard case .none = o else:
        return False
    return True


def main() raises:
    print(double(Optional(21)), double(None))
    print(raising(Optional(4)))
    try:
        _ = raising(None)
    except e:
        print("caught", e)
    print(bump())
    print(owned(3), owned(0))
    print(is_none(None), is_none(Optional(1)))
