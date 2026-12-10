# expect: ambiguous overloaded call
# Two candidates binding the argument to a `ref` parameter alike tie on the
# `ref` term (`assets/ok/overload_read_over_ref.mojo`), and a bound alone
# never ranks, so the call is ambiguous, as at the pin.
def f[S: TrivialRegisterPassable](ref x: S):
    print("trp")


def f[S: AnyType](ref x: S):
    print("any")


def main():
    var i = 3
    f(i)
