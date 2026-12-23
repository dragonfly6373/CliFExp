use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use assert_fs::TempDir;
use assert_fs::prelude::*;
use clifexp_engine::exec::{Choice, CommandOutcome, ExecContext, ScriptedPrompter, Status, execute};
use clifexp_engine::journal::{FsOp, NodeKind};
use clifexp_engine::syntax::Platform;
use clifexp_platform::meta::EntryKind;
use clifexp_platform::vfs::{LocalFs, VPath, VirtualFs, WriteOpts};

fn context(dir: &Path, answers: &[Choice]) -> ExecContext {
    let mut ctx = ExecContext::new(Arc::new(LocalFs), VPath::local(dir), dir);
    ctx.platform = Platform::current();
    ctx.prompter = Arc::new(ScriptedPrompter::new(answers.iter().copied()));
    ctx
}

fn run(dir: &Path, line: &str) -> CommandOutcome {
    execute(line, &context(dir, &[]))
}

fn run_answering(dir: &Path, line: &str, answers: &[Choice]) -> CommandOutcome {
    execute(line, &context(dir, answers))
}

fn old_time() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_600_000_000)
}

fn source_tree() -> TempDir {
    let dir = TempDir::new().unwrap();
    dir.child("proj/readme.md").write_str("# hi\n").unwrap();
    dir.child("proj/src/main.rs").write_str("fn main() {}\n").unwrap();
    dir.child("proj/src/deep/data.bin")
        .write_binary(&[0, 1, 2, 3, 255])
        .unwrap();
    dir.child("proj/empty").create_dir_all().unwrap();
    dir.child("proj/Ünïcode é.txt").write_str("ü\n").unwrap();
    for path in [
        "proj/readme.md",
        "proj/src/main.rs",
        "proj/src/deep/data.bin",
        "proj/Ünïcode é.txt",
        "proj/src/deep",
        "proj/src",
        "proj/empty",
        "proj",
    ] {
        LocalFs
            .set_times(&dir.path().join(path), Some(old_time()), Some(old_time()))
            .unwrap();
    }
    dir
}

fn read(path: &Path) -> Vec<u8> {
    let mut data = Vec::new();
    LocalFs.open_read(path).unwrap().read_to_end(&mut data).unwrap();
    data
}

fn snapshot(root: &Path) -> Vec<(String, Option<Vec<u8>>, SystemTime)> {
    let mut items = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in LocalFs.read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let meta = LocalFs.symlink_metadata(&entry.path).unwrap();
            let rel = entry
                .path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if matches!(meta.kind, EntryKind::Dir) {
                stack.push(entry.path.clone());
                items.push((format!("{rel}/"), None, meta.mtime.unwrap()));
            } else {
                items.push((rel, Some(read(&entry.path)), meta.mtime.unwrap()));
            }
        }
    }
    items.sort_by(|a, b| a.0.cmp(&b.0));
    items
}

fn assert_same_tree(left: &Path, right: &Path) {
    let a = snapshot(left);
    let b = snapshot(right);
    assert_eq!(
        a.iter().map(|(name, data, _)| (name, data)).collect::<Vec<_>>(),
        b.iter().map(|(name, data, _)| (name, data)).collect::<Vec<_>>()
    );
    for ((name, _, left_time), (_, _, right_time)) in a.iter().zip(&b) {
        let delta = left_time
            .duration_since(*right_time)
            .unwrap_or_else(|error| error.duration());
        assert!(
            delta <= Duration::from_secs(2),
            "{name}: mtime differs by {delta:?}"
        );
    }
}

