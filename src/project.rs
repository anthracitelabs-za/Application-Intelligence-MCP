//! Project lifecycle and workspace confinement (§9, §15).
//!
//! Every filesystem path that a tool accepts is resolved through
//! [`Workspace::confine`], which canonicalises the path (following symlinks) and
//! proves it stays inside the configured workspace root. There is exactly one
//! implementation of that check so no tool can accidentally bypass it.

use std::path::{Component, Path, PathBuf};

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
            match read_project_json(&entry.path()) {
                Ok(info) => projects.push(info),
                Err(_) => continue,
            }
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

/// Persistent project description (`project.json`, §9).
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

fn read_project_json(dir: &Path) -> Result<ProjectInfo> {
    // `raw` is a reserved keyword in edition 2024; binding it as a name would be a
    // compile error on any current toolchain.
    let contents = std::fs::read_to_string(dir.join("project.json"))?;
    Ok(serde_json::from_str(&contents)?)
}

/// A project with its database open.
pub struct Project {
    pub info: ProjectInfo,
    pub store: Store,
}

impl Project {
    /// Creates a project. Creating an existing slug is a conflict, never a
    /// silent overwrite.
    pub fn create(workspace: &Workspace, info: ProjectInfo) -> Result<Self> {
        let dir = workspace.project_dir(&info.slug)?;
        if dir.join("project.json").exists() {
            return Err(Error::conflict(format!(
                "project '{}' already exists; use project action=open",
                info.slug
            )));
        }
        std::fs::create_dir_all(&dir)?;
        let mut info = info;
        let timestamp = crate::store::now_public();
        info.created_at = timestamp.clone();
        info.updated_at = timestamp;
        write_project_json(&dir, &info)?;
        let store = Store::open(&info.slug, ProjectPaths::new(dir))?;
        // AUD-021 / REV-001: project creation deliberately does *not* create an approval
        // key. The MCP server can be reached by the investigated agent, so a key created
        // here would be a key created on the agent's behalf — the trust root established
        // by the party the trust root is meant to constrain. The owner creates it with
        // `application-intelligence-mcp approval init`, which runs in the owner's own
        // terminal against a directory the investigation does not mount.
        Ok(Self { info, store })
    }

    /// Opens an existing project, preserving all state (AT-08).
    pub fn open(workspace: &Workspace, slug: &str) -> Result<Self> {
        let dir = workspace.project_dir(slug)?;
        if !dir.join("project.json").exists() {
            return Err(Error::not_found(format!(
                "project '{slug}' does not exist in this workspace"
            )));
        }
        let info = read_project_json(&dir)?;
        let store = Store::open(&info.slug, ProjectPaths::new(dir))?;
        Ok(Self { info, store })
    }

    pub fn save_info(&mut self) -> Result<()> {
        self.store.bump_content_generation()?;
        self.info.updated_at = crate::store::now_public();
        write_project_json(self.store.paths.root.as_path(), &self.info)
    }

    /// Bind acceptance to the metadata actually loaded, and fail closed if the
    /// on-disk file changes during this operation.
    pub(crate) fn metadata_digest(&self) -> Result<String> {
        let current = read_project_json(&self.store.paths.root)?;
        let loaded = serde_json::to_vec(&self.info)?;
        if serde_json::to_vec(&current)? != loaded {
            return Err(Error::conflict(
                "project metadata changed during the operation",
            ));
        }
        Ok(crate::ids::sha256_hex(&loaded))
    }

    pub fn paths(&self) -> &ProjectPaths {
        &self.store.paths
    }
}

fn write_project_json(dir: &Path, info: &ProjectInfo) -> Result<()> {
    let json = serde_json::to_string_pretty(info)?;
    crate::store::write_atomic(&dir.join("project.json"), json.as_bytes())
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
}
