# expect: expression must be mutable for in-place operator destination
# Ordinary overload resolution selects the by-value `rebind` overload for a
# `TrivialRegisterPassable` operand, and its result is not a place, so it
# cannot be an in-place operator's destination.
def main():
    var v = 3
    rebind[Int](v) += 1
    print(v)
