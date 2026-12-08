# A call that leaves out a read parameter whose default constructs a struct
# that is not `Deinitable` abandons that default temporary; a `var`
# parameter would own it instead.
# expect: '(expression temporary)' abandoned without being explicitly destroyed: type 'Res' does not conform to 'Deinitable' and must be explicitly destroyed
struct Res(Deinitable where False, Movable):
    var id: Int

    def __init__(out self):
        self.id = 3


def read_id(r: Res = Res()) -> Int:
    return r.id


def main():
    print(read_id())
