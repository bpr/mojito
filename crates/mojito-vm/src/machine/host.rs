//! `external_call` on the VM: the libc allowlist
//! (`mojito_dialect::ffi::CALLEES`) and the runtime's entry points other
//! than the heap's, emulated over the address space.
//!
//! Each callee keeps its glibc namesake's or its `mjrt_*` row's contract:
//! the return value, `errno`, and the bytes written through pointer
//! operands. A buffer is a byte range of an allocation, so a callee reads
//! and writes it directly. Descriptor 1 appends to the captured standard
//! output and descriptor 2 to the captured standard error, so `print` and
//! raw writes interleave as they do natively. An operand's signature is
//! checked when it loads: a runtime entry point's against
//! `rt_abi::RT_SYMBOLS`, a libc callee's arity against its allowlist row.

use super::VmBackend;
use super::load::{LoadedFunction, Loader, Op, register};
use super::memory::{AllocationKind, Held};
use crate::runtime::RuntimeError;
use mojito_dialect::kgen::types::NeverType;
use mojito_dialect::types::isa;
use mojito_dialect::value::Reg;
use mojito_native_core::rt_abi;
use std::collections::{HashMap, VecDeque};
use std::ffi::OsStr;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, DirEntryExt, FileTypeExt, MetadataExt, OpenOptionsExt};

/// A callee `external_call` names, other than `mjrt_alloc` and
/// `mjrt_free`, which the engine runs as its heap ops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Callee {
    FmtF64,
    Abort,
    Open,
    Read,
    Write,
    Close,
    Fcntl,
    Lseek,
    Unlink,
    Rmdir,
    Mkdir,
    Opendir,
    Readdir,
    Closedir,
    Getcwd,
    Getenv,
    Setenv,
    Unsetenv,
    Strerror,
    ErrnoLocation,
    Memcpy,
    Strlen,
    Xstat,
    Lxstat,
}

impl Callee {
    /// The callee `symbol` names, when the engine runs it.
    fn of(symbol: &str) -> Option<Self> {
        Some(match symbol {
            "mjrt_fmt_f64" => Self::FmtF64,
            "mjrt_abort" => Self::Abort,
            "open" => Self::Open,
            "read" => Self::Read,
            "write" => Self::Write,
            "close" => Self::Close,
            "fcntl" => Self::Fcntl,
            "lseek" => Self::Lseek,
            "unlink" => Self::Unlink,
            "rmdir" => Self::Rmdir,
            "mkdir" => Self::Mkdir,
            "opendir" => Self::Opendir,
            "readdir" => Self::Readdir,
            "closedir" => Self::Closedir,
            "getcwd" => Self::Getcwd,
            "getenv" => Self::Getenv,
            "setenv" => Self::Setenv,
            "unsetenv" => Self::Unsetenv,
            "strerror" => Self::Strerror,
            "__errno_location" => Self::ErrnoLocation,
            "memcpy" => Self::Memcpy,
            "strlen" => Self::Strlen,
            "__xstat" => Self::Xstat,
            "__lxstat" => Self::Lxstat,
            _ => return None,
        })
    }
}

/// The host state behind the libc callees: open descriptors, directory
/// streams, the `errno` slot, a private environment overlay, and the
/// `strerror` texts already written.
#[derive(Default)]
pub(super) struct Host {
    /// Open files by descriptor (3 and up; 0-2 are the process streams).
    files: HashMap<i32, std::fs::File>,
    /// Open directory streams by the address `opendir` returned.
    dirs: HashMap<u64, DirState>,
    /// The address of the 4-byte `errno` slot, made on first use.
    errno: Option<u64>,
    /// `setenv` and `unsetenv` writes, which stay private to the run, as
    /// the test binaries run many programs in one process.
    env: HashMap<Vec<u8>, Option<Vec<u8>>>,
    /// `strerror` texts already written, by code.
    strerror: HashMap<i32, u64>,
    /// The bytes standard input serves instead of the process's, when a
    /// test harness set them.
    input: Option<std::io::Cursor<Vec<u8>>>,
}

impl Host {
    /// Serve standard input from `bytes`.
    pub(super) fn set_input(&mut self, bytes: Vec<u8>) {
        self.input = Some(std::io::Cursor::new(bytes));
    }
}

