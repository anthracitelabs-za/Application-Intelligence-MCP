//! Project lifecycle and workspace confinement (§9, §15).
//!
//! Every filesystem path that a tool accepts is resolved through
//! [`Workspace::confine`], which canonicalises the path (following symlinks) and
//! proves it stays inside the configured workspace root. There is exactly one
//! implementation of that check so no tool can accidentally bypass it.

use std::path::{Component, Path, PathBuf};

use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::store::{ProjectPaths, Store};

/// A bounded, local workspace that owns all investigation data.
#[derive(Debug, Clone)]
pub struct Workspace {
    root: PathBuf,
}

impl Workspace {
    /// Opens or creates a workspace root.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        std::fs::create_dir_all(&root)?;
        let canonical = root.canonicalize()?;
        Ok(Self { root: canonical })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Resolves `candidate` inside the workspace.
    ///
    /// * Relative paths are taken relative to the workspace root.
    /// * `..` components and absolute paths outside the root are rejected.
    /// * Symlinks are resolved before the prefix check, so a link cannot escape.
    pub fn confine(&self, candidate: impl AsRef<Path>) -> Result<PathBuf> {
        let candidate = candidate.as_ref();
        if candidate.as_os_str().is_empty() || candidate.to_string_lossy().contains('\0') {
            return Err(Error::new(
                crate::error::ErrorCode::WorkspaceViolation,
                "path must not be empty or contain NUL bytes",
            ));
        }
        let joined = if candidate.is_absolute() {
            candidate.to_path_buf()
        } else {
            self.root.join(candidate)
        };
        // REV-005: lexical check relative to the workspace root so `a/../b` inside the
        // workspace is allowed, while any traversal that dips above `self.root` is rejected
        // immediately before touching the filesystem.
        let relative_for_check = if candidate.is_absolute() {
            candidate.strip_prefix(&self.root).map_err(|_| {
                Error::new(
                    crate::error::ErrorCode::WorkspaceViolation,
                    format!("path '{}' escapes the workspace", candidate.display()),
                )
            })?
        } else {
            candidate
        };
        let mut depth = 0i32;
        for component in relative_for_check.components() {
            match component {
                Component::ParentDir => {
                    depth -= 1;
                    if depth < 0 {
                        return Err(Error::new(
                            crate::error::ErrorCode::WorkspaceViolation,
                            format!("path '{}' escapes the workspace", candidate.display()),
                        ));
                    }
                }
                Component::Normal(_) => depth += 1,
                Component::CurDir => {}
                Component::RootDir | Component::Prefix(_) => {}
            }
        }
        // Resolve symlinks for the deepest existing ancestor, then re-append the
        // remainder, which is the standard way to canonicalise a path that may
        // not exist yet.
        let resolved = canonicalize_allow_missing(&joined)?;
        if !resolved.starts_with(&self.root) {
            return Err(Error::new(
                crate::error::ErrorCode::WorkspaceViolation,
                format!(
                    "path '{}' resolves outside the workspace root {}",
                    candidate.display(),
                    self.root.display()
                ),
            ));
        }
        Ok(resolved)
    }

    /// Confines a project slug and returns its directory (not yet created).
    pub fn project_dir(&self, slug: &str) -> Result<PathBuf> {
        let slug = slug.trim();
        let valid = !slug.is_empty()
            && slug.len() <= 64
            && slug
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            && !slug.starts_with('-')
            && !slug.ends_with('-');
        if !valid {
            return Err(Error::invalid(format!(
                "invalid project slug '{slug}': use 1-64 lowercase letters, digits and single hyphens"
            )));
        }
        let dir = self.root.join("projects").join(slug);
        let resolved = canonicalize_allow_missing(&dir)?;
        if !resolved.starts_with(&self.root) {
            return Err(Error::new(
                crate::error::ErrorCode::WorkspaceViolation,
                "project directory escapes the workspace",
            ));
        }
        Ok(dir)
    }

