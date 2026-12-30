# An evaluated default may read a type pack or a value pack of its function.


def after_types[*Ts: Writable](*args: *Ts, k: Int = len(Ts) + 1) -> Int:
    return k


def of_values[*xs: Int](k: Int = len(xs) + 1) -> Int:
    return k


def main():
    print(after_types(1, 2), after_types("a", k=9), after_types())
    print(of_values[4, 5, 6](), of_values[4](), of_values[4](0))
