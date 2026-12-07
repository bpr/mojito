# Runtime and compile-time `guard` statements, as the pin runs them: a
# boolean or `case` condition whose bindings the rest of the block sees, an
# `else` that leaves by `return`, `continue`, `break`, or `raise`, a binding
# into a temporary subject and a consuming `var` binding, and `comptime
# guard`, whose continuation is nested as its `comptime if` arm.
@fieldwise_init
struct Point(ImplicitlyCopyable):
    var x: Int
    var y: Int


@fieldwise_init
struct Outer(ImplicitlyCopyable):
    var inner: Point


struct Tracked(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v
        print("init", v)

    def __deinit__(deinit self):
        print("del", self.v)


def make_pair(a: Int, b: Int) -> Tuple[Int, Int]:
    return (a, b)


def boolean_guard(c: Bool) -> Int:
    guard c else:
        return 0
    return 1


def tuple_guard(pair: Tuple[Int, Int]) -> Int:
    guard case (0, value) = pair else:
        return -1
    return value * 2


def struct_guard(p: Point) -> Int:
    guard case Point(x=0, y=yv) = p else:
        return -1
    return yv


def temporary_field_guard(n: Int) -> Int:
    guard case Point(x=0, y=yv) = Outer(Point(0, n)).inner else:
        return -1
    return yv


def var_guard(pair: Tuple[Int, Int]) -> Int:
    guard case (var a, 1) = pair else:
        return -1
    a += 10
    return a


def ref_guard() -> Int:
    var pair = (0, 5)
    guard case (0, ref second) = pair else:
        return -1
    second += 1
    return pair[1]


def loop_guards() -> Int:
    var total = 0
    for i in range(8):
        guard i % 2 == 0 else:
            continue
        guard i < 6 else:
            break
        total += i
    return total


def raising_guard(n: Int) raises -> Int:
    guard n > 0 else:
        raise "not positive"
    return n


def consume_guard(flag: Bool) -> Int:
    guard case (var t, True) = (Tracked(7), flag) else:
        print("miss")
        return -1
    print("bound", t.v)
    return t.v


def nested_guard(pair: Tuple[Int, Int], c: Bool) -> Int:
    if c:
        guard case (1, b) = pair else:
            return -100
        print("nested", b)
    return 7


def comptime_bool[n: Int]() -> Int:
    comptime guard n > 0 else:
        return 0
    return n


def comptime_case[pair: Tuple[Int, Int]]() -> Int:
    comptime guard case (0, value) = pair else:
        return -1
    return value


def comptime_chain[T: AnyType, enabled: Bool]() -> String:
    comptime guard enabled else:
        return "off"
    comptime guard case == Int = T else:
        return "other"
    return "integer"


def main() raises:
    print(boolean_guard(True), boolean_guard(False))
    print(tuple_guard((0, 21)), tuple_guard((1, 21)))
    print(struct_guard(Point(0, 4)), struct_guard(Point(1, 4)))
    print(temporary_field_guard(9))
    print(var_guard((2, 1)), var_guard((2, 2)))
    print(ref_guard())
    print(loop_guards())
    print(raising_guard(3))
    try:
        _ = raising_guard(0)
    except e:
        print("caught", e)
    print(consume_guard(True))
    print(consume_guard(False))
    print(nested_guard((1, 2), True), nested_guard((0, 2), True), nested_guard((0, 2), False))
    print(comptime_bool[3](), comptime_bool[-1]())
    print(comptime_case[(0, 9)](), comptime_case[(1, 9)]())
    print(comptime_chain[Int, True](), comptime_chain[String, True](), comptime_chain[Int, False]())
