# The error-taking `__exit__` names the error type it takes, and the body's
# error is of that type.
struct Fault(Movable):
    def __init__(out self):
        pass


struct Ctx:
    var handles: Bool

    def __init__(out self, handles: Bool):
        self.handles = handles

    def __enter__(self) -> Int:
        return 7

    def __exit__(self):
        print("plain")

    def __exit__(self, err: Fault) -> Bool:
        print("fault", self.handles)
        return self.handles


def run(handles: Bool, fail: Bool) raises Fault:
    with Ctx(handles) as value:
        print("body", value)
        if fail:
            raise Fault()
    print("after")


def quiet() raises Fault:
    with Ctx(False) as value:
        print("quiet", value)


def main():
    try:
        quiet()
        run(True, False)
        run(True, True)
        run(False, True)
    except _:
        print("caught")
