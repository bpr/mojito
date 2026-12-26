# Where a value moved out ahead of a loop dies, after upstream's
# `ownership_cf.mojo`.
# RUN: mojito import-mojo %s | mojito opt -lower-semantic-cf -check-lifetimes | FileCheck %s


struct Item(Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __deinit__(deinit self):
        print(self.id)


struct Pair(Movable):
    var first: Item
    var second: Item

    def __init__(out self):
        self.first = Item(1)
        self.second = Item(2)


def take(var item: Item):
    pass


def take_pair(var pair: Pair):
    pass


def use(item: Item):
    pass


def mark():
    pass


# A field moved out ahead of nested loops and assigned again after them is dead
# across the loops. While the outer loop's continue set is unknown, the inner
# loop must not look like a path that never uses `pair`: such a path destroys
# all of `pair`, which would keep the moved field alive.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "field_move_across_nested_for"
# CHECK: kgen.func_symbol <"take"
# CHECK-NOT: "Item.__deinit__"
# CHECK-NOT: "Pair.__deinit__"
# CHECK: kgen.func_symbol <"mark"
# CHECK-NOT: "Item.__deinit__"
# CHECK-NOT: "Pair.__deinit__"
# CHECK: kgen.func_symbol <"use"
# CHECK: kgen.func_symbol <"Pair.__deinit__"
def field_move_across_nested_for(var pair: Pair):
    take(pair.first^)
    for _ in range(2):
        for _ in range(2):
            mark()
    pair.first = Item(3)
    use(pair.second)


# The `return` makes the middle loop's continue set reached while the outer
# loop's is still unknown.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "field_move_in_loop_with_return"
# CHECK-NOT: "Item.__deinit__"
# CHECK-NOT: "Pair.__deinit__"
# CHECK: kgen.func_symbol <"mark"
# CHECK-NOT: "Item.__deinit__"
# CHECK-NOT: "Pair.__deinit__"
def field_move_in_loop_with_return(mut pair: Pair, cond: Bool, cond2: Bool):
    for _ in range(2):
        for _ in range(2):
            if cond:
                return
            take(pair.first^)
            if cond2:
                for _ in range(2):
                    mark()
                pair.first = Item(4)
                break
            pair.first = Item(5)


# `while True` is never left, so nothing returns past it and `pair` need not be
# written back: its path only takes the field.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "whole_move_before_an_infinite_loop"
# CHECK: hlcf.loop
# CHECK-NOT: hlcf.break
# CHECK: kgen.func_symbol <"mark"
# CHECK-NOT: hlcf.return
# CHECK: hlcf.unreachable
# CHECK-LABEL: mojito_symbol: builtin.string "after"
def whole_move_before_an_infinite_loop(mut pair: Pair):
    take_pair(pair^)
    while True:
        mark()


def after():
    pass
