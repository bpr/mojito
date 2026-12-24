# A bare `return` inside a `try` returns the named result, or an
# initializer's `out self`, as it stands there.


struct Pair(TrivialRegisterPassable):
    var x: Int

    def __init__(out self, fails: Bool):
        self.x = 0
        try:
            self.x = risky(fails)
            return
        except:
            self.x = 5


def risky(fails: Bool) raises -> Int:
    if fails:
        raise Error("failed")
    return 7


def result(fails: Bool, out r: Int):
    r = 1
    try:
        r = risky(fails)
        return
    except:
        r = 4
        return


def text(fails: Bool, out r: String):
    r = "start"
    try:
        r = String(risky(fails))
        return
    except e:
        r = String(e)
    finally:
        print("finally")


def main():
    print(result(False), result(True))
    print(Pair(False).x, Pair(True).x)
    print(text(False), text(True))
