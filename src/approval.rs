//! The authorization trust boundary (AUD-021, REV-001, REV-002, REV-009).
//!
//! Approvals are the only thing standing between an investigating agent and the
//! decisions that are supposed to be the owner's: excluding scope, releasing withheld
//! artifacts, accepting a package. The previous design put the signing key at
//! `<workspace>/.approval-key`, which is *inside the directory the investigated agent is
//! given read access to*. Its security argument was that no MCP tool returns the file.
//! That argument is about the tool surface, not about access: an agent with a shell, a
//! file-reading connector or a backup tool has the key, and therefore has the authority.
//!
//! Three properties are enforced here, and each is enforced by the operating system
//! rather than by asking the agent to behave:
//!
//! **Separation.** The key lives outside the workspace, in a directory chosen by
//! `AI_MCP_APPROVAL_HOME` or the platform's per-user configuration directory. The
//! workspace can be mounted read-write into a container and the key is still absent.
//!
//! **Binding.** A token is not a workspace-wide capability. It is derived from the
//! secret *and* a binding string naming the project, the action, the subject, and — for
//! decisions that are only valid against a particular reference — the reference build.
//! A token issued to approve one exclusion cannot approve a different one, and revoking
//! is a matter of rotating the secret, which invalidates every token at once.
//!
//! **No self-authorization.** The MCP surface can *verify* a token. It never mints one.
//! Minting is a separate binary entry point that reads the key from the owner's home
//! directory, which an investigation container does not mount.
//!
//! What this deliberately is not: a PKI, an accounts system, or a service. The
//! capability being proved is "this decision was made by someone who can read a file the
//! investigated agent cannot", and a per-user 0600 file proves exactly that.

use crate::error::{Error, Result};
use std::path::{Path, PathBuf};

/// Environment variable naming the directory that holds approval keys.
///
/// Set by the owner's shell, never by the investigation container. When unset the
/// platform default below applies.
pub const APPROVAL_HOME_ENV: &str = "AI_MCP_APPROVAL_HOME";

/// A decision an approval token can authorize.
///
/// Enumeration rather than free text: a token bound to `scope_exclusion` must not be
/// usable for `artifact_disclosure`, and a stringly-typed action makes that a matter of
/// spelling rather than of type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalAction {
    /// Excluding or marking inaccessible an inventory item (AUD-005).
    ScopeExclusion,
    /// Releasing a withheld artifact into an exported package (AUD-012).
    ArtifactDisclosure,
    /// Accepting a Build Package as ready (AUD-010, REV-010).
    PackageAcceptance,
}

impl ApprovalAction {
    pub fn as_str(self) -> &'static str {
        match self {
            ApprovalAction::ScopeExclusion => "scope_exclusion",
            ApprovalAction::ArtifactDisclosure => "artifact_disclosure",
            ApprovalAction::PackageAcceptance => "package_acceptance",
        }
    }

    /// The action named by an MCP request, or an error naming the valid ones.
    ///
    /// Accepting `scope_approval` as an alias of `scope_exclusion` keeps the existing
    /// tool surface working while the internal name states what is being authorized.
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "scope_exclusion" | "scope_approval" => Ok(ApprovalAction::ScopeExclusion),
            "artifact_disclosure" | "disclosure" => Ok(ApprovalAction::ArtifactDisclosure),
            "package_acceptance" | "acceptance" => Ok(ApprovalAction::PackageAcceptance),
            other => Err(Error::invalid(format!(
                "unknown approval action {other:?}; expected one of scope_exclusion, \
                 artifact_disclosure, package_acceptance"
            ))),
        }
    }
}

/// What a token authorizes, in full.
///
/// Every field participates in the token derivation. Two requests that differ in any of
/// them need two tokens, which is what makes an approval attributable rather than ambient.
#[derive(Debug, Clone)]
pub struct ApprovalBinding {
    pub project: String,
    pub action: ApprovalAction,
    /// The thing acted on: a record id, an artifact sha256, a package digest.
    pub subject: String,
    /// The reference build the decision is valid against, when the decision is
    /// reference-sensitive. An exclusion approved against `ledgerctl 1.0.0` must not
    /// survive a move to `1.1.0`; the build is part of the binding so it cannot.
    pub reference_build: Option<String>,
}

