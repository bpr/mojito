struct Keeper[T: ImplicitlyCopyable & Deinitable](Movable):
    var pair: Tuple[Self.T, Bool]

    def __init__(out self, var pair: Tuple[Self.T, Bool]):
        self.pair = pair


def main():
    var keeper = Keeper[Float64](Tuple[Float64, Bool](1.5, False))
    print(keeper.pair[0], keeper.pair[1])
