# A converting constructor that collects its one argument takes the source as
# its collector does: where it lies, or from a slot of the call's. A string
# literal converts to `String` before a pack collects it.


struct Note(Copyable, Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __init__(out self, *, copy: Self):
        self.id = copy.id
        print("copy", self.id)

    def __deinit__(deinit self):
        print("del", self.id)


struct Notes(Movable):
    var first: Int

    @implicit
    def __init__(out self, *notes: Note):
        self.first = notes[0].id


struct Text(Movable):
    var text: String

    @implicit
    def __init__[*Ts: Writable](out self, *parts: *Ts):
        self.text = String(parts[0])


struct Same(Movable):
    var text: String

    @implicit
    def __init__[T: Writable](out self, *parts: T):
        self.text = String(parts[0])


def notes(value: Notes):
    print("notes", value.first)


def text(value: Text):
    print("text", value.text)


def same(value: Same):
    print("same", value.text)


def main():
    var note = Note(1)
    notes(note)
    notes(Note(2))
    text("literal")
    text(7)
    same("literal")
    var name = String("name")
    text(name)
    same(name)
    print("end", note.id)
