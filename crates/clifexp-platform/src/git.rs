use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use git2::{ErrorCode, Repository, Status, StatusOptions};

pub const DEFAULT_MAX_INDEX_ENTRIES: usize = 200_000;
pub const DEFAULT_SOFT_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GitBadge {
    Untracked,
    Staged,
    Modified,
    Conflict,
}

impl GitBadge {
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Conflict => "!",
            Self::Modified => "M",
            Self::Staged => "S",
            Self::Untracked => "U",
        }
    }

    #[must_use]
    pub fn merge(self, other: Self) -> Self {
        self.max(other)
    }
}

pub type GitStatusMap = HashMap<PathBuf, GitBadge>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitSkipReason {
    LargeRepo,
    Timeout,
}

impl GitSkipReason {
    #[must_use]
    pub const fn status_note(self) -> &'static str {
        match self {
            Self::LargeRepo => "git: skipped (large repo)",
            Self::Timeout => "git: skipped (timeout)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GitQueryOptions {
    pub max_index_entries: usize,
    pub soft_timeout: Duration,
}

impl Default for GitQueryOptions {
    fn default() -> Self {
        Self {
            max_index_entries: DEFAULT_MAX_INDEX_ENTRIES,
            soft_timeout: DEFAULT_SOFT_TIMEOUT,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitRepoStatus {
    pub root: PathBuf,
    pub alias_root: Option<PathBuf>,
    pub branch: Option<String>,
    pub dirty: bool,
    pub badges: GitStatusMap,
    pub skipped: Option<GitSkipReason>,
}

impl GitRepoStatus {
    #[must_use]
    pub fn badge_for(&self, path: &Path) -> Option<GitBadge> {
        if let Ok(rel) = path.strip_prefix(&self.root) {
            return self.badges.get(rel).copied();
        }
        if let Some(alias) = &self.alias_root
            && let Ok(rel) = path.strip_prefix(alias)
        {
            return self.badges.get(rel).copied();
        }
        None
    }

    #[must_use]
    pub fn branch_label(&self) -> Option<String> {
        self.branch
            .as_ref()
            .map(|b| if self.dirty { format!("{b}*") } else { b.clone() })
    }
}

#[derive(Debug, Default)]
pub struct GitStatusCache {
    entries: Mutex<HashMap<PathBuf, GitRepoStatus>>,
}

impl GitStatusCache {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn query(
        &self,
        cwd: &Path,
        opts: GitQueryOptions,
        force_refresh: bool,
        is_cancelled: impl Fn() -> bool,
    ) -> Result<Option<GitRepoStatus>, String> {
        if is_cancelled() {
            return Ok(None);
        }
        let repo = match Repository::discover(cwd) {
            Ok(repo) => repo,
            Err(err) if err.code() == ErrorCode::NotFound => return Ok(None),
            Err(err) => return Err(err.message().to_owned()),
        };
        let Some(workdir) = repo.workdir() else {
            return Ok(None);
        };
        let root = strip_trailing_sep(workdir);
        let alias_root = compute_alias_root(cwd, &root);

        if !force_refresh
            && let Ok(guard) = self.entries.lock()
            && let Some(cached) = guard.get(&root)
        {
            let mut status = cached.clone();
            if status.alias_root.is_none() {
                status.alias_root = alias_root;
            }
            return Ok(Some(status));
        }

        let status = compute_repo_status(&repo, root.clone(), alias_root, opts, is_cancelled)?;
        if let Ok(mut guard) = self.entries.lock() {
            guard.insert(root, status.clone());
        }
        Ok(Some(status))
    }

    pub fn invalidate(&self, root: &Path) {
        if let Ok(mut guard) = self.entries.lock() {
            guard.remove(root);
        }
    }

    pub fn invalidate_all(&self) {
        if let Ok(mut guard) = self.entries.lock() {
            guard.clear();
        }
    }
}

pub fn discover_and_status(
    cwd: &Path,
    opts: GitQueryOptions,
    is_cancelled: impl Fn() -> bool,
) -> Result<Option<GitRepoStatus>, String> {
    if is_cancelled() {
        return Ok(None);
    }
    let repo = match Repository::discover(cwd) {
        Ok(repo) => repo,
        Err(err) if err.code() == ErrorCode::NotFound => return Ok(None),
        Err(err) => return Err(err.message().to_owned()),
    };
    let Some(workdir) = repo.workdir() else {
        return Ok(None);
    };
    let root = strip_trailing_sep(workdir);
    let alias_root = compute_alias_root(cwd, &root);
    compute_repo_status(&repo, root, alias_root, opts, is_cancelled).map(Some)
}

#[must_use]
pub fn aggregate_directory_badges(file_badges: &GitStatusMap) -> GitStatusMap {
    let mut aggregated = GitStatusMap::with_capacity(file_badges.len());
    for (path, &badge) in file_badges {
        merge_badge(&mut aggregated, path.clone(), badge);
        let mut parent = path.parent();
        while let Some(dir) = parent {
            if dir.as_os_str().is_empty() {
                break;
            }
            merge_badge(&mut aggregated, dir.to_path_buf(), badge);
            parent = dir.parent();
        }
    }
    aggregated
}

fn merge_badge(map: &mut GitStatusMap, path: PathBuf, badge: GitBadge) {
    map.entry(path)
        .and_modify(|existing| *existing = existing.merge(badge))
        .or_insert(badge);
}

fn compute_repo_status(
    repo: &Repository,
    root: PathBuf,
    alias_root: Option<PathBuf>,
    opts: GitQueryOptions,
    is_cancelled: impl Fn() -> bool,
) -> Result<GitRepoStatus, String> {
    let started = Instant::now();
    let branch = read_branch_label(repo);

    if let Ok(index) = repo.index()
        && index.len() > opts.max_index_entries
    {
        return Ok(GitRepoStatus {
            root,
            alias_root,
            branch,
            dirty: false,
            badges: GitStatusMap::new(),
            skipped: Some(GitSkipReason::LargeRepo),
        });
    }

    if opts.soft_timeout.is_zero() || started.elapsed() >= opts.soft_timeout {
        return Ok(GitRepoStatus {
            root,
            alias_root,
            branch,
            dirty: false,
            badges: GitStatusMap::new(),
            skipped: Some(GitSkipReason::Timeout),
        });
    }

    let mut status_opts = StatusOptions::new();
    status_opts
        .include_untracked(true)
        .recurse_untracked_dirs(false)
        .exclude_submodules(true);

    let statuses = repo
        .statuses(Some(&mut status_opts))
        .map_err(|err| err.message().to_owned())?;

    if started.elapsed() >= opts.soft_timeout {
        return Ok(GitRepoStatus {
            root,
            alias_root,
            branch,
            dirty: false,
            badges: GitStatusMap::new(),
            skipped: Some(GitSkipReason::Timeout),
        });
    }

    let mut file_badges = GitStatusMap::new();
    for (idx, entry) in statuses.iter().enumerate() {
        if idx % 256 == 0 {
            if is_cancelled() {
                return Ok(GitRepoStatus {
                    root,
                    alias_root,
                    branch,
                    dirty: false,
                    badges: GitStatusMap::new(),
                    skipped: None,
                });
            }
            if started.elapsed() >= opts.soft_timeout {
                return Ok(GitRepoStatus {
                    root,
                    alias_root,
                    branch,
                    dirty: false,
                    badges: GitStatusMap::new(),
                    skipped: Some(GitSkipReason::Timeout),
                });
            }
        }
        let Some(badge) = map_status_to_badge(entry.status()) else {
            continue;
        };
        let Ok(raw_path) = entry.path() else {
            continue;
        };
        let rel = normalize_git_rel_path(raw_path);
        if !rel.as_os_str().is_empty() {
            merge_badge(&mut file_badges, rel, badge);
        }
    }

    let dirty = !file_badges.is_empty();
    let badges = aggregate_directory_badges(&file_badges);

    Ok(GitRepoStatus {
        root,
        alias_root,
        branch,
        dirty,
        badges,
        skipped: None,
    })
}

fn map_status_to_badge(status: Status) -> Option<GitBadge> {
    if status.contains(Status::CONFLICTED) {
        return Some(GitBadge::Conflict);
    }
    let wt_modified = Status::WT_MODIFIED | Status::WT_DELETED | Status::WT_TYPECHANGE | Status::WT_RENAMED;
    if status.intersects(wt_modified) {
        return Some(GitBadge::Modified);
    }
    let index_changed = Status::INDEX_NEW
        | Status::INDEX_MODIFIED
        | Status::INDEX_DELETED
        | Status::INDEX_RENAMED
        | Status::INDEX_TYPECHANGE;
    if status.intersects(index_changed) {
        return Some(GitBadge::Staged);
    }
    if status.contains(Status::WT_NEW) {
        return Some(GitBadge::Untracked);
    }
    None
}

fn read_branch_label(repo: &Repository) -> Option<String> {
    match repo.head() {
        Ok(head) => {
            if repo.head_detached().unwrap_or(false) {
                return head
                    .target()
                    .or_else(|| head.peel_to_commit().ok().map(|c| c.id()))
                    .map(|oid| format!("@{oid:.7}"));
            }
            if let Ok(name) = head.shorthand()
                && !name.is_empty()
            {
                return Some(name.to_owned());
            }
            head.target().map(|oid| format!("@{oid:.7}"))
        }
        Err(err) if err.code() == ErrorCode::UnbornBranch => {
            if let Ok(head_ref) = repo.find_reference("HEAD")
                && let Ok(Some(target)) = head_ref.symbolic_target()
            {
                let name = target.strip_prefix("refs/heads/").unwrap_or(target);
                return Some(name.to_owned());
            }
            Some("HEAD".to_owned())
        }
        Err(_) => None,
    }
}

fn normalize_git_rel_path(raw: &str) -> PathBuf {
    let mut rel = PathBuf::new();
    for segment in raw.split('/').filter(|s| !s.is_empty()) {
        rel.push(segment);
    }
    rel
}

fn strip_trailing_sep(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        out.push(comp);
    }
    out
}

fn compute_alias_root(cwd: &Path, root: &Path) -> Option<PathBuf> {
    if cwd.strip_prefix(root).is_ok() {
        return None;
    }
    let canon_cwd = std::fs::canonicalize(cwd).ok()?;
    let canon_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let rel = canon_cwd.strip_prefix(&canon_root).ok()?;
    let depth = rel.components().count();
    let mut alias = cwd.to_path_buf();
    for _ in 0..depth {
        alias = alias.parent()?.to_path_buf();
    }
    (alias != root).then_some(alias)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use git2::{IndexEntry, IndexTime, Signature};
    use tempfile::TempDir;

    use super::*;

    fn init_fixture_repo() -> (TempDir, Repository) {
        let dir = TempDir::new().expect("tempdir");
        let repo = Repository::init(dir.path()).expect("init repo");
        let mut cfg = repo.config().expect("config");
        cfg.set_str("user.name", "Test User").expect("user.name");
        cfg.set_str("user.email", "test@example.com").expect("user.email");
        (dir, repo)
    }

    fn commit_all(repo: &Repository, message: &str) -> git2::Oid {
        let mut index = repo.index().expect("index");
        index
            .add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None)
            .expect("add_all");
        index.write().expect("write index");
        let tree_id = index.write_tree().expect("write tree");
        let tree = repo.find_tree(tree_id).expect("find tree");
        let sig = Signature::now("Test User", "test@example.com").expect("sig");
        let parents: Vec<git2::Commit<'_>> = repo
            .head()
            .ok()
            .and_then(|h| h.peel_to_commit().ok())
            .into_iter()
            .collect();
        let parent_refs: Vec<&git2::Commit<'_>> = parents.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parent_refs)
            .expect("commit")
    }

    #[test]
    fn fixture_repo_badges_and_directory_aggregation() {
        let (dir, repo) = init_fixture_repo();
        let root = dir.path();

        fs::create_dir_all(root.join("src/nested")).unwrap();
        fs::create_dir_all(root.join("docs")).unwrap();
        fs::create_dir_all(root.join("conflict_dir")).unwrap();
        fs::create_dir_all(root.join("untracked_dir")).unwrap();

        fs::write(root.join("clean.txt"), "clean\n").unwrap();
        fs::write(root.join("src/modified.rs"), "fn a() {}\n").unwrap();
        fs::write(root.join("src/nested/staged.rs"), "fn b() {}\n").unwrap();
        fs::write(root.join("src/both.rs"), "fn c() {}\n").unwrap();
        fs::write(root.join("docs/guide.md"), "# Guide\n").unwrap();
        fs::write(root.join("conflict_dir/item.txt"), "base\n").unwrap();

        let _ = commit_all(&repo, "initial");

        fs::write(root.join("src/modified.rs"), "fn a() { 1 }\n").unwrap();

        fs::write(root.join("src/nested/staged.rs"), "fn b() { 2 }\n").unwrap();
        {
            let mut idx = repo.index().unwrap();
            idx.add_path(Path::new("src/nested/staged.rs")).unwrap();
            idx.write().unwrap();
        }

        fs::write(root.join("src/both.rs"), "fn c() { 3 }\n").unwrap();
        {
            let mut idx = repo.index().unwrap();
            idx.add_path(Path::new("src/both.rs")).unwrap();
            idx.write().unwrap();
        }
        fs::write(root.join("src/both.rs"), "fn c() { 4 }\n").unwrap();

        fs::write(root.join("untracked_dir/new.txt"), "hi\n").unwrap();

        let blob_id = repo.blob(b"conflict\n").unwrap();
        let make_stage = |stage: u16| IndexEntry {
            ctime: IndexTime::new(0, 0),
            mtime: IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o100644,
            uid: 0,
            gid: 0,
            file_size: 9,
            id: blob_id,
            flags: stage << 12,
            flags_extended: 0,
            path: b"conflict_dir/item.txt".to_vec(),
        };
        {
            let mut idx = repo.index().unwrap();
            idx.add(&make_stage(1)).unwrap();
            idx.add(&make_stage(2)).unwrap();
            idx.add(&make_stage(3)).unwrap();
            idx.write().unwrap();
        }

        let status = discover_and_status(root, GitQueryOptions::default(), || false)
            .expect("status ok")
            .expect("in repo");

        assert!(status.dirty);
        assert!(status.branch.is_some());
        assert!(status.branch_label().unwrap().ends_with('*'));
        assert_eq!(status.skipped, None);

        assert_eq!(status.badge_for(&root.join("clean.txt")), None);
        assert_eq!(status.badge_for(&root.join("docs")), None);
        assert_eq!(
            status.badge_for(&root.join("src/modified.rs")),
            Some(GitBadge::Modified)
        );
        assert_eq!(
            status.badge_for(&root.join("src/nested/staged.rs")),
            Some(GitBadge::Staged)
        );
        assert_eq!(status.badge_for(&root.join("src/nested")), Some(GitBadge::Staged));
        assert_eq!(
            status.badge_for(&root.join("src/both.rs")),
            Some(GitBadge::Modified)
        );
        assert_eq!(status.badge_for(&root.join("src")), Some(GitBadge::Modified));
        assert_eq!(
            status.badge_for(&root.join("untracked_dir")),
            Some(GitBadge::Untracked)
        );
        assert_eq!(
            status.badge_for(&root.join("conflict_dir/item.txt")),
            Some(GitBadge::Conflict)
        );
        assert_eq!(
            status.badge_for(&root.join("conflict_dir")),
            Some(GitBadge::Conflict)
        );
    }

    #[test]
    fn detached_head_shows_short_sha7() {
        let (dir, repo) = init_fixture_repo();
        fs::write(dir.path().join("a.txt"), "hello\n").unwrap();
        let oid = commit_all(&repo, "init");
        repo.set_head_detached(oid).expect("detach");

        let status = discover_and_status(dir.path(), GitQueryOptions::default(), || false)
            .expect("ok")
            .expect("in repo");

        let expected = format!("@{}", &oid.to_string()[..7]);
        assert_eq!(status.branch.as_deref(), Some(expected.as_str()));
        assert!(!status.dirty);
        assert_eq!(status.branch_label().as_deref(), Some(expected.as_str()));
    }

    #[test]
    fn non_repo_dir_returns_none() {
        let dir = TempDir::new().expect("tempdir");
        let status = discover_and_status(dir.path(), GitQueryOptions::default(), || false).expect("ok");
        assert!(status.is_none());
    }

    #[test]
    fn large_repo_guard_skips_badges_when_over_threshold() {
        let (dir, repo) = init_fixture_repo();
        for i in 0..5 {
            fs::write(dir.path().join(format!("f{i}.txt")), format!("{i}\n")).unwrap();
        }
        let _ = commit_all(&repo, "five files");
        fs::write(dir.path().join("f0.txt"), "changed\n").unwrap();

        let opts = GitQueryOptions {
            max_index_entries: 2,
            soft_timeout: DEFAULT_SOFT_TIMEOUT,
        };
        let status = discover_and_status(dir.path(), opts, || false)
            .expect("ok")
            .expect("in repo");

        assert_eq!(status.skipped, Some(GitSkipReason::LargeRepo));
        assert!(status.badges.is_empty());
        assert!(!status.dirty);
        assert_eq!(status.skipped.unwrap().status_note(), "git: skipped (large repo)");
    }

    #[test]
    fn cache_reuses_until_force_refresh() {
        let (dir, repo) = init_fixture_repo();
        fs::write(dir.path().join("a.txt"), "one\n").unwrap();
        let _ = commit_all(&repo, "init");

        let cache = GitStatusCache::new();
        let first = cache
            .query(dir.path(), GitQueryOptions::default(), false, || false)
            .unwrap()
            .unwrap();
        assert!(!first.dirty);

        fs::write(dir.path().join("a.txt"), "two\n").unwrap();

        let cached = cache
            .query(dir.path(), GitQueryOptions::default(), false, || false)
            .unwrap()
            .unwrap();
        assert!(!cached.dirty);

        let refreshed = cache
            .query(dir.path(), GitQueryOptions::default(), true, || false)
            .unwrap()
            .unwrap();
        assert!(refreshed.dirty);
        assert_eq!(
            refreshed.badge_for(&dir.path().join("a.txt")),
            Some(GitBadge::Modified)
        );
    }

    #[test]
    fn directory_aggregation_respects_priority_order() {
        let mut map = GitStatusMap::new();
        map.insert(PathBuf::from("a/u.txt"), GitBadge::Untracked);
        map.insert(PathBuf::from("a/s.txt"), GitBadge::Staged);
        map.insert(PathBuf::from("a/sub/m.txt"), GitBadge::Modified);
        map.insert(PathBuf::from("b/u.txt"), GitBadge::Untracked);
        map.insert(PathBuf::from("b/c.txt"), GitBadge::Conflict);

        let agg = aggregate_directory_badges(&map);
        assert_eq!(agg.get(Path::new("a")), Some(&GitBadge::Modified));
        assert_eq!(agg.get(Path::new("a/sub")), Some(&GitBadge::Modified));
        assert_eq!(agg.get(Path::new("b")), Some(&GitBadge::Conflict));
    }
}
