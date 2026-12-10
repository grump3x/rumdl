//! MD101 (`link-boundaries`) through the binary on a temporary workspace.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const BOUNDARY: &str = r#"
[[MD101.boundaries]]
source = ["docs/user/**"]
deny = ["specs/**"]
reason = "user docs must not reference specs"
"#;

const ENABLE: &str = "[global]\nextend-enable = [\"MD101\"]\n";

struct Run {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Run {
    /// The MD101 lines of stdout, with the path prefix `prefix` removed.
    fn md101(&self, prefix: &str) -> Vec<String> {
        let mut lines: Vec<String> = self
            .stdout
            .lines()
            .filter(|line| line.contains("[MD101]"))
            .map(|line| line.strip_prefix(prefix).unwrap_or(line).to_string())
            .collect();
        lines.sort();
        lines
    }
}

/// Runs `rumdl check --no-cache <args>` in `cwd`.
fn check(cwd: &Path, args: &[&str]) -> Run {
    rumdl(cwd, &[&["check", "--no-cache"], args].concat())
}

/// Runs `rumdl <args>` in `cwd`, with the cache in `cwd`.
fn rumdl(cwd: &Path, args: &[&str]) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_rumdl"))
        .current_dir(cwd)
        .env("RUMDL_CACHE_DIR", cwd.join(".rumdl_cache"))
        .args(args)
        .output()
        .expect("failed to execute rumdl");
    Run {
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// Writes `files` (path, content) under `root`.
fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, content) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
}

/// A temporary directory that holds the workspace `ws/`, with `.git` and
/// `.rumdl.toml` in the workspace. Returns the directory and the workspace.
fn workspace(config: &str, files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let ws = temp.path().canonicalize().unwrap().join("ws");
    fs::create_dir_all(ws.join(".git")).unwrap();
    write(&ws, &[(".rumdl.toml", config)]);
    write(&ws, files);
    (temp, ws)
}

#[test]
fn is_opt_in_and_reports_a_crossing_with_its_reason() {
    let files = [
        ("specs/sync/spec.md", "# Spec\n"),
        (
            "docs/user/install.md",
            "# Install\n\nSee [spec](../../specs/sync/spec.md).\n",
        ),
    ];

    let (_temp, ws) = workspace(BOUNDARY, &files);
    let run = check(&ws, &["."]);
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert!(run.md101("").is_empty(), "{}", run.stdout);

    let (_temp, ws) = workspace(&format!("{ENABLE}{BOUNDARY}"), &files);
    let run = check(&ws, &["."]);
    assert_eq!(run.code, Some(1), "{}{}", run.stdout, run.stderr);
    assert_eq!(
        run.md101(""),
        [
            "docs/user/install.md:3:12: [MD101] Link to 'specs/sync/spec.md' crosses boundary 'specs/**': user docs must not reference specs"
        ]
    );
    assert_eq!(run.stderr, "");
}

#[test]
fn is_quiet_when_enabled_without_boundaries() {
    let (_temp, ws) = workspace(
        ENABLE,
        &[
            ("specs/s.md", "# Spec\n"),
            ("docs/user/a.md", "# A\n\n[s](../../specs/s.md)\n"),
        ],
    );

    let run = check(&ws, &["."]);

    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert_eq!(run.stderr, "");
}

#[test]
fn globs_anchor_at_the_project_root_of_the_config() {
    // `.git` is above the config, so the project root is the parent of `ws/`.
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    let ws = root.join("ws");
    let content = "# A\n\n[s](../../specs/s.md)\n";
    write(&ws, &[("specs/s.md", "# Spec\n"), ("docs/user/a.md", content)]);

    for (source, crosses) in [("docs/user/**", false), ("ws/docs/user/**", true)] {
        write(
            &ws,
            &[(
                ".rumdl.toml",
                &format!("{ENABLE}[[MD101.boundaries]]\nsource = [\"{source}\"]\ndeny = [\"ws/specs/**\"]\n"),
            )],
        );
        let run = check(&ws, &["docs"]);
        assert_eq!(
            run.md101(""),
            if crosses {
                vec![
                    "ws/docs/user/a.md:3:5: [MD101] Link to 'ws/specs/s.md' crosses boundary 'ws/specs/**'".to_string(),
                ]
            } else {
                vec![]
            },
            "{source}"
        );
    }
}

#[cfg(unix)]
#[test]
fn gives_the_same_result_from_the_workspace_and_from_its_parent() {
    let temp = tempfile::tempdir().unwrap();
    let ws = temp.path().canonicalize().unwrap().join("ws");
    let config = format!(
        "{ENABLE}{BOUNDARY}\n[MD057]\nsearch-paths = [\"{}\"]\n",
        ws.join("specs/searched").display()
    );
    fs::create_dir_all(ws.join(".git")).unwrap();
    write(
        &ws,
        &[
            (".rumdl.toml", &config),
            ("specs/s.md", "# Spec\n"),
            ("specs/searched/found.md", "# Found\n"),
            (
                "docs/user/a.md",
                "# A\n\n[relative](../../specs/s.md)\n\n[dots](../../specs/../specs/./s.md)\n\n[alias](alias/s.md)\n\n[searched](found.md)\n",
            ),
        ],
    );
    std::os::unix::fs::symlink(ws.join("specs"), ws.join("docs/user/alias")).unwrap();
    let reason = "crosses boundary 'specs/**': user docs must not reference specs";
    let expected = [
        format!("docs/user/a.md:3:12: [MD101] Link to 'specs/s.md' {reason}"),
        format!("docs/user/a.md:5:8: [MD101] Link to 'specs/s.md' {reason}"),
        format!("docs/user/a.md:7:9: [MD101] Link to 'specs/s.md' {reason}"),
        format!("docs/user/a.md:9:12: [MD101] Link to 'specs/searched/found.md' {reason}"),
    ];

    let from_workspace = check(&ws, &["docs"]);
    let from_parent = check(ws.parent().unwrap(), &["ws/docs"]);

    assert_eq!(from_workspace.md101(""), expected, "{}", from_workspace.stderr);
    assert_eq!(from_parent.md101("ws/"), expected, "{}", from_parent.stderr);
}