    pub fn projects(&self) -> Result<Vec<ProjectInfo>> {
        let projects_dir = self.root.join("projects");
        if !projects_dir.exists() {
            return Ok(Vec::new());
        }
        let mut projects = Vec::new();
        for entry in std::fs::read_dir(&projects_dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            if !entry.path().join("project.json").exists()
                && !entry.path().join("intelligence.sqlite").exists()
            {
                continue;
            }
            let slug = entry
                .file_name()
                .into_string()
                .map_err(|_| Error::integrity("non-UTF-8 project directory"))?;
            projects.push(Project::open(self, &slug)?.info);
        }
        projects.sort_by(|a, b| a.slug.cmp(&b.slug));
        Ok(projects)
    }
}

fn canonicalize_allow_missing(path: &Path) -> Result<PathBuf> {
    let mut existing = path.to_path_buf();
    let mut suffix: Vec<std::ffi::OsString> = Vec::new();
    loop {
        match existing.canonicalize() {
            Ok(mut resolved) => {
                for part in suffix.iter().rev() {
                    resolved.push(part);
                }
                return Ok(resolved);
            }
            Err(_) => {
                let Some(name) = existing.file_name().map(|n| n.to_os_string()) else {
                    return Err(Error::new(
                        crate::error::ErrorCode::WorkspaceViolation,
                        format!("cannot resolve path {}", path.display()),
                    ));
                };
                suffix.push(name);
                if !existing.pop() {
                    return Err(Error::new(
                        crate::error::ErrorCode::WorkspaceViolation,
                        format!("cannot resolve path {}", path.display()),
                    ));
                }
            }
        }
    }
}

/// Canonical description in SQLite; `project.json` is its recoverable projection (§9).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectInfo {
    pub slug: String,
    pub name: String,
    pub reference_application: String,
    #[serde(default)]
    pub platforms: Vec<String>,
    #[serde(default)]
    pub reference_build: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// Short statement of what the user authorized investigating.
    #[serde(default)]
    pub authorization: Option<String>,
}

const INFO_KEY: &str = "project_info.canonical";

fn read_project_json(dir: &Path) -> Result<ProjectInfo> {
    let contents = std::fs::read_to_string(dir.join("project.json"))?;
    Ok(serde_json::from_str(&contents)?)
}

fn canonical_info(conn: &rusqlite::Connection, slug: &str) -> Result<Option<ProjectInfo>> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM project_meta WHERE project = ?1 AND key = ?2",
            params![slug, INFO_KEY],
            |row| row.get(0),
        )
        .optional()?;
    raw.map(|raw| serde_json::from_str(&raw).map_err(Error::from))
        .transpose()
}

fn reference_in(conn: &rusqlite::Connection, slug: &str) -> Result<Option<String>> {
    let value: Option<String> = conn
        .query_row(
            "SELECT value FROM project_meta WHERE project = ?1 AND key = 'reference_build'",
            params![slug],
            |row| row.get(0),
        )
        .optional()?;
    Ok(value.filter(|value| !value.is_empty()))
}

fn verify_info(conn: &rusqlite::Connection, slug: &str, info: &ProjectInfo) -> Result<()> {
    if info.slug != slug || reference_in(conn, slug)? != info.reference_build {
        return Err(Error::integrity(
            "canonical project identity or reference build is inconsistent",
        ));
    }
    Ok(())
}

fn write_info(conn: &rusqlite::Connection, info: &ProjectInfo) -> Result<()> {
    Store::write_meta_in(conn, &info.slug, INFO_KEY, &serde_json::to_string(info)?)
}

fn normalize_build(info: &mut ProjectInfo) -> Result<()> {
    if let Some(build) = &mut info.reference_build {
        *build = build.trim().to_owned();
        if build.is_empty() {
            return Err(Error::invalid("reference_build must not be empty"));
        }
    }
    Ok(())
}

/// A project with its database open.
pub struct Project {
    pub info: ProjectInfo,
    pub store: Store,
}