#[test]
fn tar_gz_round_trip_create_list_extract() {
    let dir = source_tree();
    let outcome = run(dir.path(), "tar -czf out.tgz proj");
    assert_eq!(outcome.status, Status::Ok, "{:?}", outcome.stderr);
    assert_eq!(
        outcome.journal.unwrap().ops,
        vec![FsOp::Create {
            path: dir.path().join("out.tgz"),
            kind: NodeKind::File,
        }]
    );
    assert_eq!(read(&dir.path().join("out.tgz"))[..2], [0x1f, 0x8b]);
    assert!(!dir.path().join(".out.tgz.clifexp-part").exists());

    let listing = run(dir.path(), "tar -tf out.tgz").stdout;
    assert_eq!(listing[0], "proj/");
    assert!(listing.contains(&"proj/src/deep/data.bin".to_owned()));
    assert!(listing.contains(&"proj/Ünïcode é.txt".to_owned()));
    let verbose = run(dir.path(), "tar -tvf out.tgz").stdout;
    assert!(
        verbose
            .iter()
            .any(|line| line.ends_with(" proj/readme.md") && line.contains("2020-09-13"))
    );

    dir.child("dest").create_dir_all().unwrap();
    let outcome = run(dir.path(), "tar -xf out.tgz -C dest");
    assert_eq!(outcome.status, Status::Ok, "{:?}", outcome.stderr);
    assert_eq!(outcome.stdout, vec!["extracted 8 entries"]);
    assert_eq!(
        outcome.journal.unwrap().ops,
        vec![FsOp::Create {
            path: dir.path().join("dest").join("proj"),
            kind: NodeKind::Dir,
        }]
    );
    assert_same_tree(&dir.path().join("proj"), &dir.path().join("dest/proj"));
}

#[test]
fn tar_plain_and_create_options() {
    let dir = source_tree();
    assert_eq!(
        run(dir.path(), "tar -cf plain.tar -C proj src").status,
        Status::Ok
    );
    assert_ne!(read(&dir.path().join("plain.tar"))[..2], [0x1f, 0x8b]);
    assert_eq!(
        run(dir.path(), "tar -tf plain.tar").stdout,
        vec!["src/", "src/deep/", "src/deep/data.bin", "src/main.rs"]
    );
    assert_eq!(
        run(dir.path(), "tar -czf ./x.tar -v proj/readme.md").stdout,
        vec!["proj/readme.md"]
    );
    assert_eq!(read(&dir.path().join("x.tar"))[..2], [0x1f, 0x8b]);
    assert_eq!(
        run(dir.path(), "tar -cf abs.tar ../x/proj/readme.md").status,
        Status::Err(1)
    );

    let outcome = run(dir.path(), "tar -cf none.tar");
    assert_eq!(outcome.status, Status::Err(2));
    assert_eq!(run(dir.path(), "tar -f a.tar").status, Status::Err(2));
    assert_eq!(run(dir.path(), "tar -c -x -f a.tar p").status, Status::Err(2));

    let outcome = run_answering(dir.path(), "tar -cf plain.tar proj", &[Choice::No]);
    assert_eq!(outcome.status, Status::Ok);
    assert_eq!(run(dir.path(), "tar -tf plain.tar").stdout[0], "src/");
}

#[test]
fn tar_archive_of_the_cwd_skips_itself() {
    let dir = source_tree();
    let outcome = run(&dir.path().join("proj"), "tar -czf self.tgz .");
    assert_eq!(outcome.status, Status::Ok, "{:?}", outcome.stderr);
    let listing = run(&dir.path().join("proj"), "tar -tf self.tgz").stdout;
    assert!(
        !listing.iter().any(|line| line.contains("self.tgz")),
        "{listing:?}"
    );
    assert_eq!(listing[0], "./");
    assert!(
        listing
            .iter()
            .any(|line| line == "./readme.md" || line == "readme.md"),
        "{listing:?}"
    );
}

#[test]
fn zip_round_trip_create_list_extract() {
    let dir = source_tree();
    let outcome = run(dir.path(), "zip -r out.zip proj");
    assert_eq!(outcome.status, Status::Ok, "{:?}", outcome.stderr);
    assert!(outcome.stdout.contains(&"  adding: proj/src/main.rs".to_owned()));
    assert!(run(dir.path(), "zip -rq q.zip proj").stdout.is_empty());

    let listing = run(dir.path(), "unzip -l out.zip").stdout;
    assert_eq!(listing[0], "  Length      Date    Time    Name");
    assert!(
        listing
            .iter()
            .any(|line| line.ends_with("   proj/src/deep/data.bin") && line.trim_start().starts_with('5'))
    );
    assert!(listing.last().unwrap().ends_with("8 files"));

    let outcome = run(dir.path(), "unzip -d dest out.zip");
    assert_eq!(outcome.status, Status::Ok, "{:?}", outcome.stderr);
    assert_eq!(outcome.stdout, vec!["extracted 8 entries to dest"]);
    assert_eq!(
        outcome.journal.unwrap().ops,
        vec![FsOp::Create {
            path: dir.path().join("dest"),
            kind: NodeKind::Dir,
        }]
    );
    assert_same_tree(&dir.path().join("proj"), &dir.path().join("dest/proj"));
}

