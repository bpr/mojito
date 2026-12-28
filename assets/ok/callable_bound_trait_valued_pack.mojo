# A `def[...]` parameter over a trait-valued binder and a pack it bounds takes a
# function of the same signature, whichever declaration owns the binders.


def count[Tr: type_of(AnyType), //, *Ts: Tr]() -> Int:
    return Ts.length


def total[Kind: type_of(AnyType), //, *Us: Kind]() -> Int:
    return Us.length + 1


def accepted[F: def[Tr: type_of(AnyType), //, *Ts: Tr]() thin -> Int]() -> Int:
    return 7


def main():
    print(accepted[count]())
    print(accepted[total]())
