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
fn the_workspace_approval_key_never_reaches_a_package() {
    // AUD-021: the approval key is the only thing separating the owner's
    // approvals from the investigating agent's. A package must not carry it, or
    // the agent that receives the package can approve its own exclusions.
    let dir = workspace("rt07b");
    let mut client = McpClient::start(&dir);
    create(&mut client, "demo");
    let key = dir.join(".approval-key");
    assert!(key.exists(), "creating a project creates the owner's key");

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

    let secret = std::fs::read_to_string(&key).unwrap_or_default();
    let secret = secret.trim().to_string();
    let mut offenders = Vec::new();
    let mut pending = vec![out.clone()];
    while let Some(path) = pending.pop() {
        let entries = std::fs::read_dir(&path).unwrap();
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
            if let Ok(content) = std::fs::read_to_string(&path) {
                if !secret.is_empty() && content.contains(&secret) {
                    offenders.push(path.display().to_string());
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "the approval key must not be exported: {offenders:?}"
    );
}
