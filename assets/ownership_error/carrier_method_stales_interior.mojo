# expect: invalidated interior reference
# A method of a carrier reaches the mutable origin its receiver's type names,
# so `a.get()` ends the element reference `p[][1]` names before the sum reads
# it.
@fieldwise_init
struct P[m: Bool, //, o: Origin[mut=m]]:
    var src: Pointer[List[Int], Self.o]

    def get(self) -> Int:
        return self.src[][0]


def main():
    var xs: List[Int] = [1, 2]
    var p = Pointer(to=xs)
    var a = P(Pointer(to=xs))
    print(p[][1] + a.get())
