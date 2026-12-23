use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use assert_fs::TempDir;
use assert_fs::prelude::*;
use clifexp_engine::exec::{CommandOutcome, ExecContext, Status, UiEffect, execute};
use clifexp_engine::journal::{FsOp, NodeKind};
use clifexp_engine::syntax::Platform;
use clifexp_platform::meta::{Perms, format_size};
use clifexp_platform::vfs::{
    BackendId, LocalFs, ReadSeek, VDirEntry, VMetadata, VPath, VfsCaps, VirtualFs, WriteOpts,
};

struct CancelFs {
    flag: Arc<AtomicBool>,
}

struct TrippingReader {
    inner: Box<dyn ReadSeek + Send>,
    flag: Arc<AtomicBool>,
}

impl Read for TrippingReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buf)?;
        self.flag.store(true, Ordering::Relaxed);
        Ok(read)
    }
}

impl io::Seek for TrippingReader {
    fn seek(&mut self, pos: io::SeekFrom) -> io::Result<u64> {
        self.inner.seek(pos)
    }
}

impl VirtualFs for CancelFs {
    fn id(&self) -> BackendId {
        LocalFs.id()
    }
    fn capabilities(&self) -> VfsCaps {
        LocalFs.capabilities()
    }
    fn read_dir(&self, p: &Path) -> io::Result<Box<dyn Iterator<Item = io::Result<VDirEntry>> + Send>> {
        self.flag.store(true, Ordering::Relaxed);
        LocalFs.read_dir(p)
    }
    fn metadata(&self, p: &Path) -> io::Result<VMetadata> {
        LocalFs.metadata(p)
    }
    fn symlink_metadata(&self, p: &Path) -> io::Result<VMetadata> {
        LocalFs.symlink_metadata(p)
    }
    fn open_read(&self, p: &Path) -> io::Result<Box<dyn ReadSeek + Send>> {
        Ok(Box::new(TrippingReader {
            inner: LocalFs.open_read(p)?,
            flag: Arc::clone(&self.flag),
        }))
    }
    fn create_write(&self, p: &Path, opts: WriteOpts) -> io::Result<Box<dyn Write + Send>> {
        LocalFs.create_write(p, opts)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        LocalFs.rename(from, to)
    }
    fn copy_file(&self, from: &Path, to: &Path, progress: &dyn Fn(u64)) -> io::Result<u64> {
        LocalFs.copy_file(from, to, progress)
    }
    fn remove_file(&self, p: &Path) -> io::Result<()> {
        LocalFs.remove_file(p)
    }
    fn remove_dir(&self, p: &Path) -> io::Result<()> {
        LocalFs.remove_dir(p)
    }
    fn create_dir(&self, p: &Path) -> io::Result<()> {
        LocalFs.create_dir(p)
    }
    fn set_times(&self, p: &Path, atime: Option<SystemTime>, mtime: Option<SystemTime>) -> io::Result<()> {
        LocalFs.set_times(p, atime, mtime)
    }
    fn canonicalize(&self, p: &Path) -> io::Result<PathBuf> {
        LocalFs.canonicalize(p)
    }
    fn set_permissions(&self, p: &Path, perms: &Perms) -> io::Result<()> {
        LocalFs.set_permissions(p, perms)
    }
}

fn context(dir: &Path, fs: Arc<dyn VirtualFs>) -> ExecContext {
    let mut ctx = ExecContext::new(fs, VPath::local(dir), dir);
    ctx.platform = Platform::current();
    ctx
}

fn run(dir: &Path, line: &str) -> CommandOutcome {
    execute(line, &context(dir, Arc::new(LocalFs)))
}

fn cancelling(dir: &Path, line: &str) -> CommandOutcome {
    let flag = Arc::new(AtomicBool::new(false));
    let mut ctx = context(
        dir,
        Arc::new(CancelFs {
            flag: Arc::clone(&flag),
        }),
    );
    ctx.cancel = flag;
    execute(line, &ctx)
}

fn sep(text: &str) -> String {
    text.replace('/', &Platform::current().separator().to_string())
}

fn rows(lines: &[(&str, &str)]) -> Vec<String> {
    let width = lines.iter().map(|(size, _)| size.len()).max().unwrap_or(0);
    lines
        .iter()
        .map(|(size, path)| format!("{size:>width$}  {}", sep(path)))
        .collect()
}

fn tree() -> TempDir {
    let dir = TempDir::new().unwrap();
    dir.child("a.txt").write_str("hello").unwrap();
    dir.child("big.bin").write_binary(&[7; 3000]).unwrap();
    dir.child("src/one.rs").write_str("1").unwrap();
    dir.child("src/nested/two.rs").write_binary(&[1; 2000]).unwrap();
    dir
}

fn read(path: &Path) -> Vec<u8> {
    let mut data = Vec::new();
    LocalFs.open_read(path).unwrap().read_to_end(&mut data).unwrap();
    data
}

fn write(path: &Path, data: &[u8]) {
    LocalFs
        .create_write(path, WriteOpts::default())
        .unwrap()
        .write_all(data)
        .unwrap();
}

