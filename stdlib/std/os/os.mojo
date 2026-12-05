"""Directory and file operations (`listdir`, `mkdir`, `remove`, ...)."""

from std.collections import Array
from std.collections.list import List
from std.collections.string.string_span import _unsafe_strlen
from std.ffi import c_char, external_call, get_errno
from std.string import String
from std.sys import CompilationTarget
from .path import exists, isdir, split
from .pathlike import PathLike as stdPathLike

comptime sep = "/"

comptime SEEK_SET: UInt8 = 0
comptime SEEK_CUR: UInt8 = 1
comptime SEEK_END: UInt8 = 2

struct _dirent_linux(Copyable):
    comptime MAX_NAME_SIZE = 256
    var d_ino: Int64
    """File serial number."""
    var d_off: Int64
    """Seek offset value."""
    var d_reclen: Int16
    """Length of the record."""
    var d_type: Int8
    """Type of file."""
    var name: Array[c_char, Self.MAX_NAME_SIZE]
    """Name of entry."""


struct _dirent_macos(Copyable):
    comptime MAX_NAME_SIZE = 1024
    var d_ino: Int64
    """File serial number."""
    var d_off: Int64
    """Seek offset value."""
    var d_reclen: Int16
    """Length of the record."""
    var d_namlen: Int16
    """Length of the name."""
    var d_type: Int8
    """Type of file."""
    var name: Array[c_char, Self.MAX_NAME_SIZE]
    """Name of entry."""


# A directory stream (`opendir`/`readdir`/`closedir`). Upstream's, except
# that a null `opendir`/`readdir` result is a raw address tested as
# `Int(p) == 0` where upstream's is an `Optional[Pointer]` (R230), that
# each entry is moved into a named `entry` before `ref name` binds its
# field (R2848), and that the name is bound to a `String` before
# `res.append` takes it (R2849).
struct _DirHandle:
    var _handle: Pointer[UInt8, MutUntrackedOrigin]

    def __init__(out self, var path: String) raises:
        if not isdir(path):
            raise Error(String("the directory '") + path + "' does not exist")
        var handle = external_call["opendir", Pointer[UInt8, MutUntrackedOrigin]](
            path.as_c_string_slice()
        )
        if Int(handle) == 0:
            var err = get_errno()
            raise Error(
                String("unable to open the directory '") + path + "' Err: " + String(err)
            )
        self._handle = handle

    def __deinit__(deinit self):
        var closed = external_call["closedir", Int32](self._handle)

    def list(self) -> List[String]:
        comptime if CompilationTarget.is_linux():
            return self._list_linux()
        else:
            return self._list_macos()

    def _list_linux(self) -> List[String]:
        var res = List[String]()

        while True:
            var ep = external_call[
                "readdir", Pointer[_dirent_linux, MutUntrackedOrigin]
            ](self._handle)
            if Int(ep) == 0:
                break
            var entry = ep.unsafe_take_pointee()
            ref name = entry.name
            var name_ptr = name.unsafe_ptr().unsafe_bitcast[Byte]()
            var name_str = StringSpan(
                unsafe_from_utf8=Span(
                    unsafe_ptr=name_ptr,
                    length=Int(
                        _unsafe_strlen(name_ptr, _dirent_linux.MAX_NAME_SIZE)
                    ),
                )
            )
            if name_str == "." or name_str == "..":
                continue
            var name_string = String(name_str)
            res.append(name_string^)

        return res^

    def _list_macos(self) -> List[String]:
        var res = List[String]()

        while True:
            var ep = external_call[
                "readdir", Pointer[_dirent_macos, MutUntrackedOrigin]
            ](self._handle)
            if Int(ep) == 0:
                break
            var entry = ep.unsafe_take_pointee()
            ref name = entry.name
            var name_ptr = name.unsafe_ptr().unsafe_bitcast[Byte]()
            var name_str = StringSpan(
                unsafe_from_utf8=Span(
                    unsafe_ptr=name_ptr,
                    length=Int(
                        _unsafe_strlen(name_ptr, _dirent_macos.MAX_NAME_SIZE)
                    ),
                )
            )
            if name_str == "." or name_str == "..":
                continue
            var name_string = String(name_str)
            res.append(name_string^)

        return res^


