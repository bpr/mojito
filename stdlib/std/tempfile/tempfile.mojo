"""Temporary file and directory creation (`gettempdir`, `mkdtemp`,
`TemporaryDirectory`, `NamedTemporaryFile`)."""

from std.collections.list import List
from std.ffi import c_int, c_ssize_t, external_call
from std.collections.optional import Optional
from std.format import Writable
from std.format._utils import _FlushingWriteBuffer
from std.os import SEEK_SET, abort, getenv, listdir, mkdir, remove, rmdir, sep
from std.span import Span
from std.string import String, StringSpan
from std.os.path import exists, isdir, isfile, islink, join
from std.pathlib import cwd
from std.range import range

comptime TMP_MAX = 10000

# The random-name alphabet (upstream's `characters`).
comptime _NAME_CHARACTERS = "abcdefghijklmnopqrstuvwxyz0123456789_"


# Random names come from `/dev/urandom` until `std.random` lands (upstream
# draws them from `random_ui64`).
def _get_random_name(size: Int = 8) -> String:
    var device = String("/dev/urandom")
    var fd = external_call["open", c_int, num_fixed_args=2](
        device.as_c_string_span(), c_int(0), c_int(0)
    )
    if Int(fd) < 0:
        abort("cannot open /dev/urandom")
    var buffer = String(unsafe_uninit_length=size)
    var got = external_call["read", c_ssize_t](fd, buffer.unsafe_ptr_mut(), UInt(size))
    var closed = external_call["close", c_int](fd)
    if got != size:
        abort("short read from /dev/urandom")
    var alphabet = String(_NAME_CHARACTERS)
    var name = String(capacity_bytes=size)
    var bytes = buffer.as_bytes()
    for i in range(size):
        var index = Int(bytes[i]) % alphabet.byte_length()
        name += String(alphabet[byte=index : index + 1])
    return name^


# The candidate temporary directories `_get_default_tempdir` tries, in order.
def _candidate_tempdir_list() -> List[String]:
    var dirlist = List[String]()
    var from_tmpdir = getenv("TMPDIR")
    if Bool(from_tmpdir):
        dirlist.append(from_tmpdir^)
    var from_temp = getenv("TEMP")
    if Bool(from_temp):
        dirlist.append(from_temp^)
    var from_tmp = getenv("TMP")
    if Bool(from_tmp):
        dirlist.append(from_tmp^)
    dirlist.append(String("/tmp"))
    dirlist.append(String("/var/tmp"))
    dirlist.append(String("/usr/tmp"))
    # As a last resort, the current directory if possible.
    try:
        var current = cwd()
        dirlist.append(current.path)
    except:
        pass
    return dirlist^


def _try_to_create_file(dir: StringSpan) -> Bool:
    for _ in range(TMP_MAX):
        var name = _get_random_name()
        var filename = join(String(dir), name)
        # Never overwrite an existing file.
        if exists(filename):
            continue
        # Verify write access in the target directory.
        try:
            with FileHandle(filename, "w"):
                pass
            remove(filename)
            return True
        except:
            if exists(filename):
                try:
                    remove(filename)
                except:
                    pass
            return False
    return False


# The default directory for temporary files: the first candidate a randomly
# named file can be created in.
def _get_default_tempdir() raises -> String:
    var dirlist = _candidate_tempdir_list()
    for dir_name in dirlist:
        if not isdir(dir_name):
            continue
        if _try_to_create_file(dir_name):
            return dir_name.copy()
    raise Error("No usable temporary directory found")


def gettempdir() -> Optional[String]:
    try:
        return Optional[String](_get_default_tempdir())
    except:
        return None


def mkdtemp(
    suffix: String = "", prefix: String = "tmp", dir: Optional[String] = None
) raises -> String:
    var final_dir: String
    if case .some(dir) = dir:
        final_dir = dir
    else:
        final_dir = _get_default_tempdir()
    for _ in range(TMP_MAX):
        var dir_name = join(final_dir, prefix + _get_random_name() + suffix)
        if exists(dir_name):
            continue
        try:
            mkdir(dir_name, mode=0o700)
            # The name may be relative (no `abspath`/`normpath` yet), as upstream.
            return dir_name^
        except:
            continue
    raise Error("Failed to create temporary file")


