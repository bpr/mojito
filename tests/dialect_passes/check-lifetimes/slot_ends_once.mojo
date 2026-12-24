# A slot's value ends once. `slot_ends_once` holds `dies`, `loops`,
# `matches`, and `handles`, each destroying `m` by hand before it returns, and
# `part_refilled` holds `refills`, destroying `m.a` by hand before the store
# that refills it. Each other case is one function of this program edited by
# hand:
# - `slot_destroyed_twice`, `slot_read_after_destroy`: `dies`.
# - `slot_destroyed_each_iteration`: `loops`, destroying `m` in its body.
# - `slot_destroyed_after_match`: `matches`, in its first case and after it.
# - `slot_destroyed_in_body_and_handler`: `handles`, before the call that
#   raises and in the handler, and reading `m` nowhere.
# - `part_destroyed_twice`, `slot_destroyed_after_its_part`: `refills`,
#   destroying `m.a`, then `m.a` or `m`, before the store.


struct Token(ImplicitlyCopyable, RegisterPassable):
    def __init__(out self):
        pass

    def __init__(out self, *, copy: Self):
        pass

    def __deinit__(deinit self):
        pass


struct Mem(Movable):
    var a: Token
    var b: Token

    def __init__(out self):
        self.a = Token()
        self.b = Token()

    def __deinit__(deinit self):
        pass


def make() -> Token:
    return Token()


def make_mem() -> Mem:
    return Mem()


def look(m: Mem):
    pass


def risky() raises Token:
    raise Token()


def dies():
    var m = make_mem()
    look(m)


def loops(c: Bool):
    var m = make_mem()
    while c:
        look(m)


def refills():
    var m = make_mem()
    m.a = make()
    look(m)


def matches(c: Bool):
    var m = make_mem()
    match c:
        case True if c:
            look(m)
        case _:
            pass


def handles():
    var m = make_mem()
    try:
        risky()
        look(m)
    except:
        pass


def main():
    dies()
    loops(False)
    refills()
    matches(True)
    handles()
