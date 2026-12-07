# expect: cannot unpack a value into a variadic argument
# Only a type pack collector (`*args: *Ts`) concatenates an unpacked pack;
# a homogeneous `*xs: Int` takes none.
def h(*xs: Int) -> Int:
    return len(xs)


def relay[*Ts: Intable](*args: *Ts):
    print(h(1, *args))


def main():
    relay(1, 2)