impl Project {
    /// Creates a project without overwriting any existing database or description.
    pub fn create(workspace: &Workspace, mut info: ProjectInfo) -> Result<Self> {
        info.slug = info.slug.trim().to_owned();
        normalize_build(&mut info)?;
        let dir = workspace.project_dir(&info.slug)?;
        if dir.join("project.json").exists() || dir.join("intelligence.sqlite").exists() {
            return Err(Error::conflict(format!(
                "project '{}' already exists; use project action=open",
                info.slug
            )));
        }
        std::fs::create_dir_all(&dir)?;
        let timestamp = crate::store::now_public();
        info.created_at = timestamp.clone();
        info.updated_at = timestamp;
        let store = Store::open(&info.slug, ProjectPaths::new(dir))?;
        {
            let tx = Transaction::new_unchecked(&store.conn, TransactionBehavior::Immediate)?;
            if canonical_info(&tx, &info.slug)?.is_some() {
                return Err(Error::conflict("project already initialized"));
            }
            if let Some(build) = &info.reference_build {
                Store::transition_reference_in(&tx, &info.slug, build)?;
            }
            write_info(&tx, &info)?;
            tx.commit()?;
        }
        // The owner creates the approval authority separately. No key is created here.
        let project = Self { info, store };
        project.publish_projection_after_commit()?;
        Ok(project)
    }

    /// Reopens from the database, repairing a missing or outdated projection.
    /// An existing legacy database is upgraded once from its JSON description,
    /// preferring SQLite's already-committed reference build when they disagree.
    pub fn open(workspace: &Workspace, slug: &str) -> Result<Self> {
        let slug = slug.trim();
        let dir = workspace.project_dir(slug)?;
        if !dir.join("intelligence.sqlite").is_file() {
            if dir.join("project.json").exists() {
                return Err(Error::integrity(
                    "project database is missing; refusing to recreate it",
                ));
            }
            return Err(Error::not_found(format!(
                "project '{slug}' does not exist in this workspace"
            )));
        }
        let store = Store::open(slug, ProjectPaths::new(dir))?;
        let tx = Transaction::new_unchecked(&store.conn, TransactionBehavior::Immediate)?;
        let info = if let Some(info) = canonical_info(&tx, slug)? {
            info
        } else {
            let mut info = read_project_json(&store.paths.root)?;
            if info.slug != slug {
                return Err(Error::integrity(
                    "legacy project slug does not match directory",
                ));
            }
            let database_build = reference_in(&tx, slug)?;
            if let Some(build) = database_build {
                if info.reference_build.as_deref().map(str::trim) != Some(build.as_str()) {
                    // The old writer could commit SQLite before replacing JSON.
                    // Do not resurrect unbound or old-build findings from that gap.
                    tx.execute(
                        "UPDATE records SET revalidate = 1 WHERE project = ?1
                         AND revalidate = 0 AND kind <> 'result'
                         AND COALESCE(observed_build, '') <> ?2",
                        params![slug, build],
                    )?;
                    tx.execute(
                        "UPDATE verdicts SET stale = 1 WHERE project = ?1 AND stale = 0
                         AND COALESCE(reference_build, '') <> ?2",
                        params![slug, build],
                    )?;
                    info.reference_build = Some(build);
                    info.updated_at = crate::store::now_public();
                } else {
                    info.reference_build = Some(build);
                }
            } else if let Some(build) = info.reference_build.as_deref().map(str::trim) {
                if build.is_empty() {
                    info.reference_build = None;
                } else {
                    Store::transition_reference_in(&tx, slug, build)?;
                    info.reference_build = Some(build.to_owned());
                }
            }
            write_info(&tx, &info)?;
            info
        };
        verify_info(&tx, slug, &info)?;
        tx.commit()?;
        let project = Self { info, store };
        project.reconcile_projection()?;
        Ok(project)
    }

