# A call's collector holds the address of each element that lies at a place,
# a variable, a field, a container's element, or what a returned reference
# refers to, so no element is copied into it. A call keeps an element's owner
# alive, and an owning collector takes a value from the storage that owns it.
# Each value of a `**kwargs` call is converted just before it is inserted.


struct Tag(Copyable, ImplicitlyCopyable, Movable, Writable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __init__(out self, *, copy: Self):
        self.id = copy.id
        print("copy", self.id)

    def __init__(out self, *, deinit move: Self):
        self.id = move.id + 100
        print("move", self.id)

    def __deinit__(deinit self):
        print("del", self.id)

    def write_to(self, mut writer: Some[Writer]):
        writer.write("Tag ", self.id)


struct Holder(Movable):
    var tag: Tag

    def __init__(out self, id: Int):
        self.tag = Tag(id)

    def first(ref self) -> ref[self.tag] Tag:
        return self.tag


struct Label(Copyable, Movable):
    var id: Int

    @implicit
    def __init__(out self, id: Int):
        self.id = id
        print("label", id)


def address(ref tag: Tag) -> Int:
    return Int(Pointer(to=tag))


def one(*tags: Tag):
    print("one", tags[0].id)


def both[*Ts: Writable](*tags: *Ts):
    print("both", tags[0], tags[1])


def same(first: Int, second: Int, *tags: Tag):
    print(address(tags[0]) == first, address(tags[1]) == second)


def owned(var *tags: Tag):
    print("owned", tags[0].id)


def taken(place: Int, var *tags: Tag):
    print("taken", address(tags[0]) == place)


def packed[*Ts: Movable](place: Int, var *tags: *Ts):
    print("packed", Int(Pointer(to=tags[0])) == place)


def noted(id: Int) -> Int:
    print("noted", id)
    return id


def labels(var **kwargs: Label):
    print("labels", len(kwargs))


def main():
    var a = Tag(1)
    var holder = Holder(2)
    same(address(a), address(holder.tag), a, holder.tag)
    both(a, holder.first())
    one(holder.first())
    one(Holder(3).first())
    owned(Tag(4))
    taken(address(a), a^)
    var b = Tag(7)
    packed(address(b), b^)
    var tags = [Tag(8)]
    for ref tag in tags:
        same(address(tag), address(tag), tag, tag)
    var other = Holder(9)
    both(other.first(), Tag(10))
    labels(p=noted(5), q=noted(6))
    print("end")
