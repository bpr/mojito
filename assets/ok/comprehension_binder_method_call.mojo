# A method called on a comprehension's borrowed binder takes the element as its
# receiver, over a local list and over a parameter.
@fieldwise_init
struct P(Copyable):
    var n: Int

    def get(self) -> Int:
        return self.n


def lengths(words: List[String]) -> List[Int]:
    return [word.byte_length() for word in words]


def main():
    var ps: List[P] = [P(1), P(2)]
    var got = [item.get() for item in ps]
    print(got[0], got[1])
    var sizes = lengths(["ab", "c"])
    print(sizes[0], sizes[1])
