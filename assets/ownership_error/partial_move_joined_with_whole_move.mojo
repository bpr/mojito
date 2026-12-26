# expect: field 'p.a' destroyed out of the middle of a value
# One path moves a field out and another the whole value, so the first leaves
# a hole at the exit that the join of the two hides.
@fieldwise_init
struct Inner:
    var id: Int
    def __deinit__(deinit self):
        print("del", self.id)

@fieldwise_init
struct Pair:
    var a: Inner
    var b: Inner

def main():
    var flag = True
    var other = False
    var p = Pair(Inner(1), Inner(2))
    if flag:
        if other:
            var x = p.a^
            print(x.id)
    else:
        var q = p^
        print(q.b.id)
