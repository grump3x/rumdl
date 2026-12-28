//! MD073 `required-over-lines` through the binary on a temporary workspace.

use std::fs;
use std::process::Command;
use tempfile::TempDir;

const EMBEDDED_MARKDOWN: &str = r#"[MD073]
enabled = true
required-over-lines = 20

[code-block-tools]
enabled = true

[code-block-tools.languages.markdown]
lint = ["rumdl"]
format = ["rumdl"]
"#;

fn workspace(config: &str, content: &str) -> TempDir {
    workspace_with("reference.md", config, content)
}

fn workspace_with(file: &str, config: &str, content: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(".rumdl.toml"), config).unwrap();
    fs::write(dir.path().join(file), content).unwrap();
    dir
}

fn check(config: &str, content: &str) -> (Option<i32>, String) {
    check_in(&workspace(config, content), &[])
}

fn check_in(dir: &TempDir, options: &[&str]) -> (Option<i32>, String) {
    check_file_in(dir, "reference.md", options)
}

fn check_file_in(dir: &TempDir, file: &str, options: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rumdl"))
        .current_dir(dir.path())
        .args(["check", "--no-cache", file])
        .args(options)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), text)
}

fn document_with_late_toc(stop_marker_line: &str) -> String {
    let introduction = "Text.\n".repeat(19);
    let body = "Text.\n".repeat(13);
    format!("# Title\n\n{introduction}\n<!-- toc -->\n- [Usage](#usage)\n{stop_marker_line}\n\n## Usage\n\n{body}")
}

#[test]
fn a_long_file_with_no_markers_is_clean_without_the_option() {
    let content = format!("# Title\n\n## Usage\n\n{}", "Text.\n".repeat(146));
    assert_eq!(content.lines().count(), 150);

    let (code, output) = check("[MD073]\nenabled = true\n", &content);

    assert_eq!(code, Some(0), "{output}");
    assert!(!output.contains("MD073"), "{output}");
}

#[test]
fn both_spellings_of_the_key_set_the_limit() {
    for key in ["required-over-lines", "required_over_lines"] {
        let config = format!("[MD073]\nenabled = true\n{key} = 20\n");

        let (code, output) = check(&config, &document_with_late_toc("<!-- tocstop -->"));

        assert_eq!(code, Some(1), "{key}: {output}");
        assert!(
            output.contains("TOC ends at line 25, but must end by line 20 (required-over-lines = 20)"),
            "{key}: {output}"
        );
        assert!(!output.contains("config warning"), "{key}: {output}");
        assert!(!output.contains("Unknown option"), "{key}: {output}");
    }
}

#[test]
fn a_start_marker_with_extra_spaces_is_reported() {
    let content = format!("# Title\n\n<!--  toc  -->\n\n## Usage\n\n{}", "Text.\n".repeat(30));

    let (code, output) = check("[MD073]\nenabled = true\nrequired-over-lines = 20\n", &content);

    assert_eq!(code, Some(1), "{output}");
    assert!(
        output.contains("TOC start marker at line 3 has no `<!-- tocstop -->`"),
        "{output}"
    );
}

#[test]
fn an_inline_disable_on_the_stop_marker_accepts_a_late_toc() {
    let (code, output) = check(
        "[MD073]\nenabled = true\nrequired-over-lines = 20\n",
        &document_with_late_toc("<!-- tocstop --> <!-- rumdl-disable-line MD073 -->"),
    );

    assert_eq!(code, Some(0), "{output}");
}

#[test]
fn the_inserted_toc_is_clean_and_stable() {
    let content = format!(
        "# Title\n\nText.\n\n## Usage\n\n### Setup\n\n## License\n\n{}",
        "Text.\n".repeat(30)
    );
    assert_eq!(content.lines().count(), 40);
    let dir = workspace("[MD073]\nenabled = true\nrequired-over-lines = 20\n", &content);
    let read = || fs::read_to_string(dir.path().join("reference.md")).unwrap();

    let (code, output) = check_in(&dir, &["--fix"]);
    assert_eq!(code, Some(0), "{output}");
    let fixed = read();
    assert_eq!(
        fixed,
        content.replace(
            "## Usage\n",
            "<!-- toc -->\n- [Usage](#usage)\n  - [Setup](#setup)\n- [License](#license)\n<!-- tocstop -->\n\n## Usage\n"
        )
    );

    let (code, output) = check_in(&dir, &[]);
    assert_eq!(code, Some(0), "{output}");

    let (code, output) = check_in(&dir, &["--fix"]);
    assert_eq!(code, Some(0), "{output}");
    assert_eq!(read(), fixed);
}

#[test]
fn the_inserted_toc_is_stable_with_plus_list_markers() {
    let content = format!("# Title\n\nText.\n\n## Usage\n\n### Setup\n\n{}", "Text.\n".repeat(32));
    assert_eq!(content.lines().count(), 40);
    let dir = workspace(
        "[MD004]\nstyle = \"plus\"\n\n[MD073]\nenabled = true\nrequired-over-lines = 20\n",
        &content,
    );
    let expected = content.replace(
        "## Usage\n",
        "<!-- toc -->\n+ [Usage](#usage)\n  + [Setup](#setup)\n<!-- tocstop -->\n\n## Usage\n",
    );

    for run in 1..=2 {
        let (code, output) = check_in(&dir, &["--fix"]);

        assert_eq!(code, Some(0), "run {run}: {output}");
        assert!(!output.to_lowercase().contains("conflict"), "run {run}: {output}");
        assert_eq!(
            fs::read_to_string(dir.path().join("reference.md")).unwrap(),
            expected,
            "run {run}"
        );
    }
}

