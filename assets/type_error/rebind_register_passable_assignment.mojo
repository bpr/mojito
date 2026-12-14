# expect: expression must be mutable in assignment
# Ordinary overload resolution selects the by-value `rebind` overload for a
# `TrivialRegisterPassable` operand, and its result is not a place, so it
# cannot be assigned to.
def main():
    var v = 3
    rebind[Int](v) = 4
    print(v)
