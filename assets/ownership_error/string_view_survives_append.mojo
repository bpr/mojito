# expect: use of invalidated interior reference 's["bytes"]'
# A grapheme view over a String carries the string's `s["bytes"]` interior,
# so any append stales it, even one that fits the spare capacity or one over
# a literal's static bytes: the pin refuses a view used across an append.
def main():
    var s = String("abc")
    for g in s:
        s += "!"
        print(g)
    print(s)

    var long = String("abcdefghijklmnopqrstuvwxyz0123")
    for g in long:
        long += "!"
        if g == "a" or g == "3":
            print(g)
    print(long.byte_length())

    var reserved = String(capacity_bytes=100)
    reserved += "abc"
    for g in reserved:
        reserved += "!"
        print(g)
    print(reserved, reserved.capacity_bytes())

    var grown = String("abc")
    grown += "defghijklmnopqrstuvwxyz"
    print(grown.byte_length(), grown.capacity_bytes())
    var copied = String("static").copy()
    print(copied, copied.capacity_bytes())