# Remove a directory tree (upstream's stand-in for `shutil.rmtree`).
def _rmtree(path: String, ignore_errors: Bool = False) raises:
    if islink(path):
        raise Error(String("`path`can not be a symbolic link: ") + path)
    for file_or_dir in listdir(path):
        var curr_path = join(path, file_or_dir)
        # A link or a file is unlinked; a directory is removed recursively.
        if islink(curr_path) or isfile(curr_path):
            try:
                remove(curr_path)
            except e:
                if not ignore_errors:
                    raise e
                continue
        if isdir(curr_path):
            try:
                _rmtree(curr_path, ignore_errors)
            except e:
                if ignore_errors:
                    continue
                raise e
    try:
        rmdir(path)
    except e:
        if not ignore_errors:
            raise e


struct TemporaryDirectory:
    """Temporary directory that cleans up automatically: created on
    construction, removed with its contents when the context exits.

    The directory and all its contents are removed on exit, even if an error
    occurs inside the context. Such an error is discarded as long as cleanup
    succeeds. Set `ignore_cleanup_errors=True` to suppress cleanup failures;
    errors raised inside the context are then discarded even when the
    directory can't be fully removed. Use `try` inside the context when you
    need to handle or report an error.
    """

    var name: String
    var _ignore_cleanup_errors: Bool

    def __init__(
        out self,
        suffix: String = "",
        prefix: String = "tmp",
        dir: Optional[String] = None,
        ignore_cleanup_errors: Bool = False,
    ) raises:
        self._ignore_cleanup_errors = ignore_cleanup_errors
        self.name = mkdtemp(suffix, prefix, dir)

    def __enter__(self) -> String:
        return self.name

    def __exit__(self) raises:
        _rmtree(self.name, ignore_errors=self._ignore_cleanup_errors)

    def __exit__(self, err: Error) -> Bool:
        try:
            self.__exit__()
            return True
        except:
            return False


struct NamedTemporaryFile(Movable):
    """Temporary file with automatic cleanup: deleted when closed or
    destroyed, unless `delete=False`.

    A `NamedTemporaryFile` always refers to an open file. `close()` consumes
    it.
    """

    var _file_handle: FileHandle
    """The underlying file handle."""
    var _delete: Bool
    """Whether the file is deleted on close."""
    var name: String
    """Name of the file."""

    def __init__(
        out self,
        mode: String = "w",
        name: Optional[String] = None,
        suffix: String = "",
        prefix: String = "tmp",
        dir: Optional[String] = None,
        delete: Bool = True,
    ) raises:
        var final_dir: String
        if case .some(dir) = dir:
            final_dir = dir
        else:
            final_dir = _get_default_tempdir()

        self._delete = delete
        self.name = ""

        if case .some(name) = name:
            self.name = name
        else:
            for _ in range(TMP_MAX):
                var potential_name = (
                    final_dir + sep + prefix + _get_random_name() + suffix
                )
                if not exists(potential_name):
                    self.name = potential_name
                    break
        try:
            # The name may be relative (no `abspath`/`normpath` yet), as upstream.
            self._file_handle = FileHandle(self.name, mode=mode)
            return
        except:
            raise Error("Failed to create temporary file")

    def __deinit__(deinit self):
        """Closes the file and deletes it if `delete` is set, ignoring any
        error."""
        try:
            self._file_handle^.close()
        except:
            pass
        if self._delete:
            try:
                remove(self.name)
            except:
                pass

    def close(deinit self) raises:
        """Closes the file, consuming it, and deletes it if `delete` is set.

        Raises:
            If closing or deleting the file fails.
        """
        self._file_handle^.close()
        if self._delete:
            remove(self.name)

    def read(self, size: Int = -1) raises -> String:
        return self._file_handle.read(size)

    def read_bytes(self, size: Int = -1) raises -> List[UInt8]:
        return self._file_handle.read_bytes(size)

    def seek(self, offset: Int, whence: UInt8 = SEEK_SET) raises -> UInt64:
        return self._file_handle.seek(offset, whence)

    def write[*Ts: Writable](mut self, *args: *Ts):
        var file = RawFileDescriptor(self._file_handle)
        var buffer = _FlushingWriteBuffer(file)
        comptime for i in range(args.__len__()):
            args[i].write_to(buffer)
        buffer.flush()

    @inline(.always)
    def write_bytes(mut self, bytes: Span[Byte, _]):
        self._file_handle.write_bytes(bytes)

    def __enter__(var self) -> Self:
        return self^
