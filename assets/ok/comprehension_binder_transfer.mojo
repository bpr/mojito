# A loop or comprehension binder neither `var` nor `ref` over an owning
# iteration (`items^`) holds each yielded element in its own memory, as
# upstream binds it like an `imm` argument: the name cannot be assigned, but
# a `^` moves the element out, and an element not moved is destroyed at the
# iteration's end.
@fieldwise_init
struct Noisy(Movable):
    var n: Int

    def __deinit__(deinit self):
        print("del", self.n)


def take(var s: Noisy):
    print("took", s.n)


def noisy_list() -> List[Noisy]:
    var items = List[Noisy]()
    items.append(Noisy(1))
    items.append(Noisy(2))
    items.append(Noisy(3))
    return items^


def main():
    var items: List[String] = [String("a"), String("b")]
    var moved = [x^ for x in items^]
    print(len(moved), moved[0], moved[1])

    var rows: List[List[String]] = [[String("c")], [String("d"), String("e")]]
    var flat = [y^ for row in rows^ for y in row^]
    print(len(flat), flat[2])

    var keys: List[String] = [String("k"), String("")]
    var d = {k^: 1 for k in keys^ if k.byte_length() > 0}
    print(len(d))

    var appended = List[String]()
    for s in moved^:
        appended.append(s^)
    print(len(appended), appended[1])

    for x in noisy_list():
        if x.n == 2:
            take(x^)
        else:
            print("kept", x.n)
    print("done")