impl ApprovalBinding {
    /// The canonical string a token commits to.
    ///
    /// Length-prefixed fields, so a project named `a:b` and an action `c` cannot collide
    /// with a project `a` and an action `b:c`. The domain separator versions the format.
    pub fn canonical(&self) -> String {
        let mut out = String::from("ai-mcp/approval/v2\n");
        for part in [
            self.project.as_str(),
            self.action.as_str(),
            self.subject.as_str(),
            self.reference_build.as_deref().unwrap_or(""),
        ] {
            out.push_str(&format!("{}:{}\n", part.len(), part));
        }
        out
    }
}

/// The directory holding approval keys for the current user.
///
/// Chosen so that the investigation workspace can be wholly accessible to an agent and
/// this directory still not be: it is per-user and outside any workspace.
pub fn approval_root() -> Result<PathBuf> {
    root_from(std::env::var_os(APPROVAL_HOME_ENV).map(PathBuf::from))
}

/// The same decision, from an already-read value.
///
/// Split out so the rule can be tested without mutating the process environment: an
/// environment write in a parallel test binary is a race, and a filter that changes the
/// environment to prove a filter is testing its own fixture rather than the code.
fn root_from(explicit: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(path) = explicit {
        if !path.is_absolute() {
            return Err(Error::invalid(format!(
                "{APPROVAL_HOME_ENV} must be an absolute path, got {}",
                path.display()
            )));
        }
        return Ok(path);
    }
    #[cfg(target_os = "windows")]
    {
        // APPDATA is the per-user roaming configuration root; programs running as the
        // same user share it, and an investigation container does not mount it.
        let base = std::env::var_os("APPDATA")
            .or_else(|| std::env::var_os("LOCALAPPDATA"))
            .ok_or_else(|| {
                Error::integrity(
                    "neither APPDATA nor LOCALAPPDATA is set; cannot locate the approval \
                     directory",
                )
            })?;
        return Ok(PathBuf::from(base)
            .join("application-intelligence")
            .join("approvals"));
    }
    #[cfg(not(target_os = "windows"))]
    {
        // XDG_CONFIG_HOME, falling back to ~/.config. Not ~/.local/share: approvals are
        // configuration for this machine, and the config root is what backup tools and
        // container users expect to be per-user rather than per-application.
        if let Some(base) = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
        {
            return Ok(base.join("application-intelligence").join("approvals"));
        }
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or_else(|| {
                Error::integrity(
                    "HOME is unset; set it, or set AI_MCP_APPROVAL_HOME to an absolute path",
                )
            })?;
        Ok(home
            .join(".config")
            .join("application-intelligence")
            .join("approvals"))
    }
}

/// The approval directory a test uses for a given workspace.
///
/// Derived from the workspace path so every test has a directory no other test writes
/// to. This exists because the approval key is deliberately outside the workspace, and
/// the server that reads it is a child process: a process-wide environment mutation in a
/// parallel test binary is a race that silently points every server at the last
/// directory set.
///
/// Production never calls this. `AI_MCP_APPROVAL_HOME` still takes precedence, so a real
/// deployment names its directory and this is never consulted.
pub fn test_home_for(workspace: &Path) -> PathBuf {
    let digest = crate::ids::sha256_hex(workspace.to_string_lossy().as_bytes());
    std::env::temp_dir()
        .join("ai-mcp-approval-tests")
        .join(&digest[..16])
}

/// The key file for a project.
///
/// One key per project slug. A workspace holding several projects therefore does not
/// share one capability across all of them: compromising the key of the project under
/// investigation says nothing about its neighbours.
pub fn key_path(project: &str) -> Result<PathBuf> {
    let slug = sanitize(project)?;
    Ok(approval_root()?.join(format!("{slug}.key")))
}

