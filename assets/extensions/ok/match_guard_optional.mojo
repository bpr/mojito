# `guard case .Some(x) = o` over the bundled `Optional`, whose cases are
# `UnionLike` under upstream's enum proposal (the pin spells them `.some`,
# which it does not declare as cases; `docs/non-goals.md`): a read binding,
# a `ref` binding written through, a `var` binding over a call result, and
# the `None` case.
def double(o: Optional[Int]) -> Int:
    guard case .Some(x) = o else:
        return -1
    return x * 2


def raising(o: Optional[Int]) raises -> Int:
    guard case .Some(v) = o else:
        raise "none"
    return v


def bump() -> Int:
    var maybe = Optional(10)
    guard case .Some(ref v) = maybe else:
        return -1
    v += 5
    return maybe.value()


def make(n: Int) -> Optional[String]:
    if n > 0:
        return String("x") * n
    return None


def owned(n: Int) -> String:
    guard case .Some(var s) = make(n) else:
        return "empty"
    s += "!"
    return s


def is_none(o: Optional[Int]) -> Bool:
    guard case .None() = o else:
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
