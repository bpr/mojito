# A raising element in-place dunder participates in ordinary `try` handling; on
# the non-raising path the subscript element mutation is committed.
#
# An accessor pair's getter and setter, and the element's dunder, are calls of
# their own: each converts its own error, and each leaves for the handler by its
# own edge.
@fieldwise_init
struct Counter(ImplicitlyCopyable, Movable):
    var value: Int

    def __iadd__(mut self, amount: Int) raises:
        if amount < 0:
            raise Error("negative")
        self.value += amount

@fieldwise_init
struct Row:
    var a: Counter

    def __getitem__(self, i: Int) -> Counter:
        return self.a

    def __setitem__(mut self, i: Int, v: Counter):
        self.a = v

@fieldwise_init
struct ReadError(Copyable, Movable, Writable):
    var at: Int

    def write_to(self, mut writer: Some[Writer]):
        writer.write("read ", self.at)

@fieldwise_init
struct WriteError(Copyable, Movable, Writable):
    var at: Int

    def write_to(self, mut writer: Some[Writer]):
        writer.write("write ", self.at)

struct StoreError(Copyable, Movable, Writable):
    var text: String

    @implicit
    def __init__(out self, error: ReadError):
        self.text = String("store: ", error)

    @implicit
    def __init__(out self, error: WriteError):
        self.text = String("store: ", error)

    def write_to(self, mut writer: Some[Writer]):
        writer.write(self.text)

struct Cell:
    var value: Int

    def __init__(out self):
        self.value = 1

    def __getitem__(self, i: Int) raises ReadError -> Int:
        if i == 1:
            raise ReadError(i)
        return self.value

    def __setitem__(mut self, i: Int, v: Int) raises WriteError:
        if i == 2:
            raise WriteError(i)
        self.value = v

@fieldwise_init
struct Limited(Copyable, Movable):
    var n: Int

    def __iadd__(mut self, amount: Int) raises ReadError:
        if amount == 7:
            raise ReadError(amount)
        self.n += amount

struct Limits:
    var item: Limited

    def __init__(out self):
        self.item = Limited(1)

    def __getitem__(self, i: Int) raises WriteError -> Limited:
        if i == 9:
            raise WriteError(i)
        return self.item.copy()

    def __setitem__(mut self, i: Int, v: Limited):
        self.item = v.copy()

def add(mut cell: Cell, i: Int) raises StoreError:
    cell[i] += 4

def grow(mut n: Int):
    n += 10

def grow_at(mut cell: Cell, i: Int) raises StoreError:
    grow(cell[i])

def limit(mut limits: Limits, i: Int, amount: Int) raises StoreError:
    limits[i] += amount

def accessor_errors():
    var cell = Cell()
    for i in range(3):
        try:
            cell[i] += 4
            print(cell.value)
        except e:
            print(e)
        try:
            add(cell, i)
            print(cell.value)
        except e:
            print(e)
        try:
            grow_at(cell, i)
            print(cell.value)
        except e:
            print(e)

def dunder_errors():
    var limits = Limits()
    for amount in range(6, 8):
        for i in range(8, 10):
            try:
                limit(limits, i, amount)
                print(limits.item.n)
            except e:
                print(e)

def main():
    var r = Row(Counter(1))
    try:
        r[0] += 40
    except e:
        print("caught")
    print(r.a.value)
    accessor_errors()
    dunder_errors()
