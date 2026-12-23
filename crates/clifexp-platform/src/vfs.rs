use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, FileTimes, OpenOptions};
use std::io::{self, Cursor, Read, Seek, Write};
use std::ops::{BitAnd, BitOr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::SystemTime;

use crate::hidden::{apply_hidden_on_create, is_hidden_name};
use crate::meta::{Entry, EntryKind, Perms};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BackendId {
    Local,
    Remote(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VPath {
    pub backend: BackendId,
    pub path: PathBuf,
}

impl VPath {
    #[must_use]
    pub fn local(path: impl Into<PathBuf>) -> Self {
        Self {
            backend: BackendId::Local,
            path: path.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct VfsCaps(u32);

impl VfsCaps {
    pub const NONE: Self = Self(0);
    pub const TRASH: Self = Self(1 << 0);
    pub const HIDDEN_ATTR: Self = Self(1 << 1);
    pub const SYMLINKS: Self = Self(1 << 2);
    pub const PERMS: Self = Self(1 << 3);
    pub const GIT: Self = Self(1 << 4);
    pub const SEEK: Self = Self(1 << 5);
    pub const SET_TIMES: Self = Self(1 << 6);

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl BitOr for VfsCaps {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for VfsCaps {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VMetadata {
    pub kind: EntryKind,
    pub size: u64,
    pub mtime: Option<SystemTime>,
    pub perms: Option<Perms>,
    pub is_hidden: bool,
    pub link_target: Option<PathBuf>,
    pub hard_link: Option<FileId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileId {
    pub dev: u64,
    pub ino: u64,
}

#[cfg(unix)]
fn hard_link_id(meta: &fs::Metadata) -> Option<FileId> {
    use std::os::unix::fs::MetadataExt as _;
    (!meta.is_dir() && meta.nlink() > 1).then(|| FileId {
        dev: meta.dev(),
        ino: meta.ino(),
    })
}

#[cfg(not(unix))]
const fn hard_link_id(_meta: &fs::Metadata) -> Option<FileId> {
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VDirEntry {
    pub name: String,
    pub path: PathBuf,
    pub metadata: Option<VMetadata>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteOpts {
    pub create_new: bool,
    pub truncate: bool,
    pub append: bool,
    pub no_hide: bool,
}

impl Default for WriteOpts {
    fn default() -> Self {
        Self {
            create_new: false,
            truncate: true,
            append: false,
            no_hide: false,
        }
    }
}

pub trait ReadSeek: Read + Seek {}

impl<T: Read + Seek + ?Sized> ReadSeek for T {}

pub trait VirtualFs: Send + Sync {
    fn id(&self) -> BackendId;
    fn capabilities(&self) -> VfsCaps;
    fn read_dir(&self, p: &Path) -> io::Result<Box<dyn Iterator<Item = io::Result<VDirEntry>> + Send>>;
    fn metadata(&self, p: &Path) -> io::Result<VMetadata>;
    fn symlink_metadata(&self, p: &Path) -> io::Result<VMetadata>;
    fn open_read(&self, p: &Path) -> io::Result<Box<dyn ReadSeek + Send>>;
    fn create_write(&self, p: &Path, opts: WriteOpts) -> io::Result<Box<dyn Write + Send>>;
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn copy_file(&self, from: &Path, to: &Path, progress: &dyn Fn(u64)) -> io::Result<u64>;
    fn remove_file(&self, p: &Path) -> io::Result<()>;
    fn remove_dir(&self, p: &Path) -> io::Result<()>;
    fn create_dir(&self, p: &Path) -> io::Result<()>;
    fn set_times(&self, p: &Path, atime: Option<SystemTime>, mtime: Option<SystemTime>) -> io::Result<()>;
    fn canonicalize(&self, p: &Path) -> io::Result<PathBuf>;

    fn symlink(&self, target: &Path, link: &Path) -> io::Result<()> {
        let _ = (target, link);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "symbolic links are not supported",
        ))
    }

    fn set_permissions(&self, p: &Path, perms: &Perms) -> io::Result<()> {
        let _ = (p, perms);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "permissions are not supported",
        ))
    }
}

#[derive(Default)]
pub struct VfsRegistry {
    backends: HashMap<BackendId, Arc<dyn VirtualFs>>,
}

impl VfsRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self {
            backends: HashMap::new(),
        }
    }

    #[must_use]
    pub fn with_local() -> Self {
        let mut reg = Self::new();
        reg.register(Arc::new(LocalFs));
        reg
    }

    pub fn register(&mut self, fs: Arc<dyn VirtualFs>) {
        self.backends.insert(fs.id(), fs);
    }

    #[must_use]
    pub fn get(&self, id: &BackendId) -> Option<Arc<dyn VirtualFs>> {
        self.backends.get(id).cloned()
    }

    pub fn resolve(&self, path: &VPath) -> io::Result<Arc<dyn VirtualFs>> {
        self.get(&path.backend).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("no VirtualFs backend registered for {:?}", path.backend),
            )
        })
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct LocalFs;

impl LocalFs {
    fn entry_to_vmeta(entry: Entry) -> VMetadata {
        VMetadata {
            kind: entry.kind,
            size: entry.size.unwrap_or(0),
            mtime: entry.mtime,
            perms: entry.perms,
            is_hidden: entry.is_hidden,
            link_target: entry.link_target,
            hard_link: None,
        }
    }
}

impl VirtualFs for LocalFs {
    fn id(&self) -> BackendId {
        BackendId::Local
    }

    fn capabilities(&self) -> VfsCaps {
        let base = VfsCaps::TRASH
            | VfsCaps::SYMLINKS
            | VfsCaps::PERMS
            | VfsCaps::GIT
            | VfsCaps::SEEK
            | VfsCaps::SET_TIMES;
        if cfg!(any(windows, target_os = "macos")) {
            base | VfsCaps::HIDDEN_ATTR
        } else {
            base
        }
    }

    fn read_dir(&self, p: &Path) -> io::Result<Box<dyn Iterator<Item = io::Result<VDirEntry>> + Send>> {
        let iter = fs::read_dir(p)?.map(|res| {
            res.map(|de| {
                let path = de.path();
                let name = de.file_name().to_string_lossy().into_owned();
                VDirEntry {
                    name,
                    path,
                    metadata: None,
                }
            })
        });
        Ok(Box::new(iter))
    }

    fn metadata(&self, p: &Path) -> io::Result<VMetadata> {
        let meta = fs::metadata(p)?;
        let entry = Entry::from_path(p);
        let kind = if meta.is_dir() {
            EntryKind::Dir
        } else if meta.is_file() {
            EntryKind::File
        } else {
            entry.kind
        };
        Ok(VMetadata {
            kind,
            size: meta.len(),
            mtime: meta.modified().ok(),
            perms: entry.perms,
            is_hidden: entry.is_hidden,
            link_target: None,
            hard_link: hard_link_id(&meta),
        })
    }

    fn symlink_metadata(&self, p: &Path) -> io::Result<VMetadata> {
        let meta = fs::symlink_metadata(p)?;
        let name = p.file_name().map_or_else(
            || p.to_string_lossy().into_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let mut vmeta = Self::entry_to_vmeta(Entry::from_metadata(p.to_path_buf(), name, &meta));
        vmeta.hard_link = hard_link_id(&meta);
        Ok(vmeta)
    }

    fn open_read(&self, p: &Path) -> io::Result<Box<dyn ReadSeek + Send>> {
        Ok(Box::new(File::open(p)?))
    }

    fn create_write(&self, p: &Path, opts: WriteOpts) -> io::Result<Box<dyn Write + Send>> {
        let mut open = OpenOptions::new();
        open.write(true);
        if opts.create_new {
            open.create_new(true);
        } else {
            open.create(true);
        }
        if opts.append {
            open.append(true);
        } else if opts.truncate {
            open.truncate(true);
        }
        let file = open.open(p)?;
        apply_hidden_on_create(p, opts.no_hide)?;
        Ok(Box::new(file))
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)?;
        apply_hidden_on_create(to, false)?;
        Ok(())
    }

    fn copy_file(&self, from: &Path, to: &Path, progress: &dyn Fn(u64)) -> io::Result<u64> {
        let mut reader = File::open(from)?;
        let mut writer = File::create(to)?;
        let mut buf = [0u8; 64 * 1024];
        let mut total: u64 = 0;
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            writer.write_all(&buf[..n])?;
            total += u64::try_from(n).unwrap_or(0);
            progress(total);
        }
        apply_hidden_on_create(to, false)?;
        Ok(total)
    }

    fn remove_file(&self, p: &Path) -> io::Result<()> {
        fs::remove_file(p)
    }

    fn remove_dir(&self, p: &Path) -> io::Result<()> {
        fs::remove_dir(p)
    }

    fn create_dir(&self, p: &Path) -> io::Result<()> {
        fs::create_dir(p)?;
        apply_hidden_on_create(p, false)?;
        Ok(())
    }

    fn set_times(&self, p: &Path, atime: Option<SystemTime>, mtime: Option<SystemTime>) -> io::Result<()> {
        let file = open_for_times(p)?;
        let mut times = FileTimes::new();
        if let Some(a) = atime {
            times = times.set_accessed(a);
        }
        if let Some(m) = mtime {
            times = times.set_modified(m);
        }
        file.set_times(times)
    }

    fn canonicalize(&self, p: &Path) -> io::Result<PathBuf> {
        fs::canonicalize(p)
    }

    fn symlink(&self, target: &Path, link: &Path) -> io::Result<()> {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link)
        }
        #[cfg(windows)]
        {
            let resolved = link
                .parent()
                .map_or_else(|| target.to_path_buf(), |parent| parent.join(target));
            if resolved.is_dir() {
                std::os::windows::fs::symlink_dir(target, link)
            } else {
                std::os::windows::fs::symlink_file(target, link)
            }
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = (target, link);
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "symbolic links are not supported",
            ))
        }
    }

    fn set_permissions(&self, p: &Path, perms: &Perms) -> io::Result<()> {
        match perms {
            #[cfg(unix)]
            Perms::Unix(mode) => {
                use std::os::unix::fs::PermissionsExt as _;
                fs::set_permissions(p, fs::Permissions::from_mode(mode & 0o7777))
            }
            Perms::Windows { readonly, .. } => {
                let mut current = fs::metadata(p)?.permissions();
                current.set_readonly(*readonly);
                fs::set_permissions(p, current)
            }
            #[cfg(not(unix))]
            Perms::Unix(_) => Ok(()),
        }
    }
}

