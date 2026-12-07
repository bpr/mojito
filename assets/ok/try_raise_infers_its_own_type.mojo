# Inside a `try` that handles it, a `raise` raises its operand's own
# materialized type, as upstream's `parseRaiseStmt` stores into an
# unresolved error slot: `raise 7` raises an `Int` and `raise "x"` a
# `String`, which the handler binds when nothing else raises, and which
# converts to `Error` when another raise forces the fallback. The pin
# prints the same lines. `raise 7` binding an `Int` is pinned by
# `tests/evaluator_test.rs` (natively a caught `Int` stops the backend,
# R2093).
from std.reflection.type_info import _unqualified_type_name as type_name


def cond() -> Bool:
    return True


def fs() raises String:
    raise String("s")


@fieldwise_init
struct AErr(Writable):
    var code: Int


def fa() raises AErr:
    raise AErr(1)


def main():
    try:
        raise "x"
    except e:
        print(type_name[type_of(e)](), e)
    try:
        raise "y"
    except e:
        var s: String = e
        print(s)
    try:
        raise String("z")
    except e:
        var s: String = e
        print(s)
    try:
        if cond():
            raise "w"
        fs()
    except e:
        print(type_name[type_of(e)](), e)
    try:
        if cond():
            raise "v"
        fa()
    except e:
        print(type_name[type_of(e)](), e)
