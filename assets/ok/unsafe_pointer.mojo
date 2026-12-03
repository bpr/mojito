# `Pointer[T, origin]` — low-level heap storage. `alloc(n)` reserves n slots;
# `ptr[i]` loads/stores; a copied pointer *aliases* the same storage (unlike a
# value type); `free()` releases it.
from std.memory.alloc import unsafe_alloc

def main():
    var p: Pointer[Int, MutUntrackedOrigin] = unsafe_alloc[Int](4)
    p[0] = 10
    p[1] = 20
    p[2] = 30
    p[2] += 5
    print(p[0], p[1], p[2])
    var q: Pointer[Int, MutUntrackedOrigin] = p
    q[0] = 99
    print(p[0])
    p.unsafe_free()
