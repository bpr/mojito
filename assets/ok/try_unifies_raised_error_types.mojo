# A `try` with an `except` binds the type its body's raises unify to, as
# upstream's `RaiseContext::finalizeErrorSlots` does: the pairwise common
# type of the distinct raised types in first-raise order, else `Error` when
# every raised type converts to it, else `Error` for a body that raises
# nothing. Each raise of another type converts to the unified one where it
# raises: a call through its error region, a `raise` through its operand's
# implicit conversion. The pin prints the same lines. A typed common type
# (`AErr` converting to `CErr`) and an inner handler's typed re-raise are
# pinned by `tests/evaluator_test.rs`, since natively a caught typed error
# with fields stops the backend (R2093).
from std.reflection.type_info import _unqualified_type_name as type_name


def cond() -> Bool:
    return True


@fieldwise_init
struct AErr(Writable):
    var code: Int


@fieldwise_init
struct BErr(Writable):
    var msg: String


def fa() raises AErr:
    raise AErr(1)


def fb() raises BErr:
    raise BErr("b")


def fi() raises Int:
    raise 7


def ff() raises Float32:
    raise 2.5


def fe() raises:
    raise "plain"


def main():
    # No common type: every raise converts to `Error`.
    try:
        fa()
        fb()
    except e:
        print(type_name[type_of(e)](), e)
    try:
        fb()
        fa()
    except e:
        print(type_name[type_of(e)](), e)
    try:
        fa()
        fe()
    except e:
        print(type_name[type_of(e)](), e)
    try:
        fi()
        ff()
    except e:
        print(type_name[type_of(e)](), e)
    # A `raise` statement is a raise site too.
    try:
        if cond():
            raise AErr(3)
        fb()
    except e:
        print(type_name[type_of(e)](), e)
    try:
        fi()
        raise 3.5
    except e:
        print(type_name[type_of(e)](), e)
    # A loop body's call raises into the enclosing `try`.
    try:
        for i in range(2):
            if i == 1:
                fb()
        fa()
    except e:
        print(type_name[type_of(e)](), e)
    # An unnamed handler, and a `finally`.
    try:
        fa()
        fb()
    except:
        print("caught bare")
    try:
        fi()
        fb()
    except e:
        print(type_name[type_of(e)](), e)
    finally:
        print("finally")
    # A nested `def` raises into its own error, not into the `try` its
    # declaration sits in.
    try:

        def inner() raises AErr:
            fa()
            raise AErr(2)

        fb()
        inner()
    except e:
        print(type_name[type_of(e)](), e)