#[test]
fn du_prints_directories_after_their_children() {
    let dir = tree();
    let outcome = run(dir.path(), "du");
    assert_eq!(outcome.status, Status::Ok);
    assert_eq!(
        outcome.stdout,
        rows(&[("2", "./src/nested"), ("2", "./src"), ("5", ".")])
    );
    assert_eq!(outcome.links[2].path, dir.path().to_path_buf());
    assert_eq!(
        run(dir.path(), "du src").stdout,
        rows(&[("2", "src/nested"), ("2", "src")])
    );
}

#[test]
fn du_depth_summary_all_and_human() {
    let dir = tree();
    assert_eq!(
        run(dir.path(), "du -d 1").stdout,
        rows(&[("2", "./src"), ("5", ".")])
    );
    assert_eq!(run(dir.path(), "du -s").stdout, rows(&[("5", ".")]));
    assert_eq!(
        run(dir.path(), "du -s src a.txt").stdout,
        rows(&[("2", "src"), ("1", "a.txt")])
    );
    assert_eq!(
        run(dir.path(), "du -a src").stdout,
        rows(&[
            ("2", "src/nested/two.rs"),
            ("2", "src/nested"),
            ("1", "src/one.rs"),
            ("2", "src")
        ])
    );
    let human = format_size(Some(5006));
    assert_eq!(run(dir.path(), "du -sh").stdout, rows(&[(&human, ".")]));
    assert_eq!(run(dir.path(), "du -s -d 1").status, Status::Err(2));
}

#[test]
fn du_reports_missing_operands_and_continues() {
    let dir = tree();
    let outcome = run(dir.path(), "du -s nope src");
    assert_eq!(outcome.status, Status::Err(1));
    assert_eq!(outcome.stderr, vec!["du: nope: no such file or directory"]);
    assert_eq!(outcome.stdout, rows(&[("2", "src")]));
}

#[cfg(unix)]
#[test]
fn du_counts_a_hard_linked_file_once() {
    let dir = tree();
    dir.child("dup").create_dir_all().unwrap();
    std::fs::hard_link(dir.path().join("big.bin"), dir.path().join("dup/same.bin")).unwrap();
    assert_eq!(run(dir.path(), "du -s").stdout, rows(&[("5", ".")]));
    let outcome = run(dir.path(), "du -a");
    assert!(
        !outcome.stdout.iter().any(|line| line.ends_with("same.bin")),
        "{:?}",
        outcome.stdout
    );
    assert_eq!(
        run(dir.path(), "du -s big.bin dup").stdout,
        rows(&[("3", "big.bin"), ("0", "dup")])
    );
}

#[cfg(unix)]
#[test]
fn du_does_not_follow_symlinks() {
    let dir = tree();
    std::os::unix::fs::symlink(dir.path().join("src"), dir.path().join("lnk")).unwrap();
    assert_eq!(run(dir.path(), "du -s").stdout, rows(&[("5", ".")]));
}

#[test]
fn du_honors_cancellation_during_the_scan() {
    let dir = tree();
    let outcome = cancelling(dir.path(), "du");
    assert_eq!(outcome.status, Status::Err(130));
    assert!(outcome.stdout.is_empty());
}

fn pattern() -> Vec<u8> {
    (0..1024u32).map(|i| u8::try_from(i % 251).unwrap()).collect()
}

#[test]
fn dd_copies_a_whole_file_and_journals_the_new_output() {
    let dir = TempDir::new().unwrap();
    write(&dir.path().join("in"), &pattern());
    let outcome = run(dir.path(), "dd if=in of=out");
    assert_eq!(outcome.status, Status::Ok, "{:?}", outcome.stderr);
    assert_eq!(read(&dir.path().join("out")), pattern());
    assert_eq!(
        outcome.stdout,
        vec![format!(
            "1024 bytes ({}) copied, 2+0 records in, 2+0 records out",
            format_size(Some(1024))
        )]
    );
    assert_eq!(
        outcome.journal.unwrap().ops,
        vec![FsOp::Create {
            path: dir.path().join("out"),
            kind: NodeKind::File,
        }]
    );
    assert!(!dir.path().join(".out.clifexp-part").exists());
}

#[test]
fn dd_skip_count_and_partial_blocks_are_byte_exact() {
    let dir = TempDir::new().unwrap();
    let data = pattern();
    write(&dir.path().join("in"), &data);
    let outcome = run(dir.path(), "dd if=in of=out bs=100 skip=2 count=3");
    assert_eq!(read(&dir.path().join("out")), data[200..500]);
    assert!(outcome.stdout[0].ends_with("3+0 records in, 3+0 records out"));

    let outcome = run(dir.path(), "dd if=in of=out bs=1000");
    assert_eq!(read(&dir.path().join("out")), data);
    assert!(outcome.stdout[0].ends_with("1+1 records in, 1+1 records out"));
    assert!(outcome.journal.is_none());
    assert_eq!(outcome.effects, vec![UiEffect::Reload]);

    run(dir.path(), "dd if=in of=out bs=1M status=none");
    assert_eq!(read(&dir.path().join("out")), data);
    assert!(
        run(dir.path(), "dd if=in of=out bs=1k skip=5 status=none")
            .stdout
            .is_empty()
    );
    assert!(read(&dir.path().join("out")).is_empty());
}

