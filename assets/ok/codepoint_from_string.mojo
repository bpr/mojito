# `Codepoint` from a one-codepoint literal, checked at compile time, and
# from a run-time string, which raises unless it holds exactly one
# codepoint, as at the pin.
def main() raises:
    var a = Codepoint("A")
    print(a, Int(a))
    var fire = Codepoint("🔥")
    print(fire, Int(fire), fire.utf8_byte_length())
    var text = String("é")
    var e = Codepoint(text)
    print(e, Int(e))
    try:
        _ = Codepoint(String("ab"))
    except err:
        print(err)
    try:
        _ = Codepoint(String(""))
    except err:
        print(err)