#[test]
fn zip_without_r_adds_only_the_directory_entry() {
    let dir = source_tree();
    run(dir.path(), "zip -q flat.zip proj proj/readme.md");
    let listing = run(dir.path(), "unzip -l flat.zip").stdout;
    let names: Vec<_> = listing[2..listing.len() - 2]
        .iter()
        .map(|line| line.rsplit("   ").next().unwrap().to_owned())
        .collect();
    assert_eq!(names, vec!["proj/", "proj/readme.md"]);
}

#[test]
fn unzip_conflicts_prompt_or_follow_o_and_n() {
    let dir = source_tree();
    run(dir.path(), "zip -rq out.zip proj");
    let target = dir.path().join("proj/readme.md");
    let write = |data: &[u8]| {
        LocalFs
            .create_write(&target, WriteOpts::default())
            .unwrap()
            .write_all(data)
            .unwrap();
    };
    write(b"local");
    let outcome = run(dir.path(), "unzip -n out.zip");
    assert_eq!(outcome.status, Status::Ok, "{:?}", outcome.stderr);
    assert_eq!(read(&target), b"local");

    let outcome = run_answering(
        dir.path(),
        "unzip out.zip",
        &[Choice::No, Choice::No, Choice::No, Choice::No],
    );
    assert_eq!(outcome.status, Status::Ok);
    assert_eq!(read(&target), b"local");

    let outcome = run_answering(dir.path(), "unzip out.zip", &[Choice::Cancel]);
    assert_eq!(outcome.status, Status::Err(130));
    assert_eq!(read(&target), b"local");

    let outcome = run_answering(dir.path(), "unzip out.zip", &[Choice::All]);
    assert_eq!(outcome.status, Status::Ok);
    assert_eq!(read(&target), b"# hi\n");

    write(b"local");
    assert_eq!(run(dir.path(), "unzip -o out.zip").status, Status::Ok);
    assert_eq!(read(&target), b"# hi\n");
    assert_eq!(run(dir.path(), "unzip -o -n out.zip").status, Status::Err(2));
}

type RawEntry<'a> = (&'a [u8], tar::EntryType, &'a [u8], &'a [u8]);

fn raw_tar(entries: &[RawEntry<'_>]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for (name, kind, link, data) in entries {
        let mut header = tar::Header::new_old();
        header.as_old_mut().name[..name.len()].copy_from_slice(name);
        header.as_old_mut().linkname[..link.len()].copy_from_slice(link);
        header.set_entry_type(*kind);
        header.set_mode(0o644);
        header.set_size(data.len() as u64);
        header.set_cksum();
        builder.append(&header, *data).unwrap();
    }
    builder.into_inner().unwrap()
}

fn write_file(path: &Path, data: &[u8]) {
    LocalFs
        .create_write(path, WriteOpts::default())
        .unwrap()
        .write_all(data)
        .unwrap();
}