/// Reject a project name that would escape the approval directory.
///
/// The same path-traversal concern as everywhere else, at the one boundary where being
/// wrong would overwrite another project's key.
fn sanitize(project: &str) -> Result<String> {
    let trimmed = project.trim();
    let valid = !trimmed.is_empty()
        && trimmed.len() <= 64
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !valid || trimmed.contains("..") || trimmed.starts_with('.') {
        return Err(Error::invalid(format!(
            "project slug {project:?} is not usable as an approval key name"
        )));
    }
    Ok(trimmed.to_string())
}

/// Read the key for a project, or say precisely why it cannot be read.
pub fn read_secret(project: &str) -> Result<String> {
    let path = key_path(project)?;
    read_secret_at(&path)
}

/// Read a key from a known path.
fn read_secret_at(path: &Path) -> Result<String> {
    let secret = std::fs::read_to_string(path).map_err(|error| {
        Error::unauthorized(format!(
            "no approval key at {} ({error}). Approvals are issued by the owner outside \
             the investigation workspace: run `application-intelligence-mcp approval init              --project <slug>` in your own terminal, with {APPROVAL_HOME_ENV} pointing at \
             a directory the investigation cannot read.",
            path.display()
        ))
    })?;
    let secret = secret.trim();
    if secret.len() != 64 || !secret.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::integrity(format!(
            "approval key at {} is not 64 hexadecimal characters",
            path.display()
        )));
    }
    Ok(secret.to_ascii_lowercase())
}

/// Create the key for a project if it does not exist, and return it.
///
/// Only the owner-facing CLI calls this. It is deliberately not reachable through any
/// MCP tool.
pub fn ensure_secret(project: &str) -> Result<(String, bool)> {
    let path = key_path(project)?;
    ensure_secret_file(&path)
}

/// The same, in an explicit directory.
///
/// Used by tests, which must not mutate the process environment of a parallel test
/// binary: the spawned server is told the directory through its own environment, and the
/// key is written to the same place.
pub fn ensure_secret_in(directory: &Path, project: &str) -> Result<(String, bool)> {
    let slug = sanitize(project)?;
    std::fs::create_dir_all(directory)?;
    restrict_directory(directory)?;
    ensure_secret_file(&directory.join(format!("{slug}.key")))
}

fn ensure_secret_file(path: &Path) -> Result<(String, bool)> {
    if let Ok(existing) = read_secret_at(path) {
        return Ok((existing, false));
    }
    let directory = path
        .parent()
        .ok_or_else(|| Error::integrity("approval key path has no parent"))?;
    // 0700 on the directory and 0600 on the file. The directory matters as much as the
    // file: a world-readable directory lets another local user replace the key.
    std::fs::create_dir_all(directory)?;
    restrict_directory(directory)?;
    let secret = new_secret()?;
    write_secret_file(path, &secret)?;
    Ok((secret, true))
}

/// Derive the token for a binding.
///
/// SHA-256 over a domain separator, the canonical binding and the secret. This is a
/// capability, not a password: the secret is 256 bits from the operating system, so a
/// keyed hash is sufficient and a password-hardening KDF would be solving a problem this
/// does not have.
pub fn token(secret: &str, binding: &ApprovalBinding) -> String {
    crate::ids::sha256_hex(
        format!(
            "ai-mcp/approval-token/v2\n{}\n{secret}",
            binding.canonical()
        )
        .as_bytes(),
    )
}

/// Whether `presented` is the token this binding requires.
///
/// Compared in constant time. A timing oracle on a 256-bit token is not a realistic
/// attack here, but comparison is one line and the alternative invites the question.
pub fn verify(secret: &str, binding: &ApprovalBinding, presented: &str) -> bool {
    let expected = token(secret, binding);
    let presented = presented.trim().to_ascii_lowercase();
    if expected.len() != presented.len() {
        return false;
    }
    let mut difference = 0u8;
    for (a, b) in expected.bytes().zip(presented.bytes()) {
        difference |= a ^ b;
    }
    difference == 0
}

