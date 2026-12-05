//! Current-package identity and acceptance (REV-010).
//!
//! A digest supplied by an investigator is not evidence of export. The only
//! eligible package is the latest successfully published, ready package from
//! the current canonical generation. Acceptance is external to package bytes,
//! so recording it never modifies the content it purports to approve.

use std::path::Path;

use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

use crate::approval::{ApprovalAction, ApprovalBinding};
use crate::error::{Error, Result};
use crate::project::Project;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub generation: i64,
    pub info_digest: String,
    pub changed_at: String,
}

pub(crate) fn snapshot(project: &Project) -> Result<Snapshot> {
    let (generation, changed_at) = project.store.content_generation()?;
    Ok(Snapshot {
        generation,
        info_digest: project.metadata_digest()?,
        changed_at: changed_at.max(project.info.updated_at.clone()),
    })
}

struct ExportReceipt {
    digest: String,
    directory: String,
    generation: i64,
    info_digest: String,
    ready: bool,
}

fn current_export(project: &Project) -> Result<Option<ExportReceipt>> {
    let receipt = project
        .store
        .conn
        .query_row(
            "SELECT digest, package_dir, generation, info_digest, ready
             FROM package_exports WHERE project = ?1",
            params![project.store.project],
            |row| {
                Ok(ExportReceipt {
                    digest: row.get(0)?,
                    directory: row.get(1)?,
                    generation: row.get(2)?,
                    info_digest: row.get(3)?,
                    ready: row.get(4)?,
                })
            },
        )
        .optional()?;
    let Some(receipt) = receipt else {
        return Ok(None);
    };
    let current = snapshot(project)?;
    Ok(
        (receipt.generation == current.generation && receipt.info_digest == current.info_digest)
            .then_some(receipt),
    )
}

/// Called inside the export transaction, after writing and verifying the package
/// in staging, before publication. The transaction commits only after publication.
pub(crate) fn record_export(
    project: &Project,
    before: &Snapshot,
    digest: &str,
    directory: &Path,
    ready: bool,
) -> Result<()> {
    if &snapshot(project)? != before {
        return Err(Error::conflict(
            "investigation changed during package export",
        ));
    }
    let directory = directory
        .to_str()
        .ok_or_else(|| Error::invalid("package directory is not valid UTF-8"))?;
    project.store.conn.execute(
        "INSERT INTO package_exports(project, digest, package_dir, generation, info_digest, ready)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(project) DO UPDATE SET digest = excluded.digest,
             package_dir = excluded.package_dir, generation = excluded.generation,
             info_digest = excluded.info_digest, ready = excluded.ready",
        params![
            project.store.project,
            digest,
            directory,
            before.generation,
            before.info_digest,
            ready
        ],
    )?;
    Ok(())
}

fn binding(project: &Project, digest: &str) -> Result<ApprovalBinding> {
    let reference_build = project.store.meta("reference_build")?;
    if reference_build.as_deref().is_none_or(str::is_empty)
        || reference_build.as_deref() != project.info.reference_build.as_deref().map(str::trim)
    {
        return Err(Error::conflict(
            "package acceptance requires a consistent, explicit reference build",
        ));
    }
    Ok(ApprovalBinding {
        project: project.store.project.clone(),
        action: ApprovalAction::PackageAcceptance,
        subject: digest.to_string(),
        reference_build,
    })
}

/// Verify the actual published package against its recorded identity. An
/// inaccessible, relocated, linked, corrupt or substituted package fails closed.
/// This is not an OS-level defence against a concurrent same-identity writer.
fn verify_export(project: &Project, receipt: &ExportReceipt) -> (bool, bool) {
    let directory = Path::new(&receipt.directory);
    let Some(workspace) = project.store.paths.root.parent().and_then(Path::parent) else {
        return (false, false);
    };
    let Ok(workspace) = workspace.canonicalize() else {
        return (false, false);
    };
    if !directory.is_absolute()
        || !directory.starts_with(&workspace)
        || directory.canonicalize().ok().as_deref() != Some(directory)
        || !std::fs::symlink_metadata(directory).is_ok_and(|meta| meta.file_type().is_dir())
        || !std::fs::symlink_metadata(directory.join("checksums.json"))
            .is_ok_and(|meta| meta.file_type().is_file())
    {
        return (false, false);
    }
    let Ok(report) = crate::export::verify_package_with_identity(directory, Some(&receipt.digest))
    else {
        return (false, false);
    };
    (report["intact"] == true, report["authentic"] == true)
}