def listdir[PathLike: stdPathLike](path: PathLike) raises -> List[String]:
    var dir = _DirHandle(path.__fspath__())
    return dir.list()


@inline(.always)
def _abort_base() -> Never:
    __mlir_op.`llvm.intr.trap`()

    # We need to satisfy the noreturn checker.
    while True:
        pass


# Upstream's, except that it omits the `CurrentPlugin.abort_fn()` hook
# call ahead of the trap, as `std._plugin` omits the hook (R1698).
@inline(.always)
def abort() -> Never:
    """Terminates execution, using a target dependent trap instruction if
    available.
    """

    _abort_base()


# Upstream's, except that it lacks the `prefix` and `location` parameters
# and the `TString` overload, and that it reports the message and traps in
# one call of the runtime's `mjrt_abort`, where upstream's `_abort_impl`
# prints the report and then calls `_abort_base()`.
@inline(.always)
def abort(message: String) -> Never:
    external_call["mjrt_abort", NoneType](
        message.unsafe_ptr(), message.byte_length()
    )

    # We need to satisfy the noreturn checker.
    while True:
        pass


def remove[PathLike: stdPathLike](path: PathLike) raises:
    var fspath = path.__fspath__()
    var error = external_call["unlink", Int32](fspath.as_c_string_slice())
    if error != 0:
        var err = get_errno()
        raise Error(String("Can not remove file: ") + fspath + " Err: " + String(err))


def unlink[PathLike: stdPathLike](path: PathLike) raises:
    remove(path.__fspath__())


def mkdir[PathLike: stdPathLike](path: PathLike, mode: Int = 0o777) raises:
    var fspath = path.__fspath__()
    var error = external_call["mkdir", Int32](fspath.as_c_string_slice(), mode)
    if error != 0:
        var err = get_errno()
        raise Error(String("Can not create directory: ") + fspath + " Err: " + String(err))


# The recursive body of `makedirs` over a concrete path: a bound-generic def
# whose template body calls itself with a concrete argument would mint its
# own specialization while checking, so the recursion lives here.
def _makedirs(path: String, mode: Int, exist_ok: Bool) raises:
    var head, tail = split(path)
    if not Bool(tail):
        head, tail = split(head)
    if Bool(head) and Bool(tail) and not exists(head):
        try:
            _makedirs(head, 0o777, exist_ok)
        except:
            pass
        if tail == ".":
            return
    try:
        mkdir(path, mode)
    except e:
        if not exist_ok:
            raise Error(
                String(e) + "\nset `makedirs(path, exist_ok=True)` to allow existing dirs"
            )
        if not isdir(path):
            raise Error(String("path not created: ") + path + "\n" + String(e))


def makedirs[
    PathLike: stdPathLike
](path: PathLike, mode: Int = 0o777, exist_ok: Bool = False) raises -> None:
    _makedirs(path.__fspath__(), mode, exist_ok)


def rmdir[PathLike: stdPathLike](path: PathLike) raises:
    var fspath = path.__fspath__()
    var error = external_call["rmdir", Int32](fspath.as_c_string_slice())
    if error != 0:
        var err = get_errno()
        raise Error(String("Can not remove directory: ") + fspath + " Err: " + String(err))


def removedirs[PathLike: stdPathLike](path: PathLike) raises -> None:
    rmdir(path)
    var head, tail = split(path)
    if not Bool(tail):
        head, tail = split(head)
    while Bool(head) and Bool(tail):
        try:
            rmdir(head)
        except:
            break
        head, tail = split(head)
