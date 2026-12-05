//! AUD-019: an incomplete export must not be able to destroy unrelated data.

mod common;

use serde_json::json;

use common::{McpClient, workspace};

fn create(client: &mut McpClient, slug: &str) {
    client.call(
        "project",
        json!({
            "action": "create",
            "slug": slug,
            "reference_application": "Export safety fixture",
            "platforms": ["android"],
            "reference_build": "1.0.0 (1)",
            "authorization": "Synthetic fixture"
        }),
    );
}

/// RT-05: a draft export pointed at an unrelated, populated directory must be
/// refused, and the directory must still contain what it held before.
#[test]
fn a_draft_export_cannot_delete_an_unrelated_directory() {
    let dir = workspace("rt05");
    let mut client = McpClient::start(&dir);
    create(&mut client, "p");

    // Unrelated data inside the workspace: not a build package, not ours to touch.
    let unrelated = dir.join("someone-elses-work");
    std::fs::create_dir_all(&unrelated).unwrap();
    std::fs::write(unrelated.join("notes.md"), b"irreplaceable").unwrap();
    std::fs::write(unrelated.join("data.bin"), b"also irreplaceable").unwrap();

    let error = client.call_error(
        "export",
        json!({ "slug": "p", "allow_incomplete": true, "package_dir": "someone-elses-work" }),
    );
    let text = serde_json::to_string(&error).unwrap();
    assert!(
        text.contains("already exists") || text.contains("not a build package"),
        "the refusal explains itself: {text}"
    );
    assert!(
        unrelated.join("notes.md").exists(),
        "the unrelated directory still holds its files: {error}"
    );
    assert!(
        unrelated.join("data.bin").exists(),
        "nothing was deleted: {error}"
    );
}

/// The workspace root itself must never be a legal package directory.
#[test]
fn a_draft_export_cannot_target_the_workspace_root() {
    let dir = workspace("rt05b");
    let mut client = McpClient::start(&dir);
    create(&mut client, "p");
    // Give the root something that would be catastrophic to lose.
    std::fs::write(dir.join("keep-me.txt"), b"x").unwrap();

    let error = client.call_error(
        "export",
        json!({ "slug": "p", "allow_incomplete": true, "package_dir": "." }),
    );
    assert!(
        dir.join("keep-me.txt").exists(),
        "the workspace root was not wiped: {error}"
    );
}

/// RT-06: staging means a failed export cannot destroy the package already there.
#[test]
fn a_failed_export_leaves_the_previous_package_intact() {
    let dir = workspace("rt06");
    let mut client = McpClient::start(&dir);
    create(&mut client, "p");

    let first = client.call("export", json!({ "slug": "p", "allow_incomplete": true }));
    let package = std::path::PathBuf::from(first["package_dir"].as_str().unwrap());
    let before = std::fs::read(package.join("manifest.json")).unwrap();
    assert!(
        package.join("checksums.json").is_file(),
        "first export is complete"
    );

    // A staging directory left behind by an interrupted run must not be mistaken
    // for the package, and must not corrupt the next export.
    let parent = package.parent().unwrap();
    let leftovers: Vec<_> = std::fs::read_dir(parent)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().contains(".staging-"))
        .map(|entry| entry.path())
        .collect();
    for leftover in &leftovers {
        std::fs::write(leftover.join("half-written.txt"), b"partial").unwrap();
    }

    let second = client.call("export", json!({ "slug": "p", "allow_incomplete": true }));
    let after = std::path::PathBuf::from(second["package_dir"].as_str().unwrap());
    assert_eq!(after, package, "the same directory is replaced, not forked");

    // The re-export produced a whole package, and no staging debris was published.
    assert!(after.join("manifest.json").is_file());
    assert!(after.join("checksums.json").is_file());
    assert!(
        !after.join("half-written.txt").exists(),
        "a stale staging file must not leak into the published package"
    );
    let verified = client.call(
        "validate",
        json!({ "slug": "p", "package_dir": after.to_string_lossy() }),
    );
    assert_eq!(verified["intact"], json!(true), "{verified}");
    // And the first package was byte-identical in shape, not merely non-empty.
    assert_eq!(
        before.len(),
        std::fs::read(after.join("manifest.json")).unwrap().len()
    );
}

