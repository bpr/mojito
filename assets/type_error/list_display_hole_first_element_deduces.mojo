# expect: no constructor overload matches
# A bare `List` display deduces `T` from its first element through its
# literal constructor call, so `Int8(1)` does not convert to `Int`.
def main():
    var k: List = [2, Int8(1)]
    print(k[0])
