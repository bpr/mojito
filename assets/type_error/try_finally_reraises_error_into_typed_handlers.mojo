# expect: unhandled error types in try body: 'Error'
# A `try` without `except` inside a handling body re-raises its body's
# errors unified, here to `Error` for a body that raises nothing, as
# upstream's `parseTryStmt` records its synthesized handler's raise; no
# typed clause takes an `Error`.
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
