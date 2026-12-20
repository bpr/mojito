@fieldwise_init
struct S[n: Int](ImplicitlyCopyable):
    var v: Int

    def get(self) -> Int:
        def bump(y: Int) -> Int:
            return y + 1

        return bump(self.v)

    def reads(self) -> Int:
        def bump(y: Int) -> Int:
            return y + Self.n

        return bump(self.v)


def main():
    var s = S[3](4)
    print(s.get(), s.reads())
