use chrono::{DateTime, FixedOffset};
use git2::{DiffOptions, Repository, Sort};
use rustc_hash::FxHashMap;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct ChurnEntry {
    pub count: i64,
    pub last_modified: String,
}

fn format_git_time(time: git2::Time) -> String {
    let secs = time.seconds();
    let offset_secs = time.offset_minutes() * 60;
    let offset = FixedOffset::east_opt(offset_secs)
        .unwrap_or_else(|| FixedOffset::east_opt(0).unwrap());
    DateTime::from_timestamp(secs, 0)
        .map(|dt| dt.with_timezone(&offset).to_rfc3339())
        .unwrap_or_default()
}

fn root_subpath_prefix(repo: &Repository, root: &Path) -> Option<String> {
    let workdir = repo.workdir()?;
    let workdir_canon = fs::canonicalize(workdir).ok()?;
    let root_canon = fs::canonicalize(root).ok()?;
    let rel = root_canon.strip_prefix(&workdir_canon).ok()?;
    if rel.as_os_str().is_empty() {
        return None;
    }
    let prefix = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    Some(format!("{prefix}/"))
}

pub fn file_churn(root: &Path) -> FxHashMap<String, ChurnEntry> {
    let mut churn: FxHashMap<String, (ChurnEntry, i64)> = FxHashMap::default();
    let Ok(repo) = Repository::discover(root) else {
        return FxHashMap::default();
    };
    let subpath_prefix = root_subpath_prefix(&repo, root);

    let Ok(mut revwalk) = repo.revwalk() else {
        return FxHashMap::default();
    };
    if revwalk.push_head().is_err() {
        return FxHashMap::default();
    }
    let _ = revwalk.set_sorting(Sort::TIME);

    let mut diff_opts = DiffOptions::new();
    diff_opts.include_unmodified(false);

    for oid_res in revwalk.take(500) {
        let Ok(oid) = oid_res else {
            continue;
        };
        let Ok(commit) = repo.find_commit(oid) else {
            continue;
        };
        let commit_time = commit.time();
        let commit_secs = commit_time.seconds();
        let timestamp = format_git_time(commit_time);
        let Ok(tree) = commit.tree() else {
            continue;
        };
        let parent_tree = commit.parent(0).ok().and_then(|p| p.tree().ok());
        let Ok(diff) = repo.diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), Some(&mut diff_opts)) else {
            continue;
        };

        for delta in diff.deltas() {
            let path_opt = delta.new_file().path().or_else(|| delta.old_file().path());
            let Some(path) = path_opt else {
                continue;
            };
            let raw_key = path.to_string_lossy().replace('\\', "/");
            let key = match &subpath_prefix {
                Some(prefix) => match raw_key.strip_prefix(prefix) {
                    Some(rel) => rel.to_string(),
                    None => continue,
                },
                None => raw_key,
            };
            let entry = churn.entry(key).or_insert_with(|| {
                (
                    ChurnEntry {
                        count: 0,
                        last_modified: timestamp.clone(),
                    },
                    commit_secs,
                )
            });
            entry.0.count += 1;
            if commit_secs > entry.1 {
                entry.1 = commit_secs;
                entry.0.last_modified = timestamp.clone();
            }
        }
    }

    churn.into_iter().map(|(k, (entry, _))| (k, entry)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use git2::Signature;
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn non_git_directory_returns_empty_churn() {
        let dir = std::env::temp_dir().join(format!("cartographer_nogit_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(file_churn(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn counts_commits_and_tracks_last_modified() {
        let dir: PathBuf =
            std::env::temp_dir().join(format!("cartographer_git_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let repo = Repository::init(&dir).unwrap();
        let sig = Signature::now("Test", "test@example.com").unwrap();

        fs::write(dir.join("a.py"), "x = 1\n").unwrap();
        let mut idx = repo.index().unwrap();
        idx.add_path(Path::new("a.py")).unwrap();
        idx.write().unwrap();
        let tree_id = idx.write_tree().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        let c1 = repo
            .commit(Some("HEAD"), &sig, &sig, "init", &tree, &[])
            .unwrap();

        fs::write(dir.join("a.py"), "x = 2\n").unwrap();
        fs::write(dir.join("b.ts"), "export const b = 1;\n").unwrap();
        let mut idx2 = repo.index().unwrap();
        idx2.add_path(Path::new("a.py")).unwrap();
        idx2.add_path(Path::new("b.ts")).unwrap();
        idx2.write().unwrap();
        let tree_id2 = idx2.write_tree().unwrap();
        let tree2 = repo.find_tree(tree_id2).unwrap();
        let p1 = repo.find_commit(c1).unwrap();
        repo.commit(Some("HEAD"), &sig, &sig, "second", &tree2, &[&p1])
            .unwrap();

        let churn = file_churn(&dir);
        assert_eq!(churn.get("a.py").map(|e| e.count), Some(2));
        assert_eq!(churn.get("b.ts").map(|e| e.count), Some(1));
        assert!(!churn["a.py"].last_modified.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn subdirectory_scan_strips_prefix_and_compares_timestamps_numerically() {
        let dir: PathBuf =
            std::env::temp_dir().join(format!("cartographer_git_sub_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let repo = Repository::init(&dir).unwrap();
        let pkg = dir.join("packages/web");
        fs::create_dir_all(&pkg).unwrap();
        fs::write(dir.join("other.py"), "x = 0\n").unwrap();
        fs::write(pkg.join("app.ts"), "export const a = 1;\n").unwrap();

        // Older commit in +00:00 (2026-01-01T12:00:00+00:00 -> 1767268800)
        let sig_old = Signature::new("Test", "test@example.com", &git2::Time::new(1_767_268_800, 0)).unwrap();
        let mut idx = repo.index().unwrap();
        idx.add_path(Path::new("other.py")).unwrap();
        idx.add_path(Path::new("packages/web/app.ts")).unwrap();
        idx.write().unwrap();
        let tree_id = idx.write_tree().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        let c1 = repo
            .commit(Some("HEAD"), &sig_old, &sig_old, "older", &tree, &[])
            .unwrap();

        // Newer commit in -05:00 (2026-01-01T11:30:00-05:00 == 16:30Z -> 1767285000)
        // Lexicographically smaller than "2026-01-01T12:00:00+00:00", but numerically newer.
        let sig_new =
            Signature::new("Test", "test@example.com", &git2::Time::new(1_767_285_000, -300)).unwrap();
        fs::write(pkg.join("app.ts"), "export const a = 2;\n").unwrap();
        let mut idx2 = repo.index().unwrap();
        idx2.add_path(Path::new("packages/web/app.ts")).unwrap();
        idx2.write().unwrap();
        let tree_id2 = idx2.write_tree().unwrap();
        let tree2 = repo.find_tree(tree_id2).unwrap();
        let p1 = repo.find_commit(c1).unwrap();
        repo.commit(Some("HEAD"), &sig_new, &sig_new, "newer", &tree2, &[&p1])
            .unwrap();

        let churn = file_churn(&pkg);
        assert_eq!(churn.get("app.ts").map(|e| e.count), Some(2));
        assert!(!churn.contains_key("other.py"));
        assert!(!churn.contains_key("packages/web/app.ts"));
        assert!(churn["app.ts"].last_modified.ends_with("-05:00"));
        let _ = fs::remove_dir_all(&dir);
    }
}