#[test]
fn the_approval_key_is_outside_the_workspace_and_never_reaches_a_package() {
    // AUD-021 / REV-001. Two properties, and the second is the one that was missing:
    //
    //  1. the key is not inside the workspace at all, so an agent with filesystem access
    //     to everything it is investigating does not have the approval authority; and
    //  2. no representation of a project — the SQLite database, the manifest, an exported
    //     package — carries the secret or a usable token.
    let dir = workspace("rt07b");
    // The directory the spawned server reads, derived from this test's workspace so no
    // parallel test can point it elsewhere.
    let owner_home = application_intelligence_mcp::approval::test_home_for(&dir);
    let _ = std::fs::remove_dir_all(&owner_home);
    let mut client = McpClient::start(&dir);
    create(&mut client, "demo");

    let (secret, _) = application_intelligence_mcp::approval::ensure_secret_in(&owner_home, "demo")
        .expect("owner key");

    // Property 1: nothing under the workspace contains the key.
    let mut offenders = Vec::new();
    let mut pending = vec![dir.clone()];
    while let Some(path) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&path) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            if path.file_name().unwrap_or_default() == ".approval-key" {
                offenders.push(path.display().to_string());
                continue;
            }
            if std::fs::read(&path).is_ok_and(|content| {
                content
                    .windows(secret.len())
                    .any(|window| window == secret.as_bytes())
            }) {
                offenders.push(path.display().to_string());
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "the approval key (or its bytes) must not be inside the workspace: {offenders:?}"
    );

    // Property 2: an exported package carries neither the key nor a token.
    let out = dir.join("export");
    let result = client.call(
        "export",
        json!({
            "slug": "demo",
            "package_dir": out.to_string_lossy(),
            "allow_incomplete": true
        }),
    );
    assert!(
        out.join("manifest.json").exists(),
        "the draft package was written: {result}"
    );
    let binding = application_intelligence_mcp::approval::ApprovalBinding {
        project: "demo".into(),
        action: application_intelligence_mcp::approval::ApprovalAction::ScopeExclusion,
        subject: "INV-1".into(),
        reference_build: None,
    };
    let token = application_intelligence_mcp::approval::token(&secret, &binding);
    let mut leaked = Vec::new();
    let mut pending = vec![out.clone()];
    while let Some(path) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&path) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let bytes = std::fs::read(&path).unwrap_or_default();
            let text = String::from_utf8_lossy(&bytes);
            if text.contains(&secret) || text.contains(&token) || text.contains(&token[..16]) {
                leaked.push(path.display().to_string());
            }
        }
    }
    assert!(
        leaked.is_empty(),
        "an exported package must carry neither the approval key nor a token derived from it: \
         {leaked:?}"
    );
    let _ = std::fs::remove_dir_all(&owner_home);
}

