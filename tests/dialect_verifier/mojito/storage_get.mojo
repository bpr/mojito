# A read of a tuple's element by an index only the run knows, as an
# elaborated body holds one. The emitter calls the tuple's accessor, so the
# `mojito.storage_get` in `reads` is written by hand. The `storage_get_*` error cases are this module with
# the storage, the index, or the result edited.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass


def reads(t: Tuple[Reg, Int], i: Int) -> Reg:
    return t[0]


def main():
    _ = reads((Reg(), 1), 0)
    print("ok")