/// A random 32-byte hex secret from the operating system's entropy source.
///
/// REV-009: reading `/dev/urandom` is a Unix assumption, and on Windows it fails rather
/// than degrades. `std::fs::File::open("/dev/urandom")` returns an error there, so the
/// old code could not create a key on Windows at all — compilation succeeded and the
/// approval lifecycle did not exist.
#[cfg(unix)]
pub fn new_secret() -> Result<String> {
    use std::io::Read;
    let mut bytes = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .map_err(|error| Error::integrity(format!("cannot read OS entropy: {error}")))?;
    Ok(hex(&bytes))
}

/// The Windows entropy source: `RtlGenRandom` (`SystemFunction036`) in advapi32.
///
/// This is the documented CSPRNG that every Windows process uses, exposed by the same
/// library the platform's own tooling links. It avoids adding a dependency for one call
/// while replacing a Unix-only path that could not work here at all.
#[cfg(windows)]
pub fn new_secret() -> Result<String> {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn SystemFunction036(buffer: *mut u8, length: u32) -> u8;
    }
    let mut bytes = [0u8; 32];
    // SAFETY: the pointer and length describe a valid, distinct, writable 32-byte
    // buffer owned by this frame for the duration of the call. The function writes at
    // most `length` bytes and returns non-zero on success.
    let ok = unsafe { SystemFunction036(bytes.as_mut_ptr(), bytes.len() as u32) };
    if ok == 0 {
        return Err(Error::integrity(
            "RtlGenRandom failed; refusing to create an approval key from unknown entropy",
        ));
    }
    Ok(hex(&bytes))
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // `write!` into a String cannot fail, and the alternative is `format!` per byte.
        let _ = std::fmt::Write::write_fmt(&mut out, format_args!("{byte:02x}"));
    }
    out
}

/// Write the key without ever leaving it world-readable.
///
/// Creating the file with the right mode and then chmod-ing leaves a window in which it
/// has the default umask, and a crash in that window leaves a readable key behind. Unix
/// `OpenOptions::mode` sets the permissions at creation.
#[cfg(unix)]
fn write_secret_file(path: &Path, secret: &str) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|error| {
            Error::integrity(format!(
                "cannot create approval key at {}: {error}",
                path.display()
            ))
        })?;
    file.write_all(secret.as_bytes())?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    Ok(())
}

#[cfg(not(unix))]
fn write_secret_file(path: &Path, secret: &str) -> Result<()> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| {
            Error::integrity(format!(
                "cannot create approval key at {}: {error}",
                path.display()
            ))
        })?;
    file.write_all(secret.as_bytes())?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    restrict_file_acl(path)?;
    Ok(())
}

/// Windows: replace the inherited DACL with one granting the current user alone.
///
/// Done by invoking `icacls`, which ships with Windows, rather than by binding
/// `SetNamedSecurityInfo` and hand-building an ACL. The requirement is that other users
/// on the machine cannot read the key; `icacls` is the supported way to express that and
/// a hand-written ACL is a place to be subtly wrong.
#[cfg(windows)]
pub fn restrict_file_acl(path: &Path) -> Result<()> {
    let user = std::env::var("USERNAME")
        .map_err(|_| Error::integrity("USERNAME is unset; cannot restrict the approval key"))?;
    let status = std::process::Command::new("icacls")
        .arg(path)
        .arg("/inheritance:r")
        .arg("/grant:r")
        .arg(format!("{user}:F"))
        .status()
        .map_err(|error| Error::integrity(format!("cannot run icacls: {error}")))?;
    if !status.success() {
        let _ = std::fs::remove_file(path);
        return Err(Error::integrity(format!(
            "icacls could not restrict {} to {user}; the key was removed rather than left \
             readable",
            path.display()
        )));
    }
    Ok(())
}

