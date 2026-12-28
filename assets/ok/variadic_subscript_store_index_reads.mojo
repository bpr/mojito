# A setter gathers the indexes a store names in a pack of addresses, the last
# of them read just before the store.
struct Named:
    var s: String

    def __init__(out self):
        self.s = "n"

    def __getitem__(self, *idx: String) -> String:
        var s = self.s.copy()
        for i in idx:
            s += i
        return s

    def __setitem__(mut self, *idx: String, value: String):
        self.s = value.copy()
        for i in idx:
            self.s += i


def main():
    var n = Named()
    var k = String("k")
    n[k, "b"] = "v"
    print(n[k, "c"])
    n[k] = "w"
    n["a", k] = "x"
    print(n[k])
    print(k)
