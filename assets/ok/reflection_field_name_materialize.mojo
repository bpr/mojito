# A field name under a `comptime for` index crosses to runtime explicitly:
# `materialize[names[i]]()` copies the one element, a `comptime` binding of it
# is an implicitly copyable string, and a query spelled in place is a runtime
# call. A bare `names[i]` would materialize the whole name list, which is not
# implicitly copyable. A generic struct's method reads its own names the same
# way.
@fieldwise_init
struct Point:
    var x: Int
    var y: Int


def show[T: AnyType]():
    comptime names = reflect[T].field_names()
    comptime for i in range(len(names)):
        print(materialize[names[i]]())
        comptime name = names[i]
        print(name, reflect[T].field_names()[i])
    var all = materialize[names]()
    print(len(all), all[0])


struct Pair[T: AnyType]:
    var first: Int
    var second: Int

    def __init__(out self):
        self.first = 1
        self.second = 2

    def show_names(self):
        comptime for i in range(2):
            print(reflect[Self].field_names()[i])


def main():
    show[Point]()
    Pair[Bool]().show_names()