#[cfg(windows)]
fn open_for_times(p: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt as _;
    const FILE_WRITE_ATTRIBUTES: u32 = 0x0100;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    OpenOptions::new()
        .access_mode(FILE_WRITE_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(p)
}

#[cfg(not(windows))]
fn open_for_times(p: &Path) -> io::Result<File> {
    File::open(p)
}

#[derive(Debug, Clone)]
enum MemNode {
    Dir { mtime: SystemTime },
    File { data: Vec<u8>, mtime: SystemTime },
}

#[derive(Debug)]
pub struct MemFs {
    id: BackendId,
    nodes: Arc<RwLock<BTreeMap<PathBuf, MemNode>>>,
}

impl Default for MemFs {
    fn default() -> Self {
        Self::new()
    }
}

impl MemFs {
    #[must_use]
    pub fn new() -> Self {
        Self::with_id(BackendId::Remote("mem".to_owned()))
    }

    #[must_use]
    pub fn with_id(id: BackendId) -> Self {
        let mut map = BTreeMap::new();
        map.insert(
            PathBuf::from("/"),
            MemNode::Dir {
                mtime: SystemTime::now(),
            },
        );
        Self {
            id,
            nodes: Arc::new(RwLock::new(map)),
        }
    }

    fn normalize(p: &Path) -> PathBuf {
        let s = p.to_string_lossy().replace('\\', "/");
        let mut parts: Vec<&str> = Vec::new();
        for seg in s.split('/') {
            if seg.is_empty() || seg == "." {
                continue;
            }
            if seg == ".." {
                parts.pop();
            } else {
                parts.push(seg);
            }
        }
        if parts.is_empty() {
            PathBuf::from("/")
        } else {
            PathBuf::from(format!("/{}", parts.join("/")))
        }
    }

    fn node_meta(path: &Path, node: &MemNode) -> VMetadata {
        let name = path
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let is_hidden = is_hidden_name(&name);
        match node {
            MemNode::Dir { mtime } => VMetadata {
                kind: EntryKind::Dir,
                size: 0,
                mtime: Some(*mtime),
                perms: None,
                is_hidden,
                link_target: None,
                hard_link: None,
            },
            MemNode::File { data, mtime } => VMetadata {
                kind: EntryKind::File,
                size: u64::try_from(data.len()).unwrap_or(u64::MAX),
                mtime: Some(*mtime),
                perms: None,
                is_hidden,
                link_target: None,
                hard_link: None,
            },
        }
    }
}

struct MemWriter {
    nodes: Arc<RwLock<BTreeMap<PathBuf, MemNode>>>,
    path: PathBuf,
    buf: Vec<u8>,
}

impl Write for MemWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.buf.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let mut guard = self
            .nodes
            .write()
            .map_err(|_| io::Error::other("MemFs lock poisoned"))?;
        guard.insert(
            self.path.clone(),
            MemNode::File {
                data: self.buf.clone(),
                mtime: SystemTime::now(),
            },
        );
        Ok(())
    }
}

