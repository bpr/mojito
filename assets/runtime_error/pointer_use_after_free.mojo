# expect: use after
from std.memory.alloc import unsafe_alloc

def main():
    var pointer = unsafe_alloc[Int](1)
    var view = pointer
    pointer.unsafe_free()
    print(view[0])
