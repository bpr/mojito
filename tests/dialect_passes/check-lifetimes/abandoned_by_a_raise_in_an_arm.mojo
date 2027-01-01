# `r` is left behind by either call that raises. The first arm's is reported,
# as upstream's `DestructorInsertion` scans an `if` that has no `elif`.
struct Boom(Movable):
    def __init__(out self):
        pass


@explicit_destroy("close it")
struct R(Deinitable where False):
    def __init__(out self):
        pass

    def close(deinit self):
        pass


def might() raises Boom:
    pass


def other() raises Boom:
    pass


def go(c: Bool) raises Boom:
    var r = R()
    if c:
        might()
    else:
        other()
    r^.close()
