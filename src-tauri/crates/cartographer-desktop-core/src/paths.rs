use crate::error::{CoreError, CoreResult};
use std::path::{Path, PathBuf};

/// Expand a leading `~` using the current user's home directory.
pub fn expand_user(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed == "~" {
        return home_dir().unwrap_or_else(|| "~".to_string());
    }
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        if let Some(home) = home_dir() {
            return format!("{home}/{rest}");
        }
    }
    trimmed.to_string()
}

fn home_dir() -> Option<String> {
    std::env::var("HOME")
        .ok()
        .or_else(|| std::env::var("USERPROFILE").ok())
        .filter(|value| !value.is_empty())
}

/// Validate and canonicalize a repository root path.
///
/// Mirrors `backend/app/indexing/scanner.py::validate_repo_path`: the path must
/// exist and be a directory. `dunce` avoids Windows `\\?\` prefixes.
pub fn canonicalize_repo_path(input: &str) -> CoreResult<PathBuf> {
    if input.trim().is_empty() {
        return Err(CoreError::InvalidInput(
            "Repository path must be an existing directory.".to_string(),
        ));
    }
    let expanded = expand_user(input);
    let raw = Path::new(&expanded);
    if !raw.exists() || !raw.is_dir() {
        return Err(CoreError::InvalidInput(
            "Repository path must be an existing directory.".to_string(),
        ));
    }
    let canonical = dunce::canonicalize(raw).map_err(|_| {
        CoreError::InvalidInput("Repository path must be an existing directory.".to_string())
    })?;
    Ok(canonical)
}

pub fn canonicalize_existing_dir(path: &Path) -> CoreResult<PathBuf> {
    canonicalize_repo_path(&path.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_missing_and_file_paths() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.py");
        std::fs::write(&file, "x = 1\n").unwrap();

        assert!(canonicalize_repo_path("").is_err());
        assert!(canonicalize_repo_path(&dir.path().join("missing").to_string_lossy()).is_err());
        assert!(canonicalize_repo_path(&file.to_string_lossy()).is_err());
    }

    #[test]
    fn canonicalizes_existing_directory() {
        let dir = tempfile::tempdir().unwrap();
        let resolved = canonicalize_repo_path(&dir.path().to_string_lossy()).unwrap();
        assert!(resolved.is_absolute());
        assert!(resolved.is_dir());
    }
}