/// MD057 takes a relative search path from the project root that it finds
/// from the working directory. From the parent of the workspace that is the
/// parent, so the target is missing there and MD101 skips the link.
#[test]
fn a_relative_search_path_follows_the_project_root_of_the_run() {
    let config = format!("{ENABLE}{BOUNDARY}\n[MD057]\nsearch-paths = [\"specs\"]\n");
    let (_temp, ws) = workspace(
        &config,
        &[
            ("specs/found.md", "# Found\n"),
            ("docs/user/a.md", "# A\n\n[searched](found.md)\n"),
        ],
    );

    let from_workspace = check(&ws, &["docs"]);
    let from_parent = check(ws.parent().unwrap(), &["ws/docs"]);

    assert_eq!(
        from_workspace.md101(""),
        [
            "docs/user/a.md:3:12: [MD101] Link to 'specs/found.md' crosses boundary 'specs/**': user docs must not reference specs"
        ]
    );
    assert!(from_parent.md101("ws/").is_empty(), "{}", from_parent.stdout);
}

#[test]
fn checks_comment_and_frontmatter_links_when_mdzerofiveseven_is_disabled() {
    let config = format!(
        "[global]\nextend-enable = [\"MD101\"]\ndisable = [\"MD057\"]\n{BOUNDARY}\n[MD057]\nhtml-comments = true\ncheck-frontmatter = true\n"
    );
    let (_temp, ws) = workspace(
        &config,
        &[
            ("specs/s.md", "# Spec\n"),
            ("docs/user/comment.md", "# Comment\n\n<!-- [s](../../specs/s.md) -->\n"),
            ("docs/user/front.md", "---\nrelated: ../../specs/s.md\n---\n\n# Front\n"),
        ],
    );

    let run = check(&ws, &["docs"]);

    let reason = "crosses boundary 'specs/**': user docs must not reference specs";
    assert_eq!(
        run.md101(""),
        [
            format!("docs/user/comment.md:3:10: [MD101] Link to 'specs/s.md' {reason}"),
            format!("docs/user/front.md:2:10: [MD101] Link to 'specs/s.md' {reason}"),
        ]
    );
    assert!(!run.stdout.contains("[MD057]"), "{}", run.stdout);
}

#[test]
fn reports_a_config_error_in_every_checked_file_and_applies_the_other_boundaries() {
    let config = format!("{ENABLE}{BOUNDARY}\n[[MD101.boundaries]]\nsource = [\"docs/**\"]\ndeny = [\"/abs/**\"]\n");
    let (_temp, ws) = workspace(
        &config,
        &[
            ("specs/s.md", "# Spec\n"),
            ("docs/user/a.md", "# A\n\n[s](../../specs/s.md)\n"),
            ("docs/plain.md", "# Plain\n"),
        ],
    );

    let run = check(&ws, &["docs"]);

    let error = "[MD101] [config error] boundary 2 is not applied: absolute pattern '/abs/**' (patterns are relative to the project root)";
    assert_eq!(
        run.md101(""),
        [
            format!("docs/plain.md:1:1: {error}"),
            format!("docs/user/a.md:1:1: {error}"),
            "docs/user/a.md:3:5: [MD101] Link to 'specs/s.md' crosses boundary 'specs/**': user docs must not reference specs"
                .to_string(),
        ]
    );
    assert_eq!(run.code, Some(1));
}

#[test]
fn a_per_file_ignored_source_gives_no_warning() {
    let config = format!("{ENABLE}{BOUNDARY}\n[per-file-ignores]\n\"docs/user/ignored.md\" = [\"MD101\"]\n");
    let (_temp, ws) = workspace(
        &config,
        &[
            ("specs/s.md", "# Spec\n"),
            ("docs/user/ignored.md", "# Ignored\n\n[s](../../specs/s.md)\n"),
            ("docs/user/checked.md", "# Checked\n\n[s](../../specs/s.md)\n"),
        ],
    );

    let run = check(&ws, &["docs"]);

    assert_eq!(
        run.md101(""),
        [
            "docs/user/checked.md:3:5: [MD101] Link to 'specs/s.md' crosses boundary 'specs/**': user docs must not reference specs"
        ]
    );
}

/// The same bytes inside and outside `source` share one cache entry. Until
/// MD101 has a dependency fingerprint, a warm run must not reuse it. MD057 is
/// disabled because its own fingerprint already tells the two files apart.
#[test]
fn a_warm_cache_gives_the_cold_result() {
    let content = "# A\n\n[s](../../specs/s.md)\n";
    let (_temp, ws) = workspace(
        &format!("[global]\nextend-enable = [\"MD101\"]\ndisable = [\"MD057\"]\n{BOUNDARY}"),
        &[
            ("specs/s.md", "# Spec\n"),
            ("docs/user/a.md", content),
            ("docs/dev/a.md", content),
        ],
    );
    let expected = [
        "docs/user/a.md:3:5: [MD101] Link to 'specs/s.md' crosses boundary 'specs/**': user docs must not reference specs",
    ];

    for run in 1..=3 {
        assert_eq!(rumdl(&ws, &["check", "docs"]).md101(""), expected, "run {run}");
    }
}
