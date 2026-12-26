# expect: use of invalidated interior reference 'self.l["element"]'
# A pointer to `self` reaches the receiver's own fields.
@fieldwise_init
struct Holder(Copyable):
    var l: List[Int]

    def go(mut self):
        var p = Pointer(to=self)
        ref r = p[].l[0]
        self.l.append(3)
        print(r)


def main():
    var h = Holder([1])
    h.go()