impl Loader<'_> {
    /// `external_call` of `symbol` over `args` into `dest`, if it yields a
    /// value, with its signature checked: a runtime entry point's operand
    /// and result sizes against its `rt_abi::RT_SYMBOLS` row, a libc
    /// callee's arity against its allowlist row.
    pub(super) fn decode_external(
        &self,
        symbol: &str,
        args: &[Reg],
        dest: Option<Reg>,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let callee = Callee::of(symbol).ok_or_else(|| format!(" of `{symbol}`"))?;
        let args = args
            .iter()
            .map(|arg| {
                register(*arg, loaded)
                    .ok_or_else(|| format!(" of `{symbol}`, passing {}", self.described(*arg)))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let dest = dest.and_then(|dest| match self.reg_type(dest) {
            Some(ty) if !isa::<NeverType>(self.ctx, ty) => register(dest, loaded),
            _ => None,
        });
        if let Some(row) = rt_abi::find_symbol(symbol) {
            let target = self.layout.target;
            let sizes_match = row.params.len() == args.len()
                && row
                    .params
                    .iter()
                    .zip(&args)
                    .all(|((_, ty), arg)| ty.layout(target).size as usize == arg.size);
            let result = dest.map_or(0, |dest| dest.size);
            let ret_matches = row
                .ret
                .map_or(result == 0, |ty| ty.layout(target).size as usize == result);
            if !sizes_match || !ret_matches {
                return Err(format!(
                    " of `{symbol}` against a signature other than its runtime ABI row's"
                ));
            }
        } else if let Some(row) = mojito_dialect::ffi::callee(symbol) {
            let arity = row.params.len()..=row.params.len() + row.variadic_extra.len();
            if !arity.contains(&args.len()) {
                return Err(format!(" of `{symbol}` with {} operands", args.len()));
            }
        } else {
            return Err(format!(" of `{symbol}`, which no allowlist names"));
        }
        Ok(Op::External { callee, args, dest })
    }
}

impl VmBackend {
    /// Run the callee `callee` over the operand bytes `args`, for its
    /// result's bytes.
    pub(super) fn external(
        &mut self,
        callee: Callee,
        args: &[Vec<u8>],
    ) -> Result<i64, RuntimeError> {
        let int = |index: usize| args.get(index).map_or(0, |bytes| signed(bytes));
        let pointer = |index: usize| args.get(index).map_or(0, |bytes| signed(bytes) as u64);
        match callee {
            Callee::FmtF64 => {
                let bits = u64::from_le_bytes(
                    args.first()
                        .and_then(|bytes| bytes.as_slice().try_into().ok())
                        .unwrap_or_default(),
                );
                let text = crate::runtime::float_display(f64::from_bits(bits));
                self.memory.write(pointer(1), text.as_bytes())?;
                Ok(text.len() as i64)
            }
            // An uncatchable trap carrying the message, as the runtime
            // reports it and exits.
            Callee::Abort => {
                let count = usize::try_from(int(1)).unwrap_or(0);
                let bytes = if count > 0 {
                    self.memory.read_init(pointer(0), count)?.to_vec()
                } else {
                    Vec::new()
                };
                Err(RuntimeError::Abort(
                    String::from_utf8_lossy(&bytes).into_owned(),
                ))
            }
            Callee::Open => {
                let path = self.c_string(pointer(0))?;
                let mode = if args.len() > 2 { int(2) } else { 0o666 };
                self.open(&path, int(1), mode)
            }
            Callee::Read => self.read(int(0) as i32, pointer(1), int(2)),
            Callee::Write => self.write(int(0) as i32, pointer(1), int(2)),
            Callee::Close => {
                let fd = int(0) as i32;
                if (0..=2).contains(&fd) || self.host.files.remove(&fd).is_some() {
                    Ok(0)
                } else {
                    self.fail_code(EBADF)
                }
            }
            Callee::Fcntl => self.fcntl(int(0) as i32, int(1), int(2)),
            Callee::Lseek => self.lseek(int(0) as i32, int(1), int(2)),
            Callee::Unlink => {
                let path = self.c_string(pointer(0))?;
                self.status(std::fs::remove_file(os_path(&path)))
            }
            Callee::Rmdir => {
                let path = self.c_string(pointer(0))?;
                self.status(std::fs::remove_dir(os_path(&path)))
            }
            Callee::Mkdir => {
                let path = self.c_string(pointer(0))?;
                let result = std::fs::DirBuilder::new()
                    .mode(int(1) as u32)
                    .create(os_path(&path));
                self.status(result)
            }
            Callee::Opendir => {
                let path = self.c_string(pointer(0))?;
                self.opendir(&path)
            }
            Callee::Readdir => self.readdir(pointer(0)),
            Callee::Closedir => {
                if self.host.dirs.remove(&pointer(0)).is_some() {
                    Ok(0)
                } else {
                    self.fail_code(EBADF)
                }
            }
            Callee::Getcwd => self.getcwd(pointer(0), int(1)),
            Callee::Getenv => {
                let name = self.c_string(pointer(0))?;
                match self.env_lookup(&name) {
                    Some(value) => self.c_string_allocation(&value),
                    None => Ok(0),
                }
            }
            Callee::Setenv => {
                let name = self.c_string(pointer(0))?;
                let value = self.c_string(pointer(1))?;
                if name.is_empty() || name.contains(&b'=') {
                    return self.fail_code(EINVAL);
                }
                if int(2) != 0 || self.env_lookup(&name).is_none() {
                    self.host.env.insert(name, Some(value));
                }
                Ok(0)
            }
            Callee::Unsetenv => {
                let name = self.c_string(pointer(0))?;
                if name.is_empty() || name.contains(&b'=') {
                    return self.fail_code(EINVAL);
                }
                self.host.env.insert(name, None);
                Ok(0)
            }
            Callee::Strerror => {
                let code = int(0) as i32;
                if let Some(address) = self.host.strerror.get(&code) {
                    return Ok(*address as i64);
                }
                let text = crate::runtime::strerror_text(code);
                let address = self.c_string_allocation(text.as_bytes())?;
                self.host.strerror.insert(code, address as u64);
                Ok(address)
            }
            Callee::ErrnoLocation => self.errno().map(|address| address as i64),
            Callee::Memcpy => {
                let count = usize::try_from(int(2)).unwrap_or(0);
                if count > 0 {
                    let held = self.memory.read_held(pointer(1), count)?;
                    self.memory.write_held(pointer(0), &held)?;
                }
                Ok(pointer(0) as i64)
            }
            Callee::Strlen => Ok(self.c_string(pointer(0))?.len() as i64),
            Callee::Xstat | Callee::Lxstat => {
                let path = self.c_string(pointer(1))?;
                let metadata = if callee == Callee::Xstat {
                    std::fs::metadata(os_path(&path))
                } else {
                    std::fs::symlink_metadata(os_path(&path))
                };
                match metadata {
                    Ok(_) if pointer(2) == 0 => self.fail_code(EFAULT),
                    Ok(metadata) => {
                        self.fill_stat(pointer(2), &metadata)?;
                        Ok(0)
                    }
                    Err(error) => self.fail(&error),
                }
            }
        }
    }

    fn open(&mut self, path: &[u8], flags: i64, mode: i64) -> Result<i64, RuntimeError> {
        let access = flags & O_ACCMODE;
        let mut options = std::fs::OpenOptions::new();
        options
            .read(access == 0 || access == 2)
            .write(access == 1 || access == 2)
            .append(flags & O_APPEND != 0)
            .truncate(flags & O_TRUNC != 0)
            .mode(mode as u32)
            .custom_flags((flags & !(O_ACCMODE | O_CREAT | O_EXCL | O_TRUNC | O_APPEND)) as i32);
        if flags & O_CREAT != 0 {
            if flags & O_EXCL != 0 {
                options.create_new(true);
            } else {
                options.create(true);
            }
        }
        match options.open(os_path(path)) {
            Ok(file) => {
                let fd = (3..i32::MAX)
                    .find(|fd| !self.host.files.contains_key(fd))
                    .unwrap_or(i32::MAX);
                self.host.files.insert(fd, file);
                Ok(i64::from(fd))
            }
            Err(error) => self.fail(&error),
        }
    }

    /// `fcntl` for the one command the library sends, `F_DUPFD_CLOEXEC`:
    /// the lowest free descriptor at or above `arg`, sharing `fd`'s open
    /// file description. A standard stream is the process's own, so it
    /// duplicates only natively.
    fn fcntl(&mut self, fd: i32, cmd: i64, arg: i64) -> Result<i64, RuntimeError> {
        if cmd != F_DUPFD_CLOEXEC || arg < 0 {
            return self.fail_code(EINVAL);
        }
        let Some(file) = self.host.files.get(&fd) else {
            return self.fail_code(EBADF);
        };
        match file.try_clone() {
            Ok(copy) => {
                let from = i32::try_from(arg).unwrap_or(i32::MAX).max(3);
                let duplicate = (from..i32::MAX)
                    .find(|fd| !self.host.files.contains_key(fd))
                    .unwrap_or(i32::MAX);
                self.host.files.insert(duplicate, copy);
                Ok(i64::from(duplicate))
            }
            Err(error) => self.fail(&error),
        }
    }

    fn read(&mut self, fd: i32, buffer: u64, count: i64) -> Result<i64, RuntimeError> {
        if count < 0 {
            return self.fail_code(EINVAL);
        }
        if count == 0 {
            return Ok(0);
        }
        if buffer == 0 {
            return self.fail_code(EFAULT);
        }
        let mut bytes = vec![0u8; count as usize];
        let read = match fd {
            0 => match self.host.input.as_mut() {
                Some(input) => input.read(&mut bytes),
                None => std::io::stdin().lock().read(&mut bytes),
            },
            1 | 2 => return self.fail_code(EBADF),
            _ => match self.host.files.get_mut(&fd) {
                Some(file) => file.read(&mut bytes),
                None => return self.fail_code(EBADF),
            },
        };
        match read {
            Ok(n) => {
                self.memory.write(buffer, &bytes[..n])?;
                Ok(n as i64)
            }
            Err(error) => self.fail(&error),
        }
    }

    fn write(&mut self, fd: i32, buffer: u64, count: i64) -> Result<i64, RuntimeError> {
        if count < 0 {
            return self.fail_code(EINVAL);
        }
        if count == 0 {
            return Ok(0);
        }
        if buffer == 0 {
            return self.fail_code(EFAULT);
        }
        let bytes = self.memory.read_init(buffer, count as usize)?.to_vec();
        let written = match fd {
            0 => return self.fail_code(EBADF),
            1 => {
                self.output.push_str(&String::from_utf8_lossy(&bytes));
                Ok(bytes.len())
            }
            2 => {
                self.stderr.push_str(&String::from_utf8_lossy(&bytes));
                Ok(bytes.len())
            }
            _ => match self.host.files.get_mut(&fd) {
                Some(file) => file.write(&bytes),
                None => Err(std::io::Error::from_raw_os_error(EBADF)),
            },
        };
        match written {
            Ok(n) => Ok(n as i64),
            Err(error) => self.fail(&error),
        }
    }

    fn lseek(&mut self, fd: i32, offset: i64, whence: i64) -> Result<i64, RuntimeError> {
        if (0..=2).contains(&fd) {
            return self.fail_code(ESPIPE);
        }
        let position = match whence {
            0 if offset >= 0 => SeekFrom::Start(offset as u64),
            1 => SeekFrom::Current(offset),
            2 => SeekFrom::End(offset),
            _ => return self.fail_code(EINVAL),
        };
        let Some(file) = self.host.files.get_mut(&fd) else {
            return self.fail_code(EBADF);
        };
        match file.seek(position) {
            Ok(position) => Ok(position as i64),
            Err(error) => self.fail(&error),
        }
    }

    /// `opendir`: a stream over the directory's entries, `.` and `..`
    /// first, as libc yields them, named by a fresh allocation's address.
    fn opendir(&mut self, path: &[u8]) -> Result<i64, RuntimeError> {
        let directory = os_path(path);
        let entries = match std::fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) => {
                self.set_errno(error.raw_os_error().unwrap_or(EIO))?;
                return Ok(0);
            }
        };
        let mut pending = VecDeque::new();
        for (name, path) in [(".", directory.to_path_buf()), ("..", directory.join(".."))] {
            pending.push_back(Dirent {
                ino: std::fs::metadata(path).map_or(0, |metadata| metadata.ino()),
                kind: DT_DIR,
                name: name.as_bytes().to_vec(),
            });
        }
        for entry in entries.flatten() {
            pending.push_back(Dirent {
                ino: entry.ino(),
                kind: entry.file_type().map_or(DT_UNKNOWN, dirent_kind),
                name: entry.file_name().as_bytes().to_vec(),
            });
        }
        let identity = self.memory.allocate(AllocationKind::Heap, 1, 8)?;
        self.host.dirs.insert(
            identity,
            DirState {
                pending,
                record: None,
            },
        );
        Ok(identity as i64)
    }

    /// `readdir`: the stream's next entry as glibc's `struct dirent`
    /// bytes, in the one record the stream rewrites, as glibc's `DIR`
    /// holds one entry buffer.
    fn readdir(&mut self, handle: u64) -> Result<i64, RuntimeError> {
        let Some(state) = self.host.dirs.get_mut(&handle) else {
            self.set_errno(EBADF)?;
            return Ok(0);
        };
        let Some(entry) = state.pending.pop_front() else {
            return Ok(0);
        };
        let record = if let Some(record) = state.record {
            record
        } else {
            let record = self
                .memory
                .allocate(AllocationKind::Heap, DIRENT_SIZE as u64, 8)?;
            if let Some(state) = self.host.dirs.get_mut(&handle) {
                state.record = Some(record);
            }
            record
        };
        self.memory.write(record, &dirent_image(&entry))?;
        Ok(record as i64)
    }

    fn getcwd(&mut self, buffer: u64, size: i64) -> Result<i64, RuntimeError> {
        if buffer == 0 {
            self.set_errno(EFAULT)?;
            return Ok(0);
        }
        let cwd = match std::env::current_dir() {
            Ok(cwd) => cwd,
            Err(error) => {
                self.set_errno(error.raw_os_error().unwrap_or(EIO))?;
                return Ok(0);
            }
        };
        let mut bytes = cwd.as_os_str().as_bytes().to_vec();
        if bytes.len() as i64 + 1 > size {
            self.set_errno(ERANGE)?;
            return Ok(0);
        }
        bytes.push(0);
        self.memory.write(buffer, &bytes)?;
        Ok(buffer as i64)
    }

    /// Fill glibc's x86-64 `struct stat` at `address`, which the library's
    /// `_CStat` declares field for field: every field glibc sets, the
    /// padding and reserved words left as they are.
    fn fill_stat(
        &mut self,
        address: u64,
        metadata: &std::fs::Metadata,
    ) -> Result<(), RuntimeError> {
        let fields: [(u64, &[u8]); 16] = [
            (0, &metadata.dev().to_le_bytes()),
            (8, &metadata.ino().to_le_bytes()),
            (16, &metadata.nlink().to_le_bytes()),
            (24, &metadata.mode().to_le_bytes()),
            (28, &metadata.uid().to_le_bytes()),
            (32, &metadata.gid().to_le_bytes()),
            (40, &metadata.rdev().to_le_bytes()),
            (48, &metadata.size().to_le_bytes()),
            (56, &metadata.blksize().to_le_bytes()),
            (64, &metadata.blocks().to_le_bytes()),
            (72, &metadata.atime().to_le_bytes()),
            (80, &metadata.atime_nsec().to_le_bytes()),
            (88, &metadata.mtime().to_le_bytes()),
            (96, &metadata.mtime_nsec().to_le_bytes()),
            (104, &metadata.ctime().to_le_bytes()),
            (112, &metadata.ctime_nsec().to_le_bytes()),
        ];
        for (offset, bytes) in fields {
            self.memory.write(address + offset, bytes)?;
        }
        Ok(())
    }

    /// The NUL-terminated bytes at `address`.
    fn c_string(&self, address: u64) -> Result<Vec<u8>, RuntimeError> {
        if address == 0 {
            return Err(RuntimeError::TypeError(
                "vm: external_call argument is a null C string".to_string(),
            ));
        }
        let mut bytes = Vec::new();
        loop {
            let byte = self
                .memory
                .read_init(address + bytes.len() as u64, 1)
                .map_err(|_| {
                    RuntimeError::TypeError(
                        "vm: external_call C string is not NUL-terminated inside its allocation"
                            .to_string(),
                    )
                })?[0];
            if byte == 0 {
                return Ok(bytes);
            }
            bytes.push(byte);
        }
    }

    /// A fresh allocation holding `bytes` and a NUL, as `getenv` and
    /// `strerror` return (libc-owned, never freed).
    fn c_string_allocation(&mut self, bytes: &[u8]) -> Result<i64, RuntimeError> {
        let mut image = bytes.to_vec();
        image.push(0);
        let address = self
            .memory
            .allocate(AllocationKind::Heap, image.len() as u64, 1)?;
        self.memory.write(address, &image)?;
        Ok(address as i64)
    }

    fn env_lookup(&self, name: &[u8]) -> Option<Vec<u8>> {
        match self.host.env.get(name) {
            Some(value) => value.clone(),
            None => std::env::var_os(OsStr::from_bytes(name)).map(|v| v.as_bytes().to_vec()),
        }
    }

    /// The address of the `errno` slot, made holding 0 on first use.
    fn errno(&mut self) -> Result<u64, RuntimeError> {
        if let Some(address) = self.host.errno {
            return Ok(address);
        }
        let address = self.memory.allocate(AllocationKind::Heap, 4, 4)?;
        self.memory.write_held(address, &Held::init(vec![0; 4]))?;
        self.host.errno = Some(address);
        Ok(address)
    }

    fn set_errno(&mut self, code: i32) -> Result<(), RuntimeError> {
        let address = self.errno()?;
        self.memory.write(address, &code.to_le_bytes())
    }

    /// The libc failure convention: `errno` set from the OS error, and -1.
    fn fail(&mut self, error: &std::io::Error) -> Result<i64, RuntimeError> {
        self.fail_code(error.raw_os_error().unwrap_or(EIO))
    }

    fn fail_code(&mut self, code: i32) -> Result<i64, RuntimeError> {
        self.set_errno(code)?;
        Ok(-1)
    }

    /// 0 on success, otherwise the failure convention.
    fn status(&mut self, result: std::io::Result<()>) -> Result<i64, RuntimeError> {
        match result {
            Ok(()) => Ok(0),
            Err(error) => self.fail(&error),
        }
    }
}