    /// Persist all project changes, including reference invalidation and custom
    /// fields, as one SQLite transaction. JSON is published only after commit.
    pub(crate) fn update_info(
        &mut self,
        mut updated: ProjectInfo,
        fields: Option<&serde_json::Value>,
    ) -> Result<(usize, usize)> {
        normalize_build(&mut updated)?;
        if updated.slug != self.info.slug {
            return Err(Error::invalid("project slug cannot be changed"));
        }
        let tx = Transaction::new_unchecked(&self.store.conn, TransactionBehavior::Immediate)?;
        self.check_loaded_info(&tx)?;
        let changed = match updated.reference_build.as_deref() {
            Some(build) => Store::transition_reference_in(&tx, &updated.slug, build)?,
            None if self.info.reference_build.is_none() => (0, 0),
            None => return Err(Error::invalid("reference_build cannot be cleared")),
        };
        if let Some(object) = fields.and_then(serde_json::Value::as_object) {
            for (key, value) in object {
                if let Some(text) = value.as_str() {
                    Store::write_meta_in(&tx, &updated.slug, &format!("project.{key}"), text)?;
                }
            }
        }
        updated.updated_at = crate::store::now_public();
        verify_info(&tx, &updated.slug, &updated)?;
        write_info(&tx, &updated)?;
        tx.commit()?;
        self.info = updated;
        self.publish_projection_after_commit()?;
        Ok(changed)
    }

    fn check_loaded_info(&self, conn: &rusqlite::Connection) -> Result<()> {
        let current = canonical_info(conn, &self.store.project)?
            .ok_or_else(|| Error::integrity("canonical project metadata missing"))?;
        verify_info(conn, &self.store.project, &current)?;
        if serde_json::to_vec(&current)? != serde_json::to_vec(&self.info)? {
            return Err(Error::conflict(
                "project metadata changed during the operation",
            ));
        }
        Ok(())
    }

