# A `deinit` receiver of a memory-only type, passed by the address of its
# storage. `call_deinit_receiver_by_value` is this module passing the value
# `make` returns.


struct Mem(Movable):
    def __init__(out self):
        pass

    def finish(deinit self):
        pass


def make() -> Mem:
    return Mem()


def ends():
    make().finish()


def main():
    ends()
