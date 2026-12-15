# A bare place in a `ref [...]` clause names that place's origin, as
# `origin_of` does, and a read `Int` has no memory origin to name.
# expect: value of type 'Int' doesn't have a memory origin in origin specifier
def pick(x: Int) -> ref [x] Int:
    return x


def main():
    print(pick(3))
