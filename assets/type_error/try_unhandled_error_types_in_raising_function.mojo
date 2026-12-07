# expect: unhandled error types in try body: 'BErr'
# An error type no `except` clause takes is an error even in a raising
# function: upstream's `parseTryStmt` does not propagate a pending type.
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


def run() raises:
    try:
        fa()
        fb()
    except AErr as e:
        print("A", e)


def main() raises:
    run()