#[test]
fn markers_in_place_of_the_toc_of_another_tool_get_the_toc() {
    let content = format!(
        "# Title\n\n<!-- toc -->\n<!-- tocstop -->\n\n## Usage\n\n## License\n\n{}",
        "Text.\n".repeat(31)
    );
    let dir = workspace("[MD073]\nenabled = true\nrequired-over-lines = 20\n", &content);
    let expected = content.replace(
        "<!-- toc -->\n",
        "<!-- toc -->\n- [Usage](#usage)\n- [License](#license)\n",
    );

    for _ in 0..2 {
        let (code, output) = check_in(&dir, &["--fix"]);
        assert_eq!(code, Some(0), "{output}");
        assert_eq!(fs::read_to_string(dir.path().join("reference.md")).unwrap(), expected);
    }
}

#[test]
fn the_fix_inserts_no_toc_in_an_mdx_file() {
    // MD022 adds a blank line below `<div markdown>`.
    let config = "[global]\ndisable = [\"MD022\"]\n\n[MD073]\nenabled = true\nrequired-over-lines = 20\n";
    for start in [
        "# Title\n\n## Usage\n\n",
        "# Title\n\n<div markdown>\n## Usage\n\n</div>\n\n",
    ] {
        let content = format!("{start}{}", "Text.\n".repeat(40 - start.lines().count()));
        let dir = workspace_with("a.mdx", config, &content);

        let (_, output) = check_file_in(&dir, "a.mdx", &["--fix"]);

        assert!(!output.contains("MD073"), "{output}");
        assert_eq!(fs::read_to_string(dir.path().join("a.mdx")).unwrap(), content);
    }
}

#[test]
fn the_inserted_toc_does_not_take_a_heading_from_its_next_line_directive() {
    let content = format!(
        "# Title\n\nText.\n\n<!-- rumdl-disable-next-line MD026 -->\n## What is it!\n\n{}",
        "Text.\n".repeat(33)
    );
    assert_eq!(content.lines().count(), 40);
    let dir = workspace("[MD073]\nenabled = true\nrequired-over-lines = 20\n", &content);

    let (code, output) = check_in(&dir, &["--fix"]);

    assert_eq!(code, Some(0), "{output}");
    assert_eq!(
        fs::read_to_string(dir.path().join("reference.md")).unwrap(),
        content.replace(
            "<!-- rumdl",
            "<!-- toc -->\n- [What is it!](#what-is-it)\n<!-- tocstop -->\n\n<!-- rumdl"
        )
    );
}

fn document_with_example(example: &str) -> String {
    format!("# Title\n\n<!-- toc -->\n- [Usage](#usage)\n<!-- tocstop -->\n\n## Usage\n\n```markdown\n{example}```\n")
}

#[test]
fn a_long_markdown_example_needs_no_toc() {
    let text = "Text.\n".repeat(23);
    for example in [
        format!("## Example\n\n{text}"),
        // An inline option makes rumdl build the rule again from the configuration.
        format!("<!-- rumdl-configure-file {{\"MD073\":{{\"min-level\":2}}}} -->\n\n## Example\n\n{text}"),
    ] {
        let content = document_with_example(&example);
        for lint_only in [true, false] {
            let config = if lint_only {
                EMBEDDED_MARKDOWN.replace("format = [\"rumdl\"]\n", "")
            } else {
                EMBEDDED_MARKDOWN.to_string()
            };
            let dir = workspace(&config, &content);

            for options in [&[][..], &["--fix"][..]] {
                let (code, output) = check_in(&dir, options);
                assert_eq!(code, Some(0), "{options:?}: {output}");
                assert!(!output.contains("MD073"), "{options:?}: {output}");
            }
            assert_eq!(fs::read_to_string(dir.path().join("reference.md")).unwrap(), content);
        }
    }
}

#[test]
fn a_stale_toc_in_a_markdown_example_is_reported() {
    let content = document_with_example("<!-- toc -->\n- [Old](#old)\n<!-- tocstop -->\n\n## Example\n");

    let (code, output) = check(EMBEDDED_MARKDOWN, &content);

    assert_eq!(code, Some(1), "{output}");
    assert!(
        output.contains("Table of Contents does not match document headings"),
        "{output}"
    );
}

#[test]
fn a_long_rust_doc_comment_needs_no_toc() {
    let text = "//! Text.\n".repeat(25);
    for first_line in [
        "Module.",
        // An inline option makes rumdl build the rule again from the configuration.
        "<!-- rumdl-configure-file {\"MD073\":{\"min-level\":2}} -->",
    ] {
        let content = format!("//! {first_line}\n//!\n//! ## Usage\n//!\n{text}pub fn f() {{}}\n");
        let dir = workspace_with(
            "lib.rs",
            "[MD073]\nenabled = true\nrequired-over-lines = 20\n",
            &content,
        );

        for options in [&[][..], &["--fix"][..]] {
            let (code, output) = check_file_in(&dir, "lib.rs", options);
            assert_eq!(code, Some(0), "{options:?}: {output}");
            assert!(!output.contains("MD073"), "{options:?}: {output}");
        }
        assert_eq!(fs::read_to_string(dir.path().join("lib.rs")).unwrap(), content);
    }
}