impl Drop for MemWriter {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

impl VirtualFs for MemFs {
    fn id(&self) -> BackendId {
        self.id.clone()
    }

    fn capabilities(&self) -> VfsCaps {
        VfsCaps::SEEK
    }

    fn read_dir(&self, p: &Path) -> io::Result<Box<dyn Iterator<Item = io::Result<VDirEntry>> + Send>> {
        let target = Self::normalize(p);
        let guard = self
            .nodes
            .read()
            .map_err(|_| io::Error::other("MemFs lock poisoned"))?;
        match guard.get(&target) {
            Some(MemNode::Dir { .. }) => {}
            Some(MemNode::File { .. }) => {
                return Err(io::Error::new(io::ErrorKind::NotADirectory, "not a directory"));
            }
            None => {
                return Err(io::Error::new(io::ErrorKind::NotFound, "directory not found"));
            }
        }
        let mut entries = Vec::new();
        for (path, node) in guard.iter() {
            if path != &target && path.parent() == Some(target.as_path()) {
                let name = path
                    .file_name()
                    .map_or_default(|n| n.to_string_lossy().into_owned());
                entries.push(Ok(VDirEntry {
                    name,
                    path: path.clone(),
                    metadata: Some(Self::node_meta(path, node)),
                }));
            }
        }
        Ok(Box::new(entries.into_iter()))
    }

