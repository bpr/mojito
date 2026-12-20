struct S[n: Int]:
    @staticmethod
    def st() -> Int:
        return 7

    @staticmethod
    def reads() -> Int:
        return Self.n

    @staticmethod
    def chained() -> Int:
        return Self.st() + 1


struct P[a: Int, b: Int]:
    @staticmethod
    def first() -> Int:
        return Self.a


def caller[n: Int]() -> Int:
    return S[n].st()


def main():
    print(S[1].reads(), S[2].chained(), P[3, 4].first(), caller[5]())