#[test]
fn tar_slip_entries_are_refused_and_nothing_escapes() {
    let dir = TempDir::new().unwrap();
    dir.child("dest").create_dir_all().unwrap();
    let outside = dir.path().join("abs-evil.txt");
    let absolute = outside.to_string_lossy().replace('\\', "/");
    let file = tar::EntryType::Regular;
    let link = tar::EntryType::Symlink;
    let data = raw_tar(&[
        (b"../evil.txt", file, b"", b"evil"),
        (absolute.as_bytes(), file, b"", b"evil"),
        (b"ok/../../evil2.txt", file, b"", b"evil"),
        (b"escape", link, b"../..", b""),
        (b"abs-link", link, b"/etc", b""),
        (b"here", link, b".", b""),
        (b"here/inner", link, b"../outside", b""),
        (b"here/x.txt", file, b"", b"via link"),
        (b"good.txt", file, b"", b"good"),
    ]);
    write_file(&dir.path().join("evil.tar"), &data);
    let outcome = run(dir.path(), "tar -xf evil.tar -C dest");
    assert_eq!(outcome.status, Status::Err(1));
    let errors = outcome.stderr.join("\n");
    assert!(
        errors.contains("tar: ../evil.txt: '..' refused (outside the destination)"),
        "{errors}"
    );
    assert!(errors.contains("absolute path refused"), "{errors}");
    assert!(
        errors.contains("tar: ok/../../evil2.txt: '..' refused"),
        "{errors}"
    );
    assert!(
        errors.contains("tar: escape: symbolic link to '../..' refused"),
        "{errors}"
    );
    assert!(
        errors.contains("tar: abs-link: symbolic link to '/etc' refused"),
        "{errors}"
    );
    assert!(
        errors.contains("tar: here/inner: refusing to extract through the symbolic link"),
        "{errors}"
    );
    assert!(
        errors.contains("tar: here/x.txt: refusing to extract through the symbolic link"),
        "{errors}"
    );
    assert!(!dir.path().join("evil.txt").exists());
    assert!(!dir.path().join("evil2.txt").exists());
    assert!(!outside.exists());
    assert!(!dir.path().join("outside").exists());
    assert!(!dir.path().join("x.txt").exists());
    assert_eq!(read(&dir.path().join("dest/good.txt")), b"good");
}

#[test]
fn zip_slip_entries_are_refused_and_nothing_escapes() {
    let dir = TempDir::new().unwrap();
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for name in [
        "../evil.txt",
        "/abs-evil.txt",
        "a/../../evil2.txt",
        "C:/win-evil.txt",
        "..\\back.txt",
    ] {
        writer.start_file(name, options).unwrap();
        writer.write_all(b"evil").unwrap();
    }
    writer.add_symlink("link", "../../outside", options).unwrap();
    writer.add_symlink("ok-link", "sub/target", options).unwrap();
    writer.start_file("ok-link/x.txt", options).unwrap();
    writer.write_all(b"via link").unwrap();
    writer.start_file("good.txt", options).unwrap();
    writer.write_all(b"good").unwrap();
    let data = writer.finish().unwrap().into_inner();
    write_file(&dir.path().join("evil.zip"), &data);

    let outcome = run(dir.path(), "unzip -d dest evil.zip");
    assert_eq!(outcome.status, Status::Err(1));
    let errors = outcome.stderr.join("\n");
    for expected in [
        "unzip: ../evil.txt: '..' refused",
        "unzip: /abs-evil.txt: absolute path refused",
        "unzip: a/../../evil2.txt: '..' refused",
        "unzip: C:/win-evil.txt: absolute path refused",
        "unzip: ..\\back.txt: '..' refused",
        "unzip: link: symbolic link to '../../outside' refused",
    ] {
        assert!(errors.contains(expected), "missing {expected:?} in {errors}");
    }
    assert!(!dir.path().join("evil.txt").exists() && !dir.path().join("evil2.txt").exists());
    assert!(!dir.path().join("back.txt").exists() && !PathBuf::from("/abs-evil.txt").exists());
    assert_eq!(read(&dir.path().join("dest/good.txt")), b"good");
    if cfg!(unix) {
        assert!(
            errors.contains("unzip: ok-link/x.txt: refusing to extract through the symbolic link"),
            "{errors}"
        );
        assert!(!dir.path().join("dest/sub/target/x.txt").exists());
    }
}

#[test]
fn bad_archives_report_errors() {
    let dir = TempDir::new().unwrap();
    write_file(&dir.path().join("junk.zip"), b"not a zip");
    let outcome = run(dir.path(), "unzip junk.zip");
    assert_eq!(outcome.status, Status::Err(1));
    assert!(outcome.stderr[0].starts_with("unzip: junk.zip:"));
    let outcome = run(dir.path(), "tar -xf missing.tar");
    assert_eq!(outcome.stderr[0], "tar: missing.tar: no such file or directory");
    let outcome = run(dir.path(), "tar -xf junk.zip -C nowhere");
    assert_eq!(outcome.status, Status::Err(1));
}

#[test]
fn extraction_honors_cancellation() {
    let dir = source_tree();
    run(dir.path(), "zip -rq out.zip proj");
    let ctx = context(dir.path(), &[]);
    ctx.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(execute("unzip -d dest out.zip", &ctx).status, Status::Err(130));
    assert!(!dir.path().join("dest").exists());
}
