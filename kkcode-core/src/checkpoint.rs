//! Per-run workspace checkpoints — the "reversibility" half of safe autonomy.
//!
//! Before a run that may modify files, we snapshot the FULL workspace state
//! (tracked + untracked) into a git commit object stored under
//! `refs/kkcode/checkpoints/<run_id>`, without touching the user's working tree
//! or index (the snapshot is built in a throwaway temporary index). A later
//! rollback resets the workspace to that snapshot.

use crate::storage::workspace_state_dir;
use anyhow::{anyhow, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

fn run_git(workspace: &Path, args: &[&str], env: &[(&str, &str)]) -> Result<String> {
    let mut command = Command::new("git");
    command.args(args).current_dir(workspace);
    for (key, value) in env {
        command.env(key, value);
    }
    let output = command.output()?;
    if !output.status.success() {
        return Err(anyhow!(
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Identity used for snapshot commits so `commit-tree` succeeds even when the
/// repo has no configured user.
fn author_env() -> Vec<(&'static str, &'static str)> {
    vec![
        ("GIT_AUTHOR_NAME", "KKcode"),
        ("GIT_AUTHOR_EMAIL", "kkcode@local"),
        ("GIT_COMMITTER_NAME", "KKcode"),
        ("GIT_COMMITTER_EMAIL", "kkcode@local"),
    ]
}

pub fn is_git_repo(workspace: &Path) -> bool {
    run_git(workspace, &["rev-parse", "--is-inside-work-tree"], &[])
        .map(|value| value == "true")
        .unwrap_or(false)
}

fn temp_index_path(workspace: &Path, run_id: &str) -> PathBuf {
    workspace_state_dir(workspace)
        .join("checkpoints")
        .join(format!("{run_id}.index"))
}

fn ref_name(run_id: &str) -> String {
    format!("refs/kkcode/checkpoints/{run_id}")
}

/// Snapshot the workspace into `refs/kkcode/checkpoints/<run_id>`.
///
/// Returns `Ok(None)` when the workspace is not a git repo (checkpoints are a
/// best-effort safety net, not a hard requirement). The user's working tree and
/// index are never modified.
pub fn create(workspace: &Path, run_id: &str) -> Result<Option<String>> {
    if !is_git_repo(workspace) {
        return Ok(None);
    }

    let index = temp_index_path(workspace, run_id);
    if let Some(parent) = index.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let _ = std::fs::remove_file(&index);
    let index_str = index.to_string_lossy().to_string();
    let index_env = [("GIT_INDEX_FILE", index_str.as_str())];

    // Stage everything (tracked + untracked) into the temp index, then write a
    // tree object from it. The real index is untouched.
    run_git(workspace, &["add", "-A"], &index_env)?;
    let tree = run_git(workspace, &["write-tree"], &index_env)?;
    let _ = std::fs::remove_file(&index);

    let parent = run_git(workspace, &["rev-parse", "--verify", "HEAD"], &[]).ok();
    let message = format!("kkcode checkpoint {run_id}");
    let mut args = vec!["commit-tree", tree.as_str(), "-m", message.as_str()];
    if let Some(parent) = &parent {
        args.push("-p");
        args.push(parent.as_str());
    }
    let commit = run_git(workspace, &args, &author_env())?;
    run_git(workspace, &["update-ref", &ref_name(run_id), &commit], &[])?;
    Ok(Some(commit))
}

/// Roll the workspace back to a run's checkpoint. This is destructive: changes
/// made after the checkpoint are discarded (that is the point of a rollback).
pub fn restore(workspace: &Path, run_id: &str) -> Result<()> {
    if !is_git_repo(workspace) {
        return Err(anyhow!("workspace is not a git repository"));
    }
    let commit = run_git(
        workspace,
        &["rev-parse", "--verify", &ref_name(run_id)],
        &[],
    )
    .map_err(|_| anyhow!("no checkpoint found for run {run_id}"))?;

    // Point the index at the snapshot tree, materialize it into the working
    // tree, then remove anything created after the checkpoint.
    run_git(workspace, &["read-tree", &commit], &[])?;
    run_git(workspace, &["checkout-index", "-a", "-f"], &[])?;
    run_git(workspace, &["clean", "-fd"], &[])?;
    Ok(())
}

/// Remove a checkpoint ref once it is no longer needed.
pub fn discard(workspace: &Path, run_id: &str) -> Result<()> {
    if !is_git_repo(workspace) {
        return Ok(());
    }
    let _ = run_git(workspace, &["update-ref", "-d", &ref_name(run_id)], &[]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(workspace: &Path, args: &[&str]) {
        run_git(workspace, args, &author_env()).unwrap();
    }

    #[test]
    fn snapshot_and_rollback_restores_workspace() {
        if run_git(&std::env::current_dir().unwrap(), &["--version"], &[]).is_err() {
            return; // git not available in this environment
        }
        let temp = tempfile::tempdir().unwrap();
        let ws = temp.path();
        git(ws, &["init", "-q"]);
        std::fs::write(ws.join("keep.txt"), "original").unwrap();
        git(ws, &["add", "-A"]);
        git(ws, &["commit", "-q", "-m", "init"]);

        // Snapshot, then mutate: edit a tracked file + add an untracked one.
        let commit = create(ws, "run-1").unwrap();
        assert!(commit.is_some());
        std::fs::write(ws.join("keep.txt"), "mutated").unwrap();
        std::fs::write(ws.join("new.txt"), "agent made this").unwrap();

        restore(ws, "run-1").unwrap();

        assert_eq!(
            std::fs::read_to_string(ws.join("keep.txt")).unwrap(),
            "original"
        );
        assert!(
            !ws.join("new.txt").exists(),
            "files created after the checkpoint should be removed on rollback"
        );
    }

    #[test]
    fn create_is_noop_outside_git() {
        let temp = tempfile::tempdir().unwrap();
        assert!(create(temp.path(), "run-x").unwrap().is_none());
    }
}
