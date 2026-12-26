# A `ref` parameter whose origin's mutability the call infers is an immutable
# access, so it may alias a read argument, another `ref` one, or a read
# receiver, and passing a place to it leaves references into the place valid.
def reads(ref b: String, c: String):
    print(b, c)


def refs(ref b: String, ref c: String):
    print(b, c)


def binder[o: Origin](ref[o] b: String, ref[o] c: String):
    print(b, c)


def named(ref b: String, ref[b] c: String):
    print(b, c)


def declared(ref a: List[Int], ref[origin_of(a)] b: List[Int]) -> Int:
    return len(a) + len(b)


def generic[T: Writable](ref b: T, c: T):
    print(b, c)


def packed[*Ts: Writable](ref b: Int, *rest: *Ts) -> Int:
    return b


def visit(ref names: List[String]):
    pass


def same(ref names: List[String]) -> ref[names] List[String]:
    return names


struct Joined(Movable):
    var text: String

    def __init__(out self, ref x: String, y: String):
        self.text = x + y

    def beside(ref self, c: String):
        print(self.text, c)

    def lends(self, ref c: String):
        print(self.text, c)


def main() raises:
    var s = String("a")
    ref r = s
    reads(s, s)
    reads(r, s)
    refs(s, r)
    binder(s, s)
    named(s, s)
    var xs: List[Int] = [1, 2]
    print(declared(xs, xs))
    generic(s, s)
    var n = 1
    generic(n, n)
    print(packed(n, n))

    var joined = Joined(r, s)
    joined.beside(joined.text)
    joined.lends(joined.text)

    var names: List[String] = ["x", "y"]
    ref first = names[0]
    visit(names)
    print(first)
    ref again = same(names)
    print(first, len(again))

    var chain: Dict[String, String] = {"a": "b", "b": "c"}
    ref key = chain["a"]
    print(chain[key], chain[chain["a"]])
