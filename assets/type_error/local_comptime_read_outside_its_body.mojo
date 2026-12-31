# A body's `comptime` binding does not exist in another body.
# expect: Undefined variable 'N'
struct Buf[n: Int]:
    @staticmethod
    def size() -> Int:
        return Self.n


def first() -> Int:
    comptime N = 3
    return N


def main():
    print(first(), Buf[N].size())
