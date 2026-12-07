# A literal left operand that `Int`'s comparison does not take compares
# through the right operand's mirrored method, as upstream's
# `emitBinOpCall` reflects it: `3 < UInt(4)` is `UInt(4).__gt__(3)`, and
# `3 == UInt(3)` is `UInt(3).__eq__(3)`.
def main():
    print(3 < UInt(4), 3 == UInt(3))
