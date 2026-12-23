# An `IntLiteral` beside a `FloatLiteral` folds at compile time, on either
# side of `+`, `-`, `*`, and `/`, and the result is a `FloatLiteral` read as a
# value, a parameter, and a condition.
comptime tau = 2 * 3.5
comptime gap = 10 - 2.5
comptime ratio = 7 / 2.0


def half[x: FloatLiteral]() -> Float64:
    return x / 2


def main():
    var y = tau
    print(y, tau + 1, half[tau](), -tau)
    print(gap, ratio, 1 + gap, 0.5 * 4)
    if tau > 6:
        print("big")
