# expect: invalid call to 'Optional'
# A dictionary display at a contextual type is that type's
# `__dict_literal__` constructor call, as at the pin, so at an `Optional`
# no initializer takes the key and value lists: the display is not built
# as a `Dict` and converted.
def main():
    var x: Optional[Dict[String, Int]] = {"a": 1}
    print(len(x.value()))