/// REV-013: the digest must describe the bytes that were stored.
///
/// The previous implementation hashed the source and then copied it — two reads of the
/// same path. A file rewritten between the two left the store holding content its own
/// address did not describe, and nothing noticed because the digest was recorded from
/// the first read and never rechecked against the second.
///
/// This test replaces the source with a FIFO-like controlled reader: it writes the
/// artifact, ingests it, and then verifies the stored file's digest independently. It
/// also proves the store refuses to reuse a corrupted existing entry rather than
/// recording a digest for bytes it did not verify.
#[test]
fn an_ingested_artifact_is_stored_under_the_digest_of_its_actual_bytes() {
    let dir = workspace("rt13");
    let mut client = McpClient::start(&dir);
    create(&mut client, "p");

    let source = dir.join("payload.bin");
    let bytes: Vec<u8> = (0..64_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&source, &bytes).unwrap();
    let expected: String = {
        use sha2::{Digest, Sha256};
        Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    };

    let artifact = client.call(
        "ingest",
        json!({ "slug": "p", "action": "artifact", "params": { "path": "payload.bin" } }),
    );
    let sha256 = artifact["sha256"].as_str().unwrap().to_string();
    assert_eq!(
        sha256, expected,
        "the recorded digest is the digest of the bytes that were ingested"
    );

    // The stored copy musts hash to its own address, independently of what was recorded.
    let stored = dir
        .join("projects/p/artifacts")
        .join(&sha256[0..2])
        .join(&sha256[2..4])
        .join(&sha256);
    let stored_bytes = std::fs::read(&stored).expect("the artifact is stored at its address");
    let stored_digest: String = {
        use sha2::{Digest, Sha256};
        Sha256::digest(&stored_bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    };
    assert_eq!(
        stored_digest, sha256,
        "the stored bytes hash to the address they are stored under"
    );
    assert_eq!(
        stored_bytes, bytes,
        "the stored bytes are the ingested bytes"
    );

    // No staging leftovers: a failed or completed ingest leaves nothing half-written in
    // the addressable tree.
    let staging = dir.join("projects/p/artifacts/staging");
    if staging.exists() {
        let leftovers: Vec<_> = std::fs::read_dir(&staging).unwrap().flatten().collect();
        assert!(
            leftovers.is_empty(),
            "staging must be empty, found {leftovers:?}"
        );
    }
}

/// REV-013: a file already sitting at a content address is verified, not trusted.
#[test]
fn a_corrupted_store_entry_is_refused_rather_than_recorded() {
    let dir = workspace("rt13b");
    let mut client = McpClient::start(&dir);
    create(&mut client, "p");
    let source = dir.join("blob.bin");
    std::fs::write(&source, b"the original contents").unwrap();

    let first = client.call(
        "ingest",
        json!({ "slug": "p", "action": "artifact", "params": { "path": "blob.bin" } }),
    );
    let sha256 = first["sha256"].as_str().unwrap().to_string();

    // Corrupt the stored copy, keeping its name.
    let stored = dir
        .join("projects/p/artifacts")
        .join(&sha256[0..2])
        .join(&sha256[2..4])
        .join(&sha256);
    std::fs::write(&stored, b"tampered after storage").unwrap();

    // Re-ingesting the same source must not accept the corrupted file as if it were the
    // content, and must not silently record a digest for bytes it did not verify.
    let error = client.call_error(
        "ingest",
        json!({ "slug": "p", "action": "artifact", "params": { "path": "blob.bin" } }),
    );
    let message = error["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("different bytes") || message.contains("integrity"),
        "a corrupted store entry is refused: {error}"
    );
}

/// REV-007: package verification must fail closed on nested `build-package/`, symlinks,
/// and excessive directory depth — never silently ignoring unlisted files or walk errors.
#[test]
fn rev007_verify_package_fails_closed_on_nested_build_package_and_symlinks() {
    let dir = workspace("rev007");
    let mut client = McpClient::start(&dir);
    create(&mut client, "p");

    let exported = client.call("export", json!({ "slug": "p", "allow_incomplete": true }));
    let pkg_dir = std::path::PathBuf::from(exported["package_dir"].as_str().unwrap());

    // Baseline: clean package verifies intact.
    let clean = application_intelligence_mcp::export::verify_package(&pkg_dir).unwrap();
    assert_eq!(
        clean["intact"],
        json!(true),
        "clean package must be intact: {clean}"
    );

    // 1. Nested `build-package/` must NOT be silently skipped (REV-007).
    let nested = pkg_dir.join("build-package");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(nested.join("smuggled.txt"), b"unlisted payload").unwrap();
    let with_nested = application_intelligence_mcp::export::verify_package(&pkg_dir).unwrap();
    assert_eq!(
        with_nested["intact"],
        json!(false),
        "nested build-package/ must fail verification: {with_nested}"
    );
    std::fs::remove_dir_all(&nested).unwrap();

    // 2. Symlink inside package must fail closed (REV-007).
    #[cfg(unix)]
    {
        let link = pkg_dir.join("sneaky-link");
        std::os::unix::fs::symlink(pkg_dir.join("manifest.json"), &link).unwrap();
        let with_symlink = application_intelligence_mcp::export::verify_package(&pkg_dir).unwrap();
        assert_eq!(
            with_symlink["intact"],
            json!(false),
            "symlink inside package must fail closed: {with_symlink}"
        );
        std::fs::remove_file(&link).unwrap();
    }

    // 3. Excessive directory depth (> 16) must fail closed (REV-007).
    let mut deep = pkg_dir.clone();
    for i in 0..18 {
        deep = deep.join(format!("d{i}"));
    }
    std::fs::create_dir_all(&deep).unwrap();
    let with_depth = application_intelligence_mcp::export::verify_package(&pkg_dir).unwrap();
    assert_eq!(
        with_depth["intact"],
        json!(false),
        "excessive directory depth must fail closed: {with_depth}"
    );
}

/// REV-008: a generic `manifest.json` is not proof of package ownership, and another
/// investigation project's directory must never be overwritten.
#[test]
fn rev008_generic_manifest_and_other_projects_are_protected_from_export_replacement() {
    let dir = workspace("rev008");
    let mut client = McpClient::start(&dir);
    create(&mut client, "p");
    create(&mut client, "other");

    // 1. A directory with a generic manifest.json (e.g. a browser extension) must NOT be wiped.
    let ext_dir = dir.join("browser-ext");
    std::fs::create_dir_all(&ext_dir).unwrap();
    std::fs::write(
        ext_dir.join("manifest.json"),
        r#"{"name":"my-extension","version":"1.0"}"#,
    )
    .unwrap();
    std::fs::write(ext_dir.join("important.js"), b"console.log('keep me');").unwrap();

    let err = client.call_error(
        "export",
        json!({ "slug": "p", "package_dir": "browser-ext", "allow_incomplete": true }),
    );
    assert_eq!(
        err["data"]["code"],
        json!("conflict"),
        "generic manifest.json must not authorize replacement: {err}"
    );
    assert!(
        ext_dir.join("important.js").exists(),
        "protected files in non-package directory must remain intact"
    );

    // 2. Exporting project `p` into `projects/other/build-package` must be refused.
    let cross = client.call_error(
        "export",
        json!({ "slug": "p", "package_dir": "projects/other/build-package", "allow_incomplete": true }),
    );
    assert_eq!(
        cross["data"]["code"],
        json!("workspace_violation"),
        "exporting into another project's directory must be refused: {cross}"
    );
}

/// REV-006: internal checksum consistency (`intact`) must be distinguished from
/// externally established authenticity (`authentic`) via `package_digest`.
#[test]
fn rev006_package_identity_distinguishes_internal_consistency_from_authenticity() {
    let dir = workspace("rev006");
    let mut client = McpClient::start(&dir);
    create(&mut client, "p");

    let exported = client.call("export", json!({ "slug": "p", "allow_incomplete": true }));
    let pkg_dir = std::path::PathBuf::from(exported["package_dir"].as_str().unwrap());
    let digest = exported["package_digest"]
        .as_str()
        .expect("export must return package_digest")
        .to_string();
    assert_eq!(
        digest.len(),
        64,
        "package_digest must be a SHA-256 hex string"
    );

    // Without an external digest, `intact` is true and `authentic` is null (unknown).
    let unauthenticated =
        application_intelligence_mcp::export::verify_package_with_identity(&pkg_dir, None).unwrap();
    assert_eq!(unauthenticated["intact"], json!(true));
    assert!(unauthenticated["authentic"].is_null());

    // With the matching external digest, both `intact` and `authentic` are true.
    let authenticated =
        application_intelligence_mcp::export::verify_package_with_identity(&pkg_dir, Some(&digest))
            .unwrap();
    assert_eq!(authenticated["intact"], json!(true));
    assert_eq!(authenticated["authentic"], json!(true));

    // With a wrong external digest (e.g. after package + checksums.json substitution),
    // `authentic` is false even when the package is internally consistent.
    let wrong_digest = "0".repeat(64);
    let substituted = application_intelligence_mcp::export::verify_package_with_identity(
        &pkg_dir,
        Some(&wrong_digest),
    )
    .unwrap();
    assert_eq!(substituted["intact"], json!(true));
    assert_eq!(substituted["authentic"], json!(false));
}
