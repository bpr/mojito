# A raise naming the outer `try` leaves the inner one and gets the inner
# `finally`; a raise naming the inner `try` enters its own handler and
# does not; the handler's `lit.try_yield` gets it.
def fail(c: Bool) raises:
    if c:
        raise Error("x")


def g(x: Int):
    pass


def f(c: Bool):
    try:
        try:
            fail(c)
        except:
            g(1)
            fail(c)
        finally:
            g(2)
    except:
        g(3)


def main():
    f(True)