    /// Hold the database write lock while publishing the current projection, so
    /// another process cannot commit newer metadata between check and rename.
    fn reconcile_projection(&self) -> Result<()> {
        let tx = Transaction::new_unchecked(&self.store.conn, TransactionBehavior::Immediate)?;
        self.check_loaded_info(&tx)?;
        let path = self.store.paths.project_json();
        match std::fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_file() => {}
            Ok(_) => return Err(Error::integrity("project.json is not a plain file")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        let expected = serde_json::to_string_pretty(&self.info)?;
        if std::fs::read_to_string(&path).ok().as_deref() != Some(expected.as_str()) {
            crate::store::write_atomic(&path, expected.as_bytes())?;
        }
        tx.commit()?;
        Ok(())
    }

    fn publish_projection_after_commit(&self) -> Result<()> {
        self.reconcile_projection().map_err(|error| {
            Error::internal(format!(
                "project metadata committed to SQLite; projection publication failed: {error}; reopen to recover"
            ))
            .with_detail(serde_json::json!({
                "commit_outcome": "committed",
                "projection_outcome": "unknown",
                "committed_nothing": false,
                "rolled_back": false
            }))
        })
    }

    /// Bind acceptance to canonical metadata, not to a mutable JSON projection.
    pub(crate) fn metadata_digest(&self) -> Result<String> {
        self.check_loaded_info(&self.store.conn)?;
        Ok(crate::ids::sha256_hex(&serde_json::to_vec(&self.info)?))
    }

    pub fn paths(&self) -> &ProjectPaths {
        &self.store.paths
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confinement_rejects_traversal_and_absolute_escapes() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path().join("ws")).unwrap();
        assert!(workspace.confine("../outside.txt").is_err());
        assert!(workspace.confine("/etc/passwd").is_err());
        assert!(workspace.confine("projects/demo/artifacts/a.bin").is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn confinement_rejects_symlink_escape() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path().join("ws")).unwrap();
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, workspace.root().join("link")).unwrap();
        assert!(workspace.confine("link/secret.txt").is_err());
    }

    #[test]
    fn project_slugs_are_validated() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path().join("ws")).unwrap();
        assert!(workspace.project_dir("adobe-acrobat-mobile").is_ok());
        assert!(workspace.project_dir("../escape").is_err());
        assert!(workspace.project_dir("UPPER").is_err());
        assert!(workspace.project_dir("-lead").is_err());
    }

    #[test]
    fn projects_survive_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path().join("ws")).unwrap();
        let info = ProjectInfo {
            slug: "demo".into(),
            name: "Demo".into(),
            reference_application: "Demo App".into(),
            platforms: vec!["android".into()],
            reference_build: None,
            created_at: String::new(),
            updated_at: String::new(),
            authorization: Some("authorized test".into()),
        };
        Project::create(&workspace, info).unwrap();
        let reopened = Project::open(&workspace, "demo").unwrap();
        assert_eq!(reopened.info.reference_application, "Demo App");
        assert_eq!(workspace.projects().unwrap().len(), 1);
    }

    fn reference_project(workspace: &Workspace) -> Project {
        Project::create(
            workspace,
            ProjectInfo {
                slug: "demo".into(),
                name: "Original".into(),
                reference_application: "Fixture".into(),
                platforms: vec![],
                reference_build: Some("1.0".into()),
                created_at: String::new(),
                updated_at: String::new(),
                authorization: None,
            },
        )
        .unwrap()
    }

    #[test]
    fn reference_update_rolls_back_when_canonical_metadata_write_fails() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path()).unwrap();
        let mut project = reference_project(&workspace);
        let generation = project.store.content_generation().unwrap();
        // Force an actual SQLite error after reference invalidation and before
        // the canonical description is committed.
        project
            .store
            .conn
            .execute_batch(
                "CREATE TRIGGER reject_info BEFORE UPDATE ON project_meta
             WHEN NEW.key = 'project_info.canonical'
             BEGIN SELECT RAISE(ABORT, 'injected metadata failure'); END;",
            )
            .unwrap();
        let mut updated = project.info.clone();
        updated.reference_build = Some("2.0".into());
        updated.name = "Changed".into();
        let fields = serde_json::json!({"custom": "changed"});
        assert!(project.update_info(updated, Some(&fields)).is_err());
        assert_eq!(project.store.content_generation().unwrap(), generation);
        assert_eq!(project.store.meta("project.custom").unwrap(), None);
        drop(project);
        let reopened = Project::open(&workspace, "demo").unwrap();
        assert_eq!(reopened.info.reference_build.as_deref(), Some("1.0"));
        assert_eq!(reopened.info.name, "Original");
        assert_eq!(
            reopened.store.meta("reference_build").unwrap().as_deref(),
            Some("1.0")
        );
    }

    #[test]
    fn projection_failure_reports_committed_metadata_and_recovers_on_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path()).unwrap();
        let mut project = reference_project(&workspace);
        let path = project.paths().project_json();
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let mut updated = project.info.clone();
        updated.reference_build = Some("2.0".into());
        let error = project.update_info(updated, None).unwrap_err();
        assert_eq!(error.detail.unwrap()["commit_outcome"], "committed");
        assert_eq!(
            project.store.meta("reference_build").unwrap().as_deref(),
            Some("2.0")
        );
        drop(project);
        std::fs::remove_dir(&path).unwrap();
        let recovered = Project::open(&workspace, "demo").unwrap();
        assert_eq!(recovered.info.reference_build.as_deref(), Some("2.0"));
        assert_eq!(
            read_project_json(&recovered.store.paths.root)
                .unwrap()
                .reference_build
                .as_deref(),
            Some("2.0")
        );
    }

    #[test]
    fn legacy_metadata_adoption_prefers_committed_sqlite_reference() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path()).unwrap();
        let mut project = reference_project(&workspace);
        project.store.conn.execute(
            "DELETE FROM project_meta WHERE project = 'demo' AND key = 'project_info.canonical'",
            [],
        ).unwrap();
        project.store.transition_reference_build("2.0").unwrap();
        drop(project);
        let reopened = Project::open(&workspace, "demo").unwrap();
        assert_eq!(reopened.info.reference_build.as_deref(), Some("2.0"));
        assert!(reopened.store.meta(INFO_KEY).unwrap().is_some());
        assert_eq!(
            read_project_json(&reopened.store.paths.root)
                .unwrap()
                .reference_build
                .as_deref(),
            Some("2.0")
        );
    }
}
