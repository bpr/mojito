# A `with` in a loop marks the storage of its manager's error initialized on
# each iteration, which ends it on each path: the slot is stored to the first
# time and marked again the next, so a mark of a whole slot reads nothing.
struct Boom(Movable):
    def __init__(out self):
        pass


struct H(Movable):
    def __init__(out self):
        pass

    def __enter__(self):
        pass

    def __exit__(self):
        pass

    def __exit__(self, err: Boom) -> Bool:
        return True


def might() raises Boom:
    pass


def go(c: Bool) raises Boom:
    while c:
        with H():
            might()
