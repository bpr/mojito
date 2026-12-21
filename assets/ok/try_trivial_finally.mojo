# A trivial `finally` (`pass`) is copied nowhere, and a `try` without an
# `else` keeps upstream's stub `else`, with an `except` or without one; a
# non-trivial `finally` runs before a `continue` and a `break` leaving it.
#
# Expected output:
#   caught x
#   body 0
#   fin 0
#   fin 1
#   fin 2
#   end


def f(fail: Bool) raises:
    if fail:
        raise Error("x")


def g() raises:
    try:
        f(False)
    finally:
        pass


def main() raises:
    try:
        f(True)
    except e:
        print("caught", e)
    finally:
        pass
    g()
    for i in range(3):
        try:
            if i == 1:
                continue
            if i == 2:
                break
            print("body", i)
        finally:
            print("fin", i)
    print("end")
