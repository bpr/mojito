# A `@__transparent_wrapper` struct presents itself as its one field: it
# constructs, passes, returns, and reads its field as any other struct.
@fieldwise_init
@__transparent_wrapper
struct Meters(TrivialRegisterPassable, Writable):
    var v: Int


@always_inline
def longer(a: Meters, b: Meters) -> Meters:
    if a.v < b.v:
        return b
    return Meters(a.v + 0)


@no_inline
def total(a: Meters, b: Meters) -> Meters:
    return Meters(a.v + b.v)


def main():
    var m = Meters(3)
    print(m.v)
    print(longer(m, Meters(5)).v)
    print(total(m, Meters(4)).v)