#[test]
fn dd_seek_keeps_the_prefix_and_truncates_after_the_data() {
    let dir = TempDir::new().unwrap();
    let data = pattern();
    write(&dir.path().join("in"), &data);
    write(&dir.path().join("out"), &[b'Z'; 1000]);
    run(dir.path(), "dd if=in of=out bs=10 seek=5 count=2");
    let mut expected = vec![b'Z'; 50];
    expected.extend_from_slice(&data[..20]);
    assert_eq!(read(&dir.path().join("out")), expected);

    run(dir.path(), "dd if=in of=fresh bs=4 seek=2 count=1");
    assert_eq!(
        read(&dir.path().join("fresh")),
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3]
    );

    write(&dir.path().join("short"), b"ab");
    run(dir.path(), "dd if=in of=short bs=4 seek=1 count=1");
    assert_eq!(read(&dir.path().join("short")), [b'a', b'b', 0, 0, 0, 1, 2, 3]);
}

#[test]
fn dd_parses_sizes_and_rejects_bad_operands() {
    let dir = TempDir::new().unwrap();
    write(&dir.path().join("in"), &pattern());
    for (line, message) in [
        ("dd if=in of=out bs=1x", "dd: invalid number: '1x'"),
        ("dd if=in of=out bs=0", "dd: invalid number: 'bs=0'"),
        ("dd if=in of=out bs=2G", "dd: bs is too large (at most 1G)"),
        (
            "dd if=in of=out conv=notrunc",
            "dd: unrecognized operand 'conv=notrunc'",
        ),
        ("dd if=in of=out junk", "dd: unrecognized operand 'junk'"),
        ("dd if=in of=out status=loud", "dd: invalid status level: 'loud'"),
        (
            "dd of=out",
            "dd: missing operand 'if=FILE' (standard input is not supported)",
        ),
        (
            "dd if=in",
            "dd: missing operand 'of=FILE' (standard output is not supported)",
        ),
    ] {
        let outcome = run(dir.path(), line);
        assert_eq!(outcome.status, Status::Err(2), "{line}");
        assert_eq!(outcome.stderr[0], message, "{line}");
    }
    let outcome = run(dir.path(), "dd if=in of=out bs=2b count=1 status=none");
    assert_eq!(outcome.status, Status::Ok);
    assert_eq!(read(&dir.path().join("out")).len(), 1024);
    run(dir.path(), "dd if=in of=out bs=1kB count=1 status=none");
    assert_eq!(read(&dir.path().join("out")).len(), 1000);
    assert!(!dir.path().join("out-missing").exists());
}

#[test]
fn dd_refuses_devices_directories_and_missing_input() {
    let dir = TempDir::new().unwrap();
    write(&dir.path().join("in"), &pattern());
    dir.child("sub").create_dir_all().unwrap();
    let cases = vec![
        ("dd if=sub of=out".to_owned(), "dd: sub: not a regular file"),
        ("dd if=in of=sub".to_owned(), "dd: sub: not a regular file"),
        (
            "dd if=nope of=out".to_owned(),
            "dd: nope: no such file or directory",
        ),
        (
            r"dd 'if=\\.\PhysicalDrive0' of=out".to_owned(),
            r"dd: \\.\PhysicalDrive0: not a regular file",
        ),
    ];
    for (line, message) in cases {
        let outcome = run(dir.path(), &line);
        assert_eq!(outcome.status, Status::Err(1), "{line}");
        assert_eq!(outcome.stderr[0], message, "{line}");
    }
    assert!(!dir.path().join("out").exists());
}

#[cfg(unix)]
#[test]
fn dd_refuses_device_files() {
    let dir = TempDir::new().unwrap();
    write(&dir.path().join("in"), b"x");
    let outcome = run(dir.path(), "dd if=/dev/zero of=out count=1");
    assert_eq!(outcome.stderr[0], "dd: /dev/zero: not a regular file");
    let outcome = run(dir.path(), "dd if=in of=/dev/null");
    assert_eq!(outcome.stderr[0], "dd: /dev/null: not a regular file");
    assert!(!dir.path().join("out").exists());
}

#[test]
fn dd_cancel_mid_copy_leaves_no_output() {
    let dir = TempDir::new().unwrap();
    write(&dir.path().join("in"), &pattern());
    let outcome = cancelling(dir.path(), "dd if=in of=out bs=16");
    assert_eq!(outcome.status, Status::Err(130));
    assert!(!dir.path().join("out").exists());
    assert!(!dir.path().join(".out.clifexp-part").exists());

    write(&dir.path().join("out"), b"keep");
    let outcome = cancelling(dir.path(), "dd if=in of=out bs=16");
    assert_eq!(outcome.status, Status::Err(130));
    assert_eq!(read(&dir.path().join("out")), b"keep");
}
