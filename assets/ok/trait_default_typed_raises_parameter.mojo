# A trait default whose `raises E` names its own type parameter is inherited:
# the conformer's copy matches the requirement, and `E` binds from the
# callable at each call, `Never` for a nonraising one and `Error` for a
# bare `raises`.


trait Folds(Movable):
    def total(self) -> Int:
        ...

    def fold_total[
        E: AnyType, //, A: Movable
    ](self, var initial: A, folder: Some[def(var A, var Int) raises E -> A]) raises E -> A:
        return folder(initial^, self.total())


struct K(Folds):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def total(self) -> Int:
        return self.n


def add(var a: Int, var b: Int) -> Int:
    return a + b


def checked_add(var a: Int, var b: Int) raises -> Int:
    if b > 10:
        raise Error("too big")
    return a + b


def main():
    print(K(4).fold_total(1, add))
    try:
        print(K(4).fold_total(1, checked_add))
        print(K(40).fold_total(1, checked_add))
    except e:
        print("caught", e)
