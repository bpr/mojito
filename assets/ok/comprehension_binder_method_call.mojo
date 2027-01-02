# A method called on a comprehension's borrowed binder takes the element as its
# receiver, over a local list and over a parameter. An operator of the element
# converts an operand from the binder.
@fieldwise_init
struct P(Copyable):
    var n: Int

    def get(self) -> Int:
        return self.n


def lengths(words: List[String]) -> List[Int]:
    return [word.byte_length() for word in words]


def doubled(words: List[String]) -> List[String]:
    return [word + word for word in words]


def keyed(words: List[String]) -> Dict[String, Int]:
    return {word + word: word.byte_length() for word in words}


def main() raises:
    var ps: List[P] = [P(1), P(2)]
    var got = [item.get() for item in ps]
    print(got[0], got[1])
    var sizes = lengths(["ab", "c"])
    print(sizes[0], sizes[1])
    var twice = doubled(["ab", "c"])
    print(twice[0], twice[1])
    print(keyed(["ab", "c"])["abab"])
