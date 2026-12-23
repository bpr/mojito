# A capture list cannot take a read-only value by move.


def hold(s: String) -> Int:
    def length() {s^} -> Int:
        return s.byte_length()

    return length()


def main():
    print(hold("b"))
