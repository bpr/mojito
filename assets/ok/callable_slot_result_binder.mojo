# A compile-time callable slot's open result binder solves from the
# signature of the function bound there: a module function or a static
# method, whose result may be a `String`.
struct Scale:
    @staticmethod
    def triple(var x: Int) -> Int:
        return x * 3

    @staticmethod
    def label(var x: Int) -> String:
        return String("#", x)


def name(var x: Int) -> String:
    return String(x, "!")


def apply[R: Copyable, //, f: def(var Int) thin -> R](x: Int) -> R:
    return f(x)


def main():
    print(apply[Scale.triple](4))
    print(apply[Scale.label](5))
    print(apply[name](6))
