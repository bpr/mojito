# expect: unhandled error types in try body: 'BErr'
# A raise no `except` clause takes is an error at the `try`, as upstream's
# `parseTryStmt` reports the types still pending after its clauses.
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
        fb()
    except AErr as e:
        print("A", e)
