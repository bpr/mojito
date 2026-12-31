# expect: field 'pair.first.name' destroyed out of the middle of a value
# Each call consumes the field its receiver names and nothing around it, so both
# fields are missing where `pair` dies. The first is named, down to the field
# that owns memory.
struct Part(Movable):
    var tag: Int
    var name: String

    def __init__(out self, name: String):
        self.tag = 1
        self.name = name

    def close(deinit self):
        pass


struct Pair(Movable):
    var first: Part
    var second: Part

    def __init__(out self):
        self.first = Part("a")
        self.second = Part("b")


def main():
    var pair = Pair()
    pair.first^.close()
    pair.second^.close()