/// One open directory stream: the entries still to return, and the
/// record `readdir` rewrites for each.
struct DirState {
    pending: VecDeque<Dirent>,
    record: Option<u64>,
}

struct Dirent {
    ino: u64,
    kind: u8,
    name: Vec<u8>,
}

const F_DUPFD_CLOEXEC: i64 = 1030;
const EIO: i32 = 5;
const EBADF: i32 = 9;
const EFAULT: i32 = 14;
const EINVAL: i32 = 22;
const ESPIPE: i32 = 29;
const ERANGE: i32 = 34;

const O_ACCMODE: i64 = 0o3;
const O_CREAT: i64 = 0o100;
const O_EXCL: i64 = 0o200;
const O_TRUNC: i64 = 0o1000;
const O_APPEND: i64 = 0o2000;

const DT_UNKNOWN: u8 = 0;
const DT_FIFO: u8 = 1;
const DT_CHR: u8 = 2;
const DT_DIR: u8 = 4;
const DT_BLK: u8 = 6;
const DT_REG: u8 = 8;
const DT_LNK: u8 = 10;
const DT_SOCK: u8 = 12;

/// glibc's `struct dirent`: `d_name` starts at byte 19 and holds at most
/// 255 bytes and the NUL; the library's `_DirentLinux` is 280 bytes.
const DIRENT_NAME_OFFSET: usize = 19;
const DIRENT_SIZE: usize = 280;

