# expect: use of uninitialized value 'f'
# `close()` consumes a `FileHandle`, so a read through a closed handle is a
# use of a moved value.
def main() raises:
    var f = open("/dev/null", "r")
    f^.close()
    print(f.read())
