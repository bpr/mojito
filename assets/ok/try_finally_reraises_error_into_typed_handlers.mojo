# A `try` without `except` whose body raises nothing passes nothing on, as
# upstream's `emitErrorForwardingHandlers` gives it one unreachable handler,
# so typed clauses around it take every error there is.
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
        try:
            print("body")
        finally:
            print("fin")
        fa()
    except AErr as e:
        print("A", e)
