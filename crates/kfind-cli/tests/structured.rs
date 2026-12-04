use std::io::Write;
use std::process::{Command, Stdio};

use kfind_data::{
    COMPONENT_RESOURCE_SOURCE_DIGEST, MecabSourceMorphologyEntry, encode_component_resource,
};
use serde_json::{Value, json};

#[test]
fn markdown_text_reports_source_fragments_and_keeps_raw_literal_queries() {
    let mut file = tempfile::Builder::new().suffix(".md").tempfile().unwrap();
    let source = "앞 문단.\r\n\r\n🙂 검증**했다**.\r\n";
    file.write_all(source.as_bytes()).unwrap();
    let kfind = env!("CARGO_BIN_EXE_kfind");
    let output = Command::new(kfind)
        .args(["--embedded", "--json", "--column", "--text", "v:검증하다"])
        .arg(file.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let matched: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(matched["line"], 3);
    assert_eq!(matched["column"], 3);
    assert_eq!(matched["absolute_byte_offset"], "앞 문단.\r\n\r\n".len());
    assert_eq!(
        matched["spans"][0]["token_fragments"],
        json!([
            {"start": 5, "end": 11}, {"start": 13, "end": 19}
        ])
    );
    let literal = Command::new(kfind)
        .args(["--embedded", "--json", "--text", "--literal", "**했다**"])
        .arg(file.path())
        .output()
        .unwrap();
    assert!(literal.status.success());
    let hit: Value = serde_json::from_slice(&literal.stdout).unwrap();
    assert_eq!(hit["spans"][0]["surface"], "**했다**");
}

#[test]
fn json_uses_the_alternate_route_atom_indices_and_omits_empty_alternatives() {
    let resources = component_fixture();
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all("🙂 길을 걸었다.\n길도 걸었다.".as_bytes())
        .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_kfind"))
        .arg("--data-dir")
        .arg(resources.path())
        .args([
            "--embedded",
            "--raw",
            "--json",
            "(n:길 v:걷다) | (lit:길을 v:걷다)",
        ])
        .arg(file.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let records = serde_json::Deserializer::from_slice(&output.stdout)
        .into_iter::<Value>()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(records.len(), 2);
    let alternatives = records[0]["alternate_analyses"].as_array().unwrap();
    let [alternative] = alternatives.as_slice() else {
        panic!("expected one alternate route");
    };
    assert_eq!(alternative["range"], json!({"start": 5, "end": 21}));
    assert_eq!(alternative["spans"][0]["atom"], 2);
    assert_eq!(alternative["spans"][1]["atom"], 3);
    assert!(records[1].get("alternate_analyses").is_none());
}

#[test]
fn structured_summary_counts_physical_lines_and_stops_after_a_hit() {
    let mut file = tempfile::Builder::new().suffix(".md").tempfile().unwrap();
    file.write_all("검증**했다** 검증**하고**\r\n\r\n**검증했다**".as_bytes())
        .unwrap();
    let kfind = env!("CARGO_BIN_EXE_kfind");
    let execute = |mode: &str, query: &str| {
        Command::new(kfind)
            .args(["--embedded", "--text", mode, query])
            .arg(file.path())
            .output()
            .unwrap()
    };
    let count = execute("--count", "v:검증하다");
    assert!(count.status.success());
    assert_eq!(count.stdout, b"2\n");
    let quiet = execute("--quiet", "v:검증하다");
    assert!(quiet.status.success());
    assert!(quiet.stdout.is_empty());
    assert_eq!(execute("--quiet", "v:걷다").status.code(), Some(1));
}

#[test]
fn structured_stdin_preserves_decoded_source_context_and_line_numbers() {
    // The Smart phrase requires a component profile even when the POS lexicon is embedded.
    let resources = component_fixture();
    let mut child = Command::new(env!("CARGO_BIN_EXE_kfind"))
        .arg("--data-dir")
        .arg(resources.path())
        .args([
            "--embedded",
            "--json",
            "-C",
            "1",
            "--max-gap",
            "1",
            "--comments",
            "입력을 검증하다",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let source = "앞줄\r\n/// 입력을\r\n\t/// 검증했다.\r\n뒷줄\r\n";
    let mut encoded = vec![0xff, 0xfe];
    encoded.extend(source.encode_utf16().flat_map(u16::to_le_bytes));
    child.stdin.take().unwrap().write_all(&encoded).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(json.len(), 3);
    assert_eq!(json[0]["context_kind"], "before");
    assert_eq!(json[1]["line"], 2);
    assert_eq!(json[1]["absolute_byte_offset"], "앞줄\r\n".len());
    assert_eq!(json[1]["text"], "/// 입력을\r\n\t/// 검증했다.");
    assert_eq!(json[1]["spans"][1]["surface"], "검증했다");
    assert_eq!(json[2]["line"], 4);
    assert_eq!(json[2]["context_kind"], "after");
}

#[test]
fn precise_count_keeps_only_the_diagnostics_of_complete_source_lines() {
    let resources = component_fixture();
    let file = tempfile::NamedTempFile::new().unwrap();
    let source = "사용자가 검증할 입력 ".repeat(4_000);
    for (suffix, expected_count, expected_status, verification_limited) in [
        ("", "1\n", 2, true),
        ("\n\0", "1\n", 2, true),
        ("\0", "0\n", 1, false),
    ] {
        std::fs::write(file.path(), format!("{source}{suffix}")).unwrap();
        for fuzzy in [false, true] {
            let out = Command::new(env!("CARGO_BIN_EXE_kfind"))
                .arg("--data-dir")
                .arg(resources.path())
                .args(["--embedded", "--raw", "--count", "--precise"])
                .args(fuzzy.then_some("--fuzzy"))
                .args(["--", "v:검증하다"])
                .arg(file.path())
                .output()
                .unwrap();
            let diagnostics = String::from_utf8(out.stderr).unwrap();
            assert_eq!(out.status.code(), Some(expected_status), "{diagnostics}");
            assert_eq!(out.stdout, expected_count.as_bytes());
            assert_eq!(
                diagnostics.contains("verification-limit"),
                verification_limited
            );
        }
    }
}

#[test]
fn raw_precise_count_keeps_recovered_matches_after_a_verification_limit() {
    let resources = component_fixture();
    let source = tempfile::NamedTempFile::new().unwrap();
    let rejected_prefix = "그것이 사실이 아닌 경우 ".repeat(4_000);
    let input = format!("{rejected_prefix} 사용자가 아니다면 검증한다.");
    std::fs::write(source.path(), &input).unwrap();
    let search = |output_mode| {
        Command::new(env!("CARGO_BIN_EXE_kfind"))
            .arg("--data-dir")
            .arg(resources.path())
            .args([
                "--embedded",
                "--raw",
                "--fuzzy",
                "--precise",
                output_mode,
                "--",
                "n:사용자 adj:아니다",
            ])
            .arg(source.path())
            .output()
            .unwrap()
    };
    let count = search("--count");
    let detailed = search("--json");
    assert_eq!(count.status.code(), Some(2));
    assert_eq!(count.stdout, b"1\n");
    assert_eq!(count.status, detailed.status);
    assert_eq!(count.stderr, detailed.stderr);
    assert!(String::from_utf8_lossy(&count.stderr).contains("verification-limit"));
    let matched: Value = serde_json::from_slice(&detailed.stdout).unwrap();
    let atom = &matched["spans"][1];
    assert_eq!(atom["recoveries"][0]["observed"], "아니다면");
    assert_eq!(atom["recoveries"][0]["corrected"], "아니라면");
    let start = rejected_prefix.len() + " 사용자가 ".len();
    assert_eq!(
        atom["token"],
        json!({"start": start, "end": start + "아니다면".len()})
    );
}

fn component_fixture() -> tempfile::TempDir {
    let resources = tempfile::tempdir().unwrap();
    let component = encode_component_resource(
        COMPONENT_RESOURCE_SOURCE_DIGEST,
        &[MecabSourceMorphologyEntry {
            surface: "입력".to_owned(),
            pos: "NNG".to_owned(),
            left_id: 1,
            right_id: 1,
            word_cost: 0,
            analysis_type: "*".to_owned(),
            start_pos: "*".to_owned(),
            end_pos: "*".to_owned(),
            expression: "*".to_owned(),
        }],
    )
    .unwrap();
    std::fs::write(
        resources.path().join("morphology-component-compact.kfc"),
        component,
    )
    .unwrap();
    resources
}