/// Store a hash of the scoped credential, not the reusable credential itself.
/// This still uses legacy symmetric authority: independent signing remains REV-001.
fn proof_digest(secret: &str, binding: &ApprovalBinding) -> String {
    crate::ids::sha256_hex(crate::approval::token(secret, binding).as_bytes())
}

fn has_approval(project: &Project, receipt: &ExportReceipt) -> Result<bool> {
    let Ok(binding) = binding(project, &receipt.digest) else {
        return Ok(false);
    };
    let stored = project
        .store
        .conn
        .query_row(
            "SELECT proof_digest FROM package_acceptances
             WHERE project = ?1 AND digest = ?2 AND generation = ?3
               AND info_digest = ?4 AND binding = ?5
               AND length(trim(accepted_by)) > 0 AND length(trim(rationale)) >= 12",
            params![
                project.store.project,
                receipt.digest,
                receipt.generation,
                receipt.info_digest,
                binding.canonical()
            ],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    let Some(stored) = stored else {
        return Ok(false);
    };
    let Ok(secret) = project.store.approval_secret() else {
        return Ok(false);
    };
    Ok(stored == proof_digest(&secret, &binding))
}

#[derive(Default)]
pub(crate) struct PackageState {
    pub integrity: Option<bool>,
    pub authenticity: Option<bool>,
    pub accepted: bool,
}

pub(crate) fn inspect(project: &Project, ready: bool) -> Result<PackageState> {
    let Some(receipt) = current_export(project)? else {
        return Ok(PackageState::default());
    };
    let (intact, digest_matches) = verify_export(project, &receipt);
    let approved = receipt.ready && has_approval(project, &receipt)?;
    Ok(PackageState {
        integrity: Some(intact),
        // Only an owner-approved external identity is an authentication claim.
        authenticity: approved.then_some(digest_matches),
        accepted: ready && approved && intact && digest_matches,
    })
}

/// Admit an approval only for current, ready, locally verified export bytes.
/// The same connection's immediate transaction prevents concurrent canonical
/// database mutation between checking the generation and recording the receipt.
pub(crate) fn accept(
    project: &Project,
    digest: &str,
    accepted_by: &str,
    rationale: &str,
    token: &str,
) -> Result<()> {
    let tx = Transaction::new_unchecked(&project.store.conn, TransactionBehavior::Immediate)?;
    let binding = binding(project, digest)?;
    let secret = project.store.approval_secret()?;
    if !crate::approval::verify(&secret, &binding, token) {
        return Err(Error::unauthorized(
            "package acceptance requires approval for this exact digest and reference build",
        ));
    }
    let receipt = current_export(project)?
        .filter(|receipt| receipt.ready && receipt.digest == digest)
        .ok_or_else(|| Error::conflict("no current ready export has this package digest"))?;
    if !crate::validate::validate_for_export(project)?.ready
        || verify_export(project, &receipt) != (true, true)
    {
        return Err(Error::conflict(
            "current package is not ready, intact and identical to the approved digest",
        ));
    }
    if current_export(project)?.is_none() {
        return Err(Error::conflict(
            "investigation changed during package acceptance",
        ));
    }
    tx.execute(
        "INSERT INTO package_acceptances(project, digest, generation, info_digest,
             accepted_by, rationale, binding, proof_digest, accepted_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(project, digest, generation, info_digest) DO UPDATE SET
             accepted_by = excluded.accepted_by, rationale = excluded.rationale,
             binding = excluded.binding, proof_digest = excluded.proof_digest,
             accepted_at = excluded.accepted_at
         WHERE package_acceptances.proof_digest != excluded.proof_digest",
        params![
            project.store.project,
            digest,
            receipt.generation,
            receipt.info_digest,
            accepted_by,
            rationale,
            binding.canonical(),
            proof_digest(&secret, &binding),
            crate::store::now_public()
        ],
    )?;
    tx.commit()?;
    Ok(())
}
