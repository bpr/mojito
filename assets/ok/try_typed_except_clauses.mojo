# Several `except` clauses route each raise to the first clause that takes
# its type, as upstream's `parseTryStmt` routes them since `68718f4f63`:
# `except T as e:` takes an error that converts implicitly to `T`,
# `except NAME:` filters by `NAME` when it names exactly one struct (an
# alias or a local is the legacy binding), and a final catch-all takes the
# rest, unified. A `try` without `except` inside a handling body re-raises
# its body's errors as one unified type. The pin prints the same lines.
# Typed errors with fields are pinned by `tests/evaluator_test.rs`, since
# natively a caught typed error with fields stops the backend (R2093).
from std.reflection.type_info import _unqualified_type_name as type_name


@fieldwise_init
struct AErr(Writable):
    pass


@fieldwise_init
struct BErr(Writable):
    pass


def fa() raises AErr:
    raise AErr()


def fb() raises BErr:
    raise BErr()


def fs() raises String:
    raise String("s")


def two_handlers(k: Int):
    try:
        if k == 0:
            fa()
        else:
            fb()
    except AErr as e:
        print("A", e)
    except BErr as e:
        print("B", e)


def typed_then_rest(k: Int):
    try:
        if k == 0:
            fa()
        elif k == 1:
            fb()
        else:
            fs()
    except AErr as e:
        print("A", e)
    except e:
        print("rest", type_name[type_of(e)](), e)


def converts_to_error():
    try:
        fa()
    except Error as e:
        print("Error", type_name[type_of(e)](), e)


def bare_struct_names(k: Int):
    try:
        if k == 0:
            fa()
        else:
            fb()
    except AErr:
        print("A bare")
    except BErr:
        print("B bare")


comptime AliasOfA = AErr


def alias_binds():
    try:
        fa()
    except AliasOfA:
        print("alias binds", AliasOfA)


def local_binds():
    var BErr2 = 5
    BErr2 += 1
    try:
        fa()
    except BErr2:
        print("local binds", BErr2)


def raises_or_not(k: Int):
    try:
        if k == 0:
            raise AErr()
        elif k == 1:
            raise "str"
        print("no raise")
    except AErr as e:
        print("A", e)
    except String as s:
        print("S", s)
    else:
        print("else")
    finally:
        print("finally")


def handler_raises():
    try:
        try:
            fa()
        except AErr as e:
            print("A", e)
            raise BErr()
    except e:
        print("outer", type_name[type_of(e)](), e)


def in_a_loop():
    try:
        for i in range(3):
            if i == 1:
                fa()
        fb()
    except AErr as e:
        print("loop A", e)
    except BErr as e:
        print("loop B", e)


def nested_finally(k: Int):
    try:
        try:
            if k == 0:
                fa()
            print("inner done")
        finally:
            print("fin")
        fb()
    except e:
        print("nested", type_name[type_of(e)](), e)


def main():
    two_handlers(0)
    two_handlers(1)
    typed_then_rest(0)
    typed_then_rest(1)
    typed_then_rest(2)
    converts_to_error()
    bare_struct_names(0)
    bare_struct_names(1)
    alias_binds()
    local_binds()
    raises_or_not(0)
    raises_or_not(1)
    raises_or_not(2)
    handler_raises()
    in_a_loop()
    nested_finally(0)
    nested_finally(1)
