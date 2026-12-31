# expect: 'pair' abandoned without being explicitly destroyed: finish the pair
# `boom`'s error leaves `pair` behind with its first field closed. What is left
# has no destructor to run, so the whole value is reported, and not the field.
@explicit_destroy("close the part")
struct Part(Movable, Deinitable where False):
    var name: String

    def __init__(out self, name: String):
        self.name = name

    def close(deinit self):
        pass


@explicit_destroy("finish the pair")
struct Pair(Movable, Deinitable where False):
    var first: Part
    var second: Part

    def __init__(out self):
        self.first = Part("a")
        self.second = Part("b")


def boom(n: Int) raises -> Int:
    return n


def main() raises:
    var pair = Pair()
    pair.first^.close()
    print(boom(1))
    pair.second^.close()
