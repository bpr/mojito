# expect: use of invalidated interior reference 's["bytes"]'
# A String's codepoint iterator views the string's `s["bytes"]` interior, so
# an append, which may reallocate the buffer, stales it before the loop
# reads it.
def main():
    var s = String("abc")
    var it = s.codepoints()
    s += "x"
    for c in it:
        print(c)
