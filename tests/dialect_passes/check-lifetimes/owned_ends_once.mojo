# An owned value that stays in its register ends once: a `var` argument, a
# store, or its destructor takes it. `owned_ends_once` holds `arms`, whose
# `make()` is dropped by hand in each arm. Each other case is one function of
# this program edited by hand:
# - `owned_dropped_after_one_arm`: `arms`, dropped in one arm and after it.
# - `owned_dropped_twice`, `owned_ended_by_two_deinit_calls`: `uses`, its
#   first value dropped twice, by `mojito.drop_reg` or by its destructor's
#   call.
# - `owned_taken_twice`, `owned_read_after_take`: `uses`, its second value
#   given to `take` twice, or to `look` after `take`.
# - `owned_read_after_store`: `stores`, reading the value it stored.
# - `owned_read_then_taken_by_one_call`, which is accepted, and
#   `owned_taken_then_read_by_one_call`: `shares`, one value for both
#   arguments of a call, which takes its operands in order.
# - `owned_taken_each_iteration`: `loops`, its value made before the loop.
# - `owned_dropped_after_bound_call`: `bound`, dropping the value `absorb`
#   took.


struct Token(ImplicitlyCopyable, RegisterPassable):
    def __init__(out self):
        pass

    def __init__(out self, *, copy: Self):
        pass

    def __deinit__(deinit self):
        pass


trait Absorber:
    def absorb(self, var t: Token):
        ...


@fieldwise_init
struct Sponge(Absorber):
    def absorb(self, var t: Token):
        pass


def make() -> Token:
    return Token()


def look(t: Token):
    pass


def take(var t: Token):
    pass


def look_and_take(t: Token, var u: Token):
    pass


def take_and_look(var t: Token, u: Token):
    pass


def uses():
    look(make())
    take(make())


def stores():
    var t = make()
    look(t)


def shares():
    look_and_take(make(), make())
    take_and_look(make(), make())


def arms(c: Bool):
    look(make())
    if c:
        pass


def loops(c: Bool):
    while c:
        take(make())


def bound[T: Absorber](s: T):
    s.absorb(make())


def main():
    uses()
    stores()
    shares()
    arms(True)
    loops(False)
    bound(Sponge())
