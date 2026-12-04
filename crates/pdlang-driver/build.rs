//! Names the commit the driver is built from, for `pdlang --version` (docs/CLI.md): sets
//! `PDLANG_BUILD_COMMIT` to `<12 hex digits>` or `<12 hex digits>, dirty`, or to the empty string when
//! no commit is known.
//!
//! The commit comes from `PDLANG_COMMIT` (and `PDLANG_COMMIT_DIRTY=1` for a tree with uncommitted
//! changes) when it is set: `ci/container.sh` sets both from the host's git, which works where git in
//! the container cannot read a linked worktree's metadata. Without it, from `git` run in the crate's
//! directory; a build with neither (a source tarball, no git installed) still builds, with no commit.

use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=PDLANG_COMMIT");
    println!("cargo:rerun-if-env-changed=PDLANG_COMMIT_DIRTY");
    let env_commit = std::env::var("PDLANG_COMMIT").ok();
    let env_dirty = std::env::var("PDLANG_COMMIT_DIRTY").ok();
    let from_git = if env_commit.as_deref().is_none_or(str::is_empty) {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".to_string());
        git_commit(Path::new(&dir))
    } else {
        None
    };
    println!(
        "cargo:rustc-env=PDLANG_BUILD_COMMIT={}",
        describe(env_commit.as_deref(), env_dirty.as_deref(), from_git)
    );
}

/// `git` in `dir`, its output trimmed; `None` when it cannot run or fails.
fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The commit `HEAD` names and whether a tracked file differs from it; also asks cargo to run this
/// script again when `HEAD`, the branch it is on or the index moves.
fn git_commit(dir: &Path) -> Option<(String, bool)> {
    let commit = git(dir, &["rev-parse", "HEAD"]).filter(|c| !c.is_empty())?;
    let mut watched = vec!["HEAD".to_string(), "index".to_string()];
    if let Some(r) = git(dir, &["symbolic-ref", "-q", "HEAD"]) {
        watched.push(r);
    }
    for w in watched {
        if let Some(p) = git(
            dir,
            &["rev-parse", "--path-format=absolute", "--git-path", &w],
        ) {
            println!("cargo:rerun-if-changed={}", p);
        }
    }
    let dirty =
        git(dir, &["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty());
    Some((commit, dirty))
}

/// The commit text: the environment's commit when set, else git's; its first 12 characters, then
/// `, dirty` for a tree with uncommitted changes; empty when neither names one.
pub(crate) fn describe(
    env_commit: Option<&str>,
    env_dirty: Option<&str>,
    from_git: Option<(String, bool)>,
) -> String {
    let (commit, dirty) = match env_commit.map(str::trim).filter(|c| !c.is_empty()) {
        Some(c) => (c.to_string(), env_dirty == Some("1")),
        None => match from_git {
            Some(g) => g,
            None => return String::new(),
        },
    };
    let short: String = commit.chars().take(12).collect();
    if dirty {
        format!("{}, dirty", short)
    } else {
        short
    }
}