/// The signed integer `bytes` hold, little-endian, sign-extended from
/// their width.
fn signed(bytes: &[u8]) -> i64 {
    let mut word = [0u8; 8];
    let len = bytes.len().min(8);
    word[..len].copy_from_slice(&bytes[..len]);
    let shift = 64 - 8 * len.max(1) as u32;
    (i64::from_le_bytes(word) << shift) >> shift
}

fn os_path(bytes: &[u8]) -> &std::path::Path {
    std::path::Path::new(OsStr::from_bytes(bytes))
}

/// `entry` as glibc's `struct dirent` bytes: `d_ino`, a zero `d_off`,
/// `d_reclen`, `d_type`, and the NUL-terminated `d_name`.
fn dirent_image(entry: &Dirent) -> [u8; DIRENT_SIZE] {
    let name_len = entry.name.len().min(255);
    let mut image = [0u8; DIRENT_SIZE];
    image[..8].copy_from_slice(&entry.ino.to_le_bytes());
    let reclen = ((DIRENT_NAME_OFFSET + name_len + 1 + 7) & !7) as u16;
    image[16..18].copy_from_slice(&reclen.to_le_bytes());
    image[18] = entry.kind;
    image[DIRENT_NAME_OFFSET..DIRENT_NAME_OFFSET + name_len]
        .copy_from_slice(&entry.name[..name_len]);
    image
}

fn dirent_kind(kind: std::fs::FileType) -> u8 {
    if kind.is_dir() {
        DT_DIR
    } else if kind.is_symlink() {
        DT_LNK
    } else if kind.is_file() {
        DT_REG
    } else if kind.is_fifo() {
        DT_FIFO
    } else if kind.is_char_device() {
        DT_CHR
    } else if kind.is_block_device() {
        DT_BLK
    } else if kind.is_socket() {
        DT_SOCK
    } else {
        DT_UNKNOWN
    }
}
