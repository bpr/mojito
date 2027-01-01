# Values that die at one point are destroyed latest declared first, and each
# is declared where its statement stands: a temporary a `ref` keeps alive, a
# loop's iterator, a handler's error, and a `var` beside them.
@fieldwise_init
struct Noisy(Copyable, Movable):
    var name: String

    def __deinit__(deinit self):
        print("del", self.name)

    def view(ref self) -> ref[self.name] String:
        return self.name


def made(name: String) -> Noisy:
    return Noisy(name)


def show(a: String, b: String):
    print(a, b)


def show_three(a: String, b: String, c: String):
    print(a, b, c)


def several(a: Noisy) -> List[Noisy]:
    var items: List[Noisy] = [Noisy(a.name + "0"), Noisy(a.name + "1")]
    return items^


def raising(a: Noisy, fail: Bool) raises -> Noisy:
    if fail:
        raise Error("failed " + a.name)
    return Noisy(a.name + "!")


def straight_line():
    var a, b = (made("a"), made("b"))
    ref v = made("temporary").view()
    var c = made("c")
    show_three(v, a.name + b.name, c.name)


def loops():
    ref v = made("held").view()
    for x in several(made(v)):
        ref w = made("inner").view()
        var y = made("y")
        show_three(x.name + v, w, y.name)
    var names = [
        x.name + made("z").name
        for x in several(made("c"))
        if x.name != made("n").name
    ]
    show(names[0], names[1])
    var i = 0
    while i < 2:
        ref w = made("while").view()
        var y = made("y")
        show(w, y.name)
        i += 1


def handlers() raises:
    try:
        ref v = made("try").view()
        var b = raising(made("raised"), True)
        show(v, b.name)
    except first:
        ref v = made("handler").view()
        var c = made("c")
        show_three(String(first), v, c.name)
    try:
        ref v = made("second").view()
        var b = raising(made("kept"), False)
        show(v, b.name)
    except first:
        show("no", String(first))
    else:
        ref v = made("else").view()
        var d = made("d")
        show(v, d.name)
    finally:
        ref v = made("finally").view()
        var d = made("d")
        show(v, d.name)


def matched():
    match made("subject"):
        case ref s:
            ref v = made("arm").view()
            var g = made("g")
            show_three(s.name, v, g.name)


def main() raises:
    straight_line()
    loops()
    handlers()
    matched()
