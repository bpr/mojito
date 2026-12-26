# expect: use of invalidated interior reference 'b.cells["element"]'
# A pointer to one of two places reaches both, in a loop's source too.
@fieldwise_init
struct Row(Copyable):
    var cells: List[Int]


def main():
    var a = Row([1, 2])
    var b = Row([3, 4])
    var p = Pointer(to=a if len(b.cells) > 1 else b)
    for x in p[].cells:
        b.cells.append(3)
        print(x)
