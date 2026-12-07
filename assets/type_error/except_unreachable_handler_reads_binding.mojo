# expect: may be uninitialized
# An `except` clause no raise reaches, in a `try` whose body raises to
# another clause, binds an error never stored: reading it is a use of an
# uninitialized value, as the pin's lifetime check reports.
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


def main():
    try:
        fa()
    except BErr as e:
        print("B", e)
    except AErr as e:
        print("A", e)