    fn metadata(&self, p: &Path) -> io::Result<VMetadata> {
        let target = Self::normalize(p);
        let guard = self
            .nodes
            .read()
            .map_err(|_| io::Error::other("MemFs lock poisoned"))?;
        let node = guard
            .get(&target)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "not found"))?;
        Ok(Self::node_meta(&target, node))
    }

    fn symlink_metadata(&self, p: &Path) -> io::Result<VMetadata> {
        self.metadata(p)
    }

    fn open_read(&self, p: &Path) -> io::Result<Box<dyn ReadSeek + Send>> {
        let target = Self::normalize(p);
        let guard = self
            .nodes
            .read()
            .map_err(|_| io::Error::other("MemFs lock poisoned"))?;
        match guard.get(&target) {
            Some(MemNode::File { data, .. }) => Ok(Box::new(Cursor::new(data.clone()))),
            Some(MemNode::Dir { .. }) => Err(io::Error::new(io::ErrorKind::IsADirectory, "is a directory")),
            None => Err(io::Error::new(io::ErrorKind::NotFound, "not found")),
        }
    }

    fn create_write(&self, p: &Path, opts: WriteOpts) -> io::Result<Box<dyn Write + Send>> {
        let target = Self::normalize(p);
        let mut guard = self
            .nodes
            .write()
            .map_err(|_| io::Error::other("MemFs lock poisoned"))?;
        if let Some(parent) = target.parent()
            && !matches!(guard.get(parent), Some(MemNode::Dir { .. }))
        {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "parent directory missing",
            ));
        }
        if opts.create_new && guard.contains_key(&target) {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, "already exists"));
        }
        let existing_buf = match guard.get(&target) {
            Some(MemNode::Dir { .. }) => {
                return Err(io::Error::new(io::ErrorKind::IsADirectory, "is a directory"));
            }
            Some(MemNode::File { data, .. }) if opts.append || !opts.truncate => data.clone(),
            _ => Vec::new(),
        };
        guard.insert(
            target.clone(),
            MemNode::File {
                data: existing_buf.clone(),
                mtime: SystemTime::now(),
            },
        );
        Ok(Box::new(MemWriter {
            nodes: Arc::clone(&self.nodes),
            path: target,
            buf: existing_buf,
        }))
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let src = Self::normalize(from);
        let dst = Self::normalize(to);
        let mut guard = self
            .nodes
            .write()
            .map_err(|_| io::Error::other("MemFs lock poisoned"))?;
        if !guard.contains_key(&src) {
            return Err(io::Error::new(io::ErrorKind::NotFound, "source not found"));
        }
        if let Some(parent) = dst.parent()
            && !matches!(guard.get(parent), Some(MemNode::Dir { .. }))
        {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "destination parent missing",
            ));
        }
        let moving: Vec<(PathBuf, MemNode)> = guard
            .iter()
            .filter(|(k, _)| *k == &src || k.starts_with(&src))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (k, _) in &moving {
            guard.remove(k);
        }
        for (k, v) in moving {
            let suffix = k.strip_prefix(&src).unwrap_or(Path::new(""));
            let new_key = if suffix.as_os_str().is_empty() {
                dst.clone()
            } else {
                dst.join(suffix)
            };
            guard.insert(new_key, v);
        }
        Ok(())
    }

    fn copy_file(&self, from: &Path, to: &Path, progress: &dyn Fn(u64)) -> io::Result<u64> {
        let src = Self::normalize(from);
        let dst = Self::normalize(to);
        let mut guard = self
            .nodes
            .write()
            .map_err(|_| io::Error::other("MemFs lock poisoned"))?;
        let data = match guard.get(&src) {
            Some(MemNode::File { data, .. }) => data.clone(),
            Some(MemNode::Dir { .. }) => {
                return Err(io::Error::new(io::ErrorKind::IsADirectory, "is a directory"));
            }
            None => return Err(io::Error::new(io::ErrorKind::NotFound, "source not found")),
        };
        if let Some(parent) = dst.parent()
            && !matches!(guard.get(parent), Some(MemNode::Dir { .. }))
        {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "destination parent missing",
            ));
        }
        let len = u64::try_from(data.len()).unwrap_or(u64::MAX);
        guard.insert(
            dst,
            MemNode::File {
                data,
                mtime: SystemTime::now(),
            },
        );
        progress(len);
        Ok(len)
    }

    fn remove_file(&self, p: &Path) -> io::Result<()> {
        let target = Self::normalize(p);
        let mut guard = self
            .nodes
            .write()
            .map_err(|_| io::Error::other("MemFs lock poisoned"))?;
        match guard.get(&target) {
            Some(MemNode::File { .. }) => {
                guard.remove(&target);
                Ok(())
            }
            Some(MemNode::Dir { .. }) => Err(io::Error::new(io::ErrorKind::IsADirectory, "is a directory")),
            None => Err(io::Error::new(io::ErrorKind::NotFound, "not found")),
        }
    }

    fn remove_dir(&self, p: &Path) -> io::Result<()> {
        let target = Self::normalize(p);
        let mut guard = self
            .nodes
            .write()
            .map_err(|_| io::Error::other("MemFs lock poisoned"))?;
        match guard.get(&target) {
            Some(MemNode::Dir { .. }) => {}
            Some(MemNode::File { .. }) => {
                return Err(io::Error::new(io::ErrorKind::NotADirectory, "not a directory"));
            }
            None => return Err(io::Error::new(io::ErrorKind::NotFound, "not found")),
        }
        let has_children = guard
            .keys()
            .any(|k| k != &target && k.parent() == Some(target.as_path()));
        if has_children {
            return Err(io::Error::new(
                io::ErrorKind::DirectoryNotEmpty,
                "directory not empty",
            ));
        }
        guard.remove(&target);
        Ok(())
    }

    fn create_dir(&self, p: &Path) -> io::Result<()> {
        let target = Self::normalize(p);
        let mut guard = self
            .nodes
            .write()
            .map_err(|_| io::Error::other("MemFs lock poisoned"))?;
        if guard.contains_key(&target) {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, "already exists"));
        }
        if let Some(parent) = target.parent()
            && !matches!(guard.get(parent), Some(MemNode::Dir { .. }))
        {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "parent directory missing",
            ));
        }
        guard.insert(
            target,
            MemNode::Dir {
                mtime: SystemTime::now(),
            },
        );
        Ok(())
    }

    fn set_times(&self, _p: &Path, _atime: Option<SystemTime>, _mtime: Option<SystemTime>) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "set_times not supported on MemFs",
        ))
    }

    fn canonicalize(&self, p: &Path) -> io::Result<PathBuf> {
        let target = Self::normalize(p);
        let guard = self
            .nodes
            .read()
            .map_err(|_| io::Error::other("MemFs lock poisoned"))?;
        if guard.contains_key(&target) {
            Ok(target)
        } else {
            Err(io::Error::new(io::ErrorKind::NotFound, "not found"))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::SeekFrom;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    fn run_conformance_suite(vfs: &dyn VirtualFs, root: &Path) {
        let sub = root.join("sub");
        vfs.create_dir(&sub).unwrap();
        assert_eq!(vfs.metadata(&sub).unwrap().kind, EntryKind::Dir);

        let file_a = sub.join("a.txt");
        {
            let mut w = vfs.create_write(&file_a, WriteOpts::default()).unwrap();
            w.write_all(b"hello world").unwrap();
            w.flush().unwrap();
        }
        assert_eq!(vfs.metadata(&file_a).unwrap().size, 11);

        let create_new_err = vfs
            .create_write(
                &file_a,
                WriteOpts {
                    create_new: true,
                    ..WriteOpts::default()
                },
            )
            .err()
            .unwrap();
        assert_eq!(create_new_err.kind(), io::ErrorKind::AlreadyExists);

        let mut reader = vfs.open_read(&file_a).unwrap();
        reader.seek(SeekFrom::Start(6)).unwrap();
        let mut tail = String::new();
        reader.read_to_string(&mut tail).unwrap();
        assert_eq!(tail, "world");

        let file_b = sub.join("b.txt");
        let last_progress = AtomicU64::new(0);
        let copied = vfs
            .copy_file(&file_a, &file_b, &|n| {
                last_progress.store(n, Ordering::Relaxed);
            })
            .unwrap();
        assert_eq!(copied, 11);
        assert_eq!(last_progress.load(Ordering::Relaxed), 11);

        let file_c = sub.join("c.txt");
        vfs.rename(&file_b, &file_c).unwrap();
        assert!(vfs.metadata(&file_b).is_err());
        assert_eq!(vfs.metadata(&file_c).unwrap().size, 11);

        let names: Vec<String> = vfs.read_dir(&sub).unwrap().map(|r| r.unwrap().name).collect();
        assert!(names.contains(&"a.txt".to_owned()));
        assert!(names.contains(&"c.txt".to_owned()));

        assert!(vfs.canonicalize(&file_a).is_ok());

        vfs.remove_file(&file_a).unwrap();
        vfs.remove_file(&file_c).unwrap();
        vfs.remove_dir(&sub).unwrap();
        assert!(vfs.metadata(&sub).is_err());
    }

    #[test]
    fn conformance_local_fs() {
        let dir = tempfile::tempdir().unwrap();
        let fs = LocalFs;
        assert!(fs.capabilities().contains(VfsCaps::TRASH));
        assert!(fs.capabilities().contains(VfsCaps::SYMLINKS));
        assert!(fs.capabilities().contains(VfsCaps::PERMS));
        assert!(fs.capabilities().contains(VfsCaps::GIT));
        assert!(fs.capabilities().contains(VfsCaps::SEEK));
        run_conformance_suite(&fs, dir.path());
    }

    #[test]
    fn conformance_mem_fs() {
        let fs = MemFs::new();
        assert_eq!(fs.capabilities(), VfsCaps::SEEK);
        assert!(!fs.capabilities().contains(VfsCaps::TRASH));
        assert!(fs.set_times(Path::new("/"), None, None).is_err());
        run_conformance_suite(&fs, Path::new("/"));
    }

    #[test]
    fn registry_resolves_local_and_custom() {
        let mut reg = VfsRegistry::with_local();
        let mem = Arc::new(MemFs::new());
        reg.register(mem);
        assert!(reg.resolve(&VPath::local("/tmp")).is_ok());
        assert!(
            reg.resolve(&VPath {
                backend: BackendId::Remote("mem".to_owned()),
                path: PathBuf::from("/"),
            })
            .is_ok()
        );
        assert!(
            reg.resolve(&VPath {
                backend: BackendId::Remote("missing".to_owned()),
                path: PathBuf::from("/"),
            })
            .is_err()
        );
    }
}
