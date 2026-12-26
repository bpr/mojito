# A field moved out ahead of nested loops and assigned again after them is
# dead across the loops: neither the loops nor the assignment destroys it, and
# its sibling lives until its own last use. The same holds in a loop whose
# body moves the field, loops, and restores it before a `break`, beside a
# `return` that leaves the function.


@fieldwise_init
struct Item(Movable):
    var id: Int

    def __deinit__(deinit self):
        print("del", self.id)


@fieldwise_init
struct Pair(Movable):
    var first: Item
    var second: Item


def take(var item: Item):
    print("take", item.id)


def across_two(var pair: Pair):
    take(pair.first^)
    for i in range(2):
        for j in range(2):
            print(i, j)
    pair.first = Item(3)
    print("second", pair.second.id)


def across_three(mut pair: Pair):
    var held = pair.first^
    for i in range(2):
        for j in range(2):
            for k in range(2):
                held.id += i + j + k
    pair.first = held^


def restored_in_a_loop(mut pair: Pair, stop: Bool, leave: Bool):
    for i in range(2):
        for _ in range(3):
            if stop:
                return
            take(pair.first^)
            if leave:
                for _ in range(2):
                    print("inner")
                pair.first = Item(20 + i)
                break
            pair.first = Item(30 + i)


@fieldwise_init
struct Bag(Movable):
    var items: List[Int]


def list_field():
    var bag = Bag([7])
    var held = bag.items^
    for i in range(2):
        for j in range(2):
            held.append(i + j)
    bag.items = held^
    print(len(bag.items))


def main():
    across_two(Pair(Item(1), Item(2)))
    var pair = Pair(Item(10), Item(11))
    across_three(pair)
    print("now", pair.first.id)
    restored_in_a_loop(pair, False, True)
    restored_in_a_loop(pair, False, False)
    restored_in_a_loop(pair, True, False)
    print("end", pair.first.id, pair.second.id)
    list_field()
