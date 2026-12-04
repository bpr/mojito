# unsafe_deinit on uninitialized storage is upstream UB: the payload's
# destructor reads an undefined value. The VM traps deterministically.
# expect: read of uninitialized MaybeUninit storage
from std.memory import MaybeUninit

struct Recorder(Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __deinit__(deinit self):
        print("deinit", self.id)

def main():
    var a = MaybeUninit[Recorder]()
    a^.unsafe_deinit()
