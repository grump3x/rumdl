//! MD073 `required-over-lines` through the binary on a temporary workspace.

use std::fs;
use std::process::Command;

fn check(config: &str, content: &str) -> (Option<i32>, String) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(".rumdl.toml"), config).unwrap();
    fs::write(dir.path().join("reference.md"), content).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rumdl"))
        .current_dir(dir.path())
        .args(["check", "--no-cache", "reference.md"])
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
