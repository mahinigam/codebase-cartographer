pub const SCHEMA_VERSION: i64 = 1;

pub const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS repositories (
  root_path  TEXT PRIMARY KEY,
  name       TEXT NOT NULL,
  indexed_at TEXT NOT NULL,
  metadata   TEXT
);

CREATE TABLE IF NOT EXISTS files (
  repo_path  TEXT NOT NULL REFERENCES repositories(root_path) ON DELETE CASCADE,
  path       TEXT NOT NULL,
  language   TEXT NOT NULL,
  loc        INTEGER NOT NULL DEFAULT 0,
  size_bytes INTEGER NOT NULL DEFAULT 0,
  mtime_ns   INTEGER NOT NULL DEFAULT 0,
  content_hash TEXT NOT NULL DEFAULT '',
  churn_count INTEGER NOT NULL DEFAULT 0,
  last_modified TEXT,
  complexity INTEGER NOT NULL DEFAULT 0,
  load_bearing_score REAL NOT NULL DEFAULT 0,

  architectural_role TEXT,
  architectural_role_confidence REAL NOT NULL DEFAULT 0,
  is_test_file INTEGER NOT NULL DEFAULT 0,
  is_test_probability REAL NOT NULL DEFAULT 0,
  test_category TEXT,
  framework TEXT,
  framework_confidence REAL NOT NULL DEFAULT 0,
  architecture_layer TEXT,
  semantic_risk_score REAL,
  risk_category TEXT,
  is_dead_code INTEGER NOT NULL DEFAULT 0,
  is_dead_code_probability REAL NOT NULL DEFAULT 0,
  dead_code_category TEXT,
  needs_summary INTEGER NOT NULL DEFAULT 1,
  summary_priority REAL NOT NULL DEFAULT 5.0,

  summary TEXT,
  summary_model TEXT,
  summary_provider TEXT,
  summary_updated_at TEXT,
  embedding BLOB,
  embedding_dim INTEGER,

  PRIMARY KEY (repo_path, path)
);

CREATE INDEX IF NOT EXISTS idx_files_score ON files(repo_path, load_bearing_score DESC);
CREATE INDEX IF NOT EXISTS idx_files_role ON files(repo_path, architectural_role);
CREATE INDEX IF NOT EXISTS idx_files_hash ON files(repo_path, content_hash);

CREATE TABLE IF NOT EXISTS symbols (
  repo_path TEXT NOT NULL,
  file_path TEXT NOT NULL,
  id        TEXT NOT NULL,
  name      TEXT NOT NULL,
  kind      TEXT NOT NULL,
  signature TEXT,
  start_line INTEGER NOT NULL DEFAULT 0,
  end_line   INTEGER NOT NULL DEFAULT 0,
  complexity INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (repo_path, id),
  FOREIGN KEY (repo_path, file_path)
    REFERENCES files(repo_path, path) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_symbols_file ON symbols(repo_path, file_path);
CREATE INDEX IF NOT EXISTS idx_symbols_name ON symbols(repo_path, name);

CREATE TABLE IF NOT EXISTS imports (
  repo_path   TEXT NOT NULL,
  source_path TEXT NOT NULL,
  target_path TEXT NOT NULL,
  target      TEXT NOT NULL,
  line_number INTEGER,
  PRIMARY KEY (repo_path, source_path, target_path),
  FOREIGN KEY (repo_path, source_path)
    REFERENCES files(repo_path, path) ON DELETE CASCADE,
  FOREIGN KEY (repo_path, target_path)
    REFERENCES files(repo_path, path) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_imports_target ON imports(repo_path, target_path, source_path);
CREATE INDEX IF NOT EXISTS idx_imports_source ON imports(repo_path, source_path);

CREATE TABLE IF NOT EXISTS external_deps (
  repo_path TEXT NOT NULL,
  file_path TEXT NOT NULL,
  package_name TEXT NOT NULL,
  PRIMARY KEY (repo_path, file_path, package_name),
  FOREIGN KEY (repo_path, file_path)
    REFERENCES files(repo_path, path) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_extdeps_pkg ON external_deps(repo_path, package_name);
"#;
