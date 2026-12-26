# expect: access path does not resolve to an origin
# A `read x: Int` arrives in a register and names no caller storage.
def f(x: Int) __accesses(none x):
    pass


def main():
    pass
