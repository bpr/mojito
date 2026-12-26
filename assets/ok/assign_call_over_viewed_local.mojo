# A call assigned back to the String whose owned bytes one of its arguments
# borrows: `head[byte=1:4]` is a view at
# `origin_of(head)._get_owned_interior["bytes"]`. The result is built in a
# temporary, and `head`'s old value is destroyed after the call.
def takes(v: StringSpan) -> String:
    return String(v)


def main():
    var head = String("/usr/lib")
    head = takes(head[byte=1:4])
    print(head)
