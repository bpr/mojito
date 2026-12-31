# Each function leaves behind a value that must be explicitly destroyed, or a
# part of one: `thrown` where `boom` raises past the whole of it, `part_thrown`
# (`part_abandoned_by_a_thrown_error`) past what a call on its first field
# leaves, `loop_end` (`abandoned_by_a_loop_end`) where its iterator is spent,
# which throws nothing, and `two_parts` (`deinit_calls_on_two_fields`) with
# both fields closed and nothing left to destroy whole.
struct Own(Movable):
    def __init__(out self):
        pass

    def __del__(deinit self):
        pass


@explicit_destroy("close it")
struct L(Deinitable where False, Movable):
    var own: Own

    def __init__(out self):
        self.own = Own()

    def close(deinit self):
        pass


@explicit_destroy("finish it")
struct Pair(Deinitable where False, Movable):
    var a: L
    var b: L

    def __init__(out self):
        self.a = L()
        self.b = L()


struct Steps(Iterable, Iterator, Movable):
    comptime Element = Bool
    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ] = Self

    def __init__(out self):
        pass

    def __iter__(ref self) -> Self:
        return Self()

    def __next__(mut self) raises StopIteration -> Bool:
        return True


def boom() raises:
    pass


def thrown(var l: L) raises:
    boom()
    l^.close()


def part_thrown(var pair: Pair) raises:
    pair.a^.close()
    boom()
    pair.b^.close()


def loop_end(var l: L):
    for _ in Steps():
        pass


def two_parts(var pair: Pair):
    pair.a^.close()
    pair.b^.close()


def main():
    pass