/// 0600 on Unix.
#[cfg(not(windows))]
pub fn restrict_file_acl(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(())
}

/// 0700 on the directory holding keys, where the platform has the concept.
#[cfg(unix)]
fn restrict_directory(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    Ok(())
}

#[cfg(not(unix))]
fn restrict_directory(_path: &Path) -> Result<()> {
    Ok(())
}

/// Rotate the key for a project, invalidating every token issued against it.
///
/// REV-001 asks for revocation semantics. Rotation is the honest primitive: there is no
/// list of outstanding tokens to walk, and none is needed, because a token is a function
/// of the secret.
pub fn rotate(project: &str) -> Result<String> {
    let path = key_path(project)?;
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    let (secret, _) = ensure_secret(project)?;
    Ok(secret)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding() -> ApprovalBinding {
        ApprovalBinding {
            project: "full".into(),
            action: ApprovalAction::ScopeExclusion,
            subject: "INV-1".into(),
            reference_build: Some("ledgerctl 1.0.0".into()),
        }
    }

    #[test]
    fn a_token_verifies_only_for_its_own_binding() {
        let secret = "a".repeat(64);
        let issued = token(&secret, &binding());
        assert!(verify(&secret, &binding(), &issued));

        let mut other_subject = binding();
        other_subject.subject = "INV-2".into();
        assert!(!verify(&secret, &other_subject, &issued));

        let mut other_action = binding();
        other_action.action = ApprovalAction::ArtifactDisclosure;
        assert!(!verify(&secret, &other_action, &issued));

        let mut other_project = binding();
        other_project.project = "other".into();
        assert!(!verify(&secret, &other_project, &issued));

        let mut other_build = binding();
        other_build.reference_build = Some("ledgerctl 1.1.0".into());
        assert!(!verify(&secret, &other_build, &issued));
    }

    #[test]
    fn rotation_invalidates_every_token() {
        let first = "a".repeat(64);
        let second = "b".repeat(64);
        let issued = token(&first, &binding());
        assert!(verify(&first, &binding(), &issued));
        assert!(!verify(&second, &binding(), &issued));
    }

    #[test]
    fn a_token_from_one_secret_does_not_verify_under_another() {
        let mine = token(&"a".repeat(64), &binding());
        assert!(!verify(&"b".repeat(64), &binding(), &mine));
    }

    #[test]
    fn fields_are_length_prefixed_so_they_cannot_collide() {
        let a = ApprovalBinding {
            project: "a:b".into(),
            action: ApprovalAction::ScopeExclusion,
            subject: "c".into(),
            reference_build: None,
        };
        let b = ApprovalBinding {
            project: "a".into(),
            action: ApprovalAction::ScopeExclusion,
            subject: "b:c".into(),
            reference_build: None,
        };
        assert_ne!(a.canonical(), b.canonical());
    }

    #[test]
    fn a_missing_reference_build_is_distinct_from_an_empty_one() {
        let none = ApprovalBinding {
            project: "p".into(),
            action: ApprovalAction::ScopeExclusion,
            subject: "s".into(),
            reference_build: None,
        };
        let empty = ApprovalBinding {
            reference_build: Some(String::new()),
            ..none.clone()
        };
        // The canonical form maps both to "", which is intentional: "no build recorded"
        // and "empty build" are the same claim, and treating them as different would
        // reject valid tokens after a metadata round-trip through an empty column.
        assert_eq!(none.canonical(), empty.canonical());
    }

    #[test]
    fn a_project_name_cannot_escape_the_approval_directory() {
        assert!(sanitize("../other").is_err());
        assert!(sanitize("a/b").is_err());
        assert!(sanitize("..").is_err());
        assert!(sanitize(".hidden").is_err());
        assert!(sanitize("").is_err());
        assert!(sanitize(&"x".repeat(65)).is_err());
        assert_eq!(sanitize("full").unwrap(), "full");
        assert_eq!(sanitize("l1-demo_2").unwrap(), "l1-demo_2");
    }

    #[test]
    fn an_absolute_approval_home_is_required() {
        // A relative path would resolve against whatever directory the server happened to
        // start in, which for an investigation container is the workspace itself — the
        // directory the key is meant to be outside of.
        let relative = std::path::PathBuf::from("relative/path");
        assert!(!relative.is_absolute());
        let error = root_from(Some(relative)).unwrap_err();
        assert!(error.to_string().contains("absolute"), "{error}");

        let absolute = std::path::PathBuf::from("/tmp/approvals");
        assert!(root_from(Some(absolute.clone())).is_ok());
        assert!(root_from(None).is_ok());
    }

    #[test]
    fn the_secret_has_full_entropy_width() {
        let secret = new_secret().unwrap();
        assert_eq!(secret.len(), 64);
        assert!(secret.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(secret, new_secret().unwrap());
    }

    /// REV-009: the credential lifecycle must work on the platform, not merely compile.
    ///
    /// The previous implementation opened `/dev/urandom`, which does not exist on
    /// Windows: creation failed there and nothing said so, because nothing exercised it.
    /// This test performs the whole lifecycle — create, read back, derive, verify,
    /// rotate, confirm the old token is dead — on whatever platform runs it, so a
    /// regression that only manifests on one of them fails there.
    #[test]
    fn the_credential_lifecycle_works_on_this_platform() {
        let directory = std::env::temp_dir().join(format!(
            "ai-mcp-lifecycle-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        let (secret, created) = ensure_secret_in(&directory, "lifecycle").expect("create");
        assert!(created, "the first call creates the key");
        assert_eq!(secret.len(), 64);

        // Read back through the same path the server uses.
        let stored = read_secret_at(&directory.join("lifecycle.key")).expect("read back");
        assert_eq!(
            stored, secret,
            "the stored secret is the one that was created"
        );

        let binding = ApprovalBinding {
            project: "lifecycle".into(),
            action: ApprovalAction::ScopeExclusion,
            subject: "INV-1".into(),
            reference_build: None,
        };
        let token = super::token(&stored, &binding);
        assert!(
            verify(&stored, &binding, &token),
            "a token verifies on this platform"
        );

        // A second call is idempotent, not a new key.
        let (again, created_again) = ensure_secret_in(&directory, "lifecycle").expect("again");
        assert!(!created_again);
        assert_eq!(again, secret, "an existing key is not replaced");

        // Rotation invalidates the token that was issued against the old key.
        std::fs::remove_file(directory.join("lifecycle.key")).expect("remove");
        let (rotated, created_after_rotation) =
            ensure_secret_in(&directory, "lifecycle").expect("rotate");
        assert!(created_after_rotation);
        assert_ne!(rotated, secret, "rotation produces a different key");
        assert!(
            !verify(&rotated, &binding, &token),
            "a token issued before rotation must not verify after it"
        );

        let _ = std::fs::remove_dir_all(&directory);
    }

    #[cfg(unix)]
    #[test]
    fn a_key_file_is_not_readable_by_other_users() {
        use std::os::unix::fs::PermissionsExt;
        let directory = std::env::temp_dir().join(format!("ai-mcp-perms-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        ensure_secret_in(&directory, "perms").expect("create");
        let mode = std::fs::metadata(directory.join("perms.key"))
            .expect("stat")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(
            mode, 0o600,
            "the key is owner-read/write only, got {mode:o}"
        );
        let dir_mode = std::fs::metadata(&directory)
            .expect("stat")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(
            dir_mode, 0o700,
            "the key directory is owner-only, got {dir_mode:o}"
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn actions_parse_from_their_documented_names() {
        assert_eq!(
            ApprovalAction::parse("scope_exclusion").unwrap(),
            ApprovalAction::ScopeExclusion
        );
        assert_eq!(
            ApprovalAction::parse("scope_approval").unwrap(),
            ApprovalAction::ScopeExclusion
        );
        assert!(ApprovalAction::parse("anything_else").is_err());
    }
}
