def is_big(k: Int) -> Bool:
    return k > 10


def scaled[n: Int, m: Int](x: Int = m * 2) -> Int:
    return x + n


def pick[n: Int, m: Int]() -> Int:
    comptime pair = [m, m]
    comptime if is_big(pair[0]):
        return n
    return n + 1


def main():
    print(scaled[1, 2](), scaled[1, 2](5), pick[3, 20](), pick[3, 4]())
