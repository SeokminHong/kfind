use std::fs;
use std::io::Cursor;
use std::sync::atomic::{AtomicUsize, Ordering};

use clap::Parser;
use kfind_data::{
    MecabSourceMorphologyEntry, encode_component_resource, encode_pos_lexicon, extract_mecab_ko_dic,
};

use super::*;

static NEXT_TEMP_DIR: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let sequence = NEXT_TEMP_DIR.fetch_add(1, Ordering::Relaxed);
        let path =
            env::temp_dir().join(format!("kfind-cli-test-{}-{sequence}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, text).unwrap();
        path
    }

    fn write_bytes(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(args: Args, stdin: &[u8], stdin_is_terminal: bool) -> (ExitStatus, Vec<u8>, Vec<u8>) {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let status = run_with_io(
        &args,
        Language::English,
        stdin,
        &mut stdout,
        &mut stderr,
        stdin_is_terminal,
        false,
    )
    .unwrap();
    (status, stdout, stderr)
}

#[test]
fn piped_stdin_is_the_default_and_sets_match_exit_status() {
    let args = Args::try_parse_from(["kfind", "--embedded", "걷다"]).unwrap();

    let (status, stdout, stderr) = run(args, "길을 걸어 갔다.\n".as_bytes(), false);

    assert_eq!(status, ExitStatus::Match);
    assert_eq!(String::from_utf8(stdout).unwrap(), "길을 걸어 갔다.\n");
    assert!(stderr.is_empty());
}

#[test]
fn advanced_file_search_reports_recovered_fragments_and_verification_status() {
    let temp = TempDir::new();
    let component = encode_component_resource(
        COMPONENT_RESOURCE_SOURCE_DIGEST,
        &[
            component_entry("아니", "VCN", 0),
            component_entry("라", "EC", 0),
        ],
    )
    .unwrap();
    temp.write_bytes(COMPONENT_RESOURCE_FILE, &component);
    let path = temp.write(
        "example.rs",
        "/// 답이 아니라면 고친다.\n\n/// 🙂 답이 아니**다면** 고친다.\n",
    );
    let run_file = |query| {
        let args = Args::try_parse_from([
            "kfind",
            "--embedded",
            "--data-dir",
            temp.0.to_str().unwrap(),
            "--fuzzy",
            "--precise",
            "--comments",
            "--json",
            "--sort",
            "path",
            query,
            path.to_str().unwrap(),
        ])
        .unwrap();
        run(args, b"", false)
    };
    let (status, output, stderr) = run_file("adj:아니다");
    assert_eq!(
        status,
        ExitStatus::Match,
        "{}",
        String::from_utf8_lossy(&stderr)
    );
    let output = String::from_utf8(output).unwrap();
    let records: Vec<serde_json::Value> = output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(records.len(), 2);
    assert!(records[0]["spans"][0].get("recovered").is_none());
    assert!(records[0]["spans"][0]["precision"]["alternatives"].is_array());
    let span = &records[1]["spans"][0];
    assert_eq!(span["recovered"], true);
    assert_eq!(span["surface"], "아니**다면");
    assert_eq!(span["token_fragments"].as_array().unwrap().len(), 2);
    let edit = &span["recoveries"][0];
    assert!(span["precision"]["alternatives"].is_array());
    assert_eq!(edit["observed"], "아니다면");
    assert_eq!(edit["corrected"], "아니라면");
    assert_eq!(edit["cost"], 1);
    let source = "/// 답이 아니라면 고친다.\n\n/// 🙂 답이 아니**다면** 고친다.\n";
    let offset = source.find("다면").unwrap();
    assert_eq!(
        edit["absolute_source_edits"],
        serde_json::json!([{"start": offset, "end": offset + "다".len()}])
    );
    let (status, output, stderr) = run_file("adj:아니다 v:고치다");
    assert_eq!(
        status,
        ExitStatus::Match,
        "{}",
        String::from_utf8_lossy(&stderr)
    );
    let records: Vec<serde_json::Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(records.len(), 2);
    assert_eq!(records[1]["spans"][0]["surface"], "아니**다면");
    assert_eq!(records[1]["spans"][1]["surface"], "고친다");
    assert_eq!(records[1]["spans"][0]["recovered"], true);
}

#[test]
fn rejects_fuzzy_broad_before_search() {
    for extra in [None, Some("--precise")] {
        let args = Args::try_parse_from(
            ["kfind", "--broad", "--fuzzy"]
                .into_iter()
                .chain(extra)
                .chain(["v:걷다"]),
        )
        .unwrap();
        let mut output = Vec::new();
        let result = run_with_io(
            &args,
            Language::English,
            "길을 걸었다.".as_bytes(),
            &mut output,
            &mut Vec::new(),
            false,
            false,
        );
        assert!(matches!(
            result,
            Err(CliError::Policy(SearchPolicyError::FuzzyBroad))
        ));
        assert!(output.is_empty());
    }
}

#[test]
fn predicate_frames_are_only_loaded_for_precision_search() {
    let temp = TempDir::new();
    // A deliberately invalid frame fixture exercises the loader only on precision searches.
    let path = temp.write(PREDICATE_FRAMES_FILE, "invalid frame header");
    let arguments = [
        "kfind",
        "--embedded",
        "--data-dir",
        temp.0.to_str().unwrap(),
    ];
    let args = Args::try_parse_from(arguments.into_iter().chain(["v:걷다"])).unwrap();
    let input = "길을 걸었다.".as_bytes();
    assert_eq!(run(args, input, false).0, ExitStatus::Match);

    let args = Args::try_parse_from(arguments.into_iter().chain(["--precise", "v:걷다"])).unwrap();
    let mut output = Vec::new();
    let result = run_with_io(
        &args,
        Language::English,
        input,
        &mut output,
        &mut Vec::new(),
        false,
        false,
    );
    assert!(
        matches!(result, Err(CliError::Frames { path: invalid, source: PredicateFrameError::Schema }) if invalid == path)
    );
    assert!(output.is_empty());
}

#[test]
fn no_match_hints_preserve_results_and_exit_status() {
    let args =
        Args::try_parse_from(["kfind", "--embedded", "--explain", "no-match", "걷다"]).unwrap();
    let (status, stdout, stderr) = run(args, "대상이 없습니다.\n".as_bytes(), false);
    assert_eq!(status, ExitStatus::NoMatch);
    assert!(stdout.is_empty());
    let explanation = String::from_utf8(stderr).unwrap();
    assert!(explanation.contains("not been tested"));
    assert!(explanation.contains("--broad"));
    assert!(explanation.contains("n: or v:"));
    assert!(explanation.contains("without --embedded"));

    let args =
        Args::try_parse_from(["kfind", "--embedded", "--explain", "no-match", "걷다"]).unwrap();
    let (status, stdout, stderr) = run(args, "길을 걸어 갔다.\n".as_bytes(), false);
    assert_eq!(status, ExitStatus::Match);
    assert!(!stdout.is_empty());
    assert!(stderr.is_empty());
}

#[test]
fn no_match_hints_skip_explicit_pos_and_unsearched_inputs() {
    let args =
        Args::try_parse_from(["kfind", "--embedded", "--explain", "no-match", "v:걷다"]).unwrap();
    let (status, _, stderr) = run(args, "대상이 없습니다.\n".as_bytes(), false);
    assert_eq!(status, ExitStatus::NoMatch);
    assert!(!String::from_utf8(stderr).unwrap().contains("n: or v:"));

    let args = Args::try_parse_from([
        "kfind",
        "--embedded",
        "--literal",
        "--explain",
        "no-match",
        "걷다",
    ])
    .unwrap();
    let (status, _, stderr) = run(args, "대상이 없습니다.\n".as_bytes(), false);
    assert_eq!(status, ExitStatus::NoMatch);
    assert!(!String::from_utf8(stderr).unwrap().contains("n: or v:"));

    let temp = TempDir::new();
    let args = Args::try_parse_from([
        "kfind",
        "--embedded",
        "--explain",
        "no-match",
        "걷다",
        temp.0.to_str().unwrap(),
    ])
    .unwrap();
    let (status, _, stderr) = run(args, &[], true);
    assert_eq!(status, ExitStatus::NoMatch);
    assert!(stderr.is_empty());

    let missing = temp.0.join("missing.txt");
    let args = Args::try_parse_from([
        "kfind",
        "--embedded",
        "--explain",
        "no-match",
        "걷다",
        missing.to_str().unwrap(),
    ])
    .unwrap();
    let (status, _, stderr) = run(args, &[], true);
    assert_eq!(status, ExitStatus::Error);
    assert!(
        !String::from_utf8(stderr)
            .unwrap()
            .contains("not been tested")
    );
}

#[test]
fn no_match_hints_reject_machine_or_quiet_output() {
    for output_mode in ["--json", "--quiet"] {
        assert!(
            crate::parse::parse_args_from(
                ["kfind", "--explain", "no-match", output_mode, "걷다"],
                Language::English,
            )
            .is_err()
        );
    }
}

#[test]
fn disjunction_reports_lines_matching_either_alternative() {
    let args = Args::try_parse_from(["kfind", "--embedded", "lit:alpha | lit:beta"]).unwrap();

    let (status, stdout, stderr) = run(args, b"alpha\nnone\nbeta\n", false);

    assert_eq!(status, ExitStatus::Match);
    assert_eq!(stdout, b"alpha\nbeta\n");
    assert!(stderr.is_empty());
}

#[test]
fn grouped_alternatives_find_lines_with_different_atom_paths() {
    let args = Args::try_parse_from([
        "kfind",
        "--embedded",
        "--max-gap",
        "1",
        "--json",
        "(lit:사과 | lit:배) (lit:가격 | lit:품질)",
    ])
    .unwrap();
    let (status, stdout, stderr) = run(args, "사과 가격\n배 품질\n없음\n".as_bytes(), false);

    assert_eq!(status, ExitStatus::Match);
    assert!(stderr.is_empty());
    let records = stdout
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_slice::<serde_json::Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0]["spans"][0]["atom"], 0);
    assert_eq!(records[0]["spans"][1]["atom"], 2);
    assert_eq!(records[1]["spans"][0]["atom"], 1);
    assert_eq!(records[1]["spans"][1]["atom"], 3);
}

#[test]
fn literal_search_preserves_spacing_syntax_and_unicode_representation() {
    let needle = r#"n:("걷다" |  \'길')"#;
    let line = format!("🙂{needle}끝");
    let source = format!(
        "{}\n{}\n{line}\n",
        line.replace("  ", " "),
        line.replace("걷다", "걷다"),
    );
    let args = Args::try_parse_from(["kfind", "--literal", "--text", needle]).unwrap();
    let (status, stdout, stderr) = run(args, source.as_bytes(), false);

    assert_eq!(status, ExitStatus::Match);
    assert_eq!(stdout, format!("{line}\n").as_bytes());
    assert!(stderr.is_empty());
}

#[test]
fn a_file_without_matches_returns_one() {
    let temp = TempDir::new();
    let path = temp.write("sample.txt", "멈췄다.\n");
    let args =
        Args::try_parse_from(["kfind", "--embedded", "걷다", path.to_str().unwrap()]).unwrap();

    let (status, stdout, stderr) = run(args, &[], true);

    assert_eq!(status, ExitStatus::NoMatch);
    assert!(stdout.is_empty());
    assert!(stderr.is_empty());
}

#[test]
fn count_reports_matching_lines() {
    let temp = TempDir::new();
    let path = temp.write("sample.txt", "걸어 갔다.\n또 걸었다.\n");
    let args = Args::try_parse_from([
        "kfind",
        "--embedded",
        "--count",
        "걷다",
        path.to_str().unwrap(),
    ])
    .unwrap();

    let (status, stdout, _) = run(args, &[], true);

    assert_eq!(status, ExitStatus::Match);
    assert_eq!(stdout, b"2\n");
}

#[test]
fn search_issues_are_reported_and_return_two() {
    let temp = TempDir::new();
    let valid = temp.write("valid.txt", "걸어 갔다.\n");
    let missing = temp.0.join("missing.txt");
    let args = Args::try_parse_from([
        "kfind",
        "--embedded",
        "걷다",
        missing.to_str().unwrap(),
        valid.to_str().unwrap(),
    ])
    .unwrap();

    let (status, stdout, stderr) = run(args, &[], true);

    assert_eq!(status, ExitStatus::Error);
    assert!(String::from_utf8(stdout).unwrap().contains("걸어"));
    assert!(String::from_utf8(stderr).unwrap().contains("missing.txt"));
}

#[test]
fn search_issue_paths_and_messages_escape_control_characters() {
    let issue = kfind_search::SearchIssue {
        kind: kfind_search::SearchIssueKind::Walk,
        path: Some(PathBuf::from("bad\t\u{1b}.txt")),
        message: "ignore\nfailed\u{1b}".to_owned(),
    };
    let mut stderr = Vec::new();

    write_issue(&mut stderr, &issue, Language::English).unwrap();

    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "kfind: bad\\t\\u{001B}.txt: file traversal failed: ignore\\nfailed\\u{001B}\n"
    );
}

#[test]
fn explicit_missing_data_directory_is_an_error() {
    let temp = TempDir::new();
    let args =
        Args::try_parse_from(["kfind", "--data-dir", temp.0.to_str().unwrap(), "걷다"]).unwrap();
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();

    let error = run_with_io(
        &args,
        Language::English,
        &[][..],
        &mut stdout,
        &mut stderr,
        false,
        false,
    )
    .unwrap_err();

    assert!(matches!(error, CliError::MissingData(_)));
}

#[test]
fn data_check_validates_and_reports_both_installed_resources() {
    let temp = TempDir::new();
    temp.write_bytes(FULL_POS_FILE, &full_pos_resource());
    temp.write_bytes(COMPONENT_RESOURCE_FILE, &component_resource());
    let args = Args::try_parse_from([
        "kfind",
        "--check-data",
        "--json",
        "--data-dir",
        temp.0.to_str().unwrap(),
    ])
    .unwrap();

    let (status, stdout, stderr) = run(args, &[], true);
    let report: serde_json::Value = serde_json::from_slice(&stdout).unwrap();

    assert_eq!(status, ExitStatus::Match);
    assert_eq!(report["type"], "data-check");
    assert_eq!(report["status"], "ok");
    assert_eq!(report["kfind_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(report["full_pos"]["schema_version"], 1);
    assert_eq!(
        report["component"]["resource_version"],
        env!("CARGO_PKG_VERSION")
    );
    assert!(stderr.is_empty());
}

#[test]
fn resource_reader_rejects_oversized_files_before_parsing() {
    let temp = TempDir::new();
    let path = temp.write("resource.bin", "12345");

    let error = read_resource(&path, 4).unwrap_err();

    assert!(matches!(
        error,
        CliError::ResourceTooLarge { path: actual, limit: 4 } if actual == path
    ));
}

#[test]
fn text_resource_reader_rejects_invalid_utf8_as_a_read_error() {
    let temp = TempDir::new();
    let path = temp.write_bytes("resource.tsv", &[0xff]);

    let error = read_text_resource(&path, 4).unwrap_err();

    assert!(matches!(
        error,
        CliError::Read { source, .. } if source.kind() == io::ErrorKind::InvalidData
    ));
}

#[test]
fn literal_query_does_not_decode_full_pos_lexicon() {
    let temp = TempDir::new();
    temp.write("lexicon.bin", "not a lexicon");
    let input = temp.write("input.txt", "no match\n");
    let args = Args::try_parse_from([
        "kfind",
        "--literal",
        "--explain",
        "query",
        "--data-dir",
        temp.0.to_str().unwrap(),
        "missing",
        input.to_str().unwrap(),
    ])
    .unwrap();

    let (status, stdout, stderr) = run(args, &[], true);

    assert_eq!(status, ExitStatus::NoMatch);
    let stdout = String::from_utf8(stdout).unwrap();
    assert!(stdout.contains("status: not required (literal query)"));
    assert!(!stdout.contains("full POS lexicon unavailable"));
    assert!(stderr.is_empty());
}

#[test]
fn literal_query_does_not_resolve_the_component_resource() {
    let temp = TempDir::new();
    let input = temp.write("input.txt", "missing\n");
    let args = Args::try_parse_from([
        "kfind",
        "--literal",
        "--data-dir",
        temp.0.to_str().unwrap(),
        "missing",
        input.to_str().unwrap(),
    ])
    .unwrap();

    let (status, stdout, stderr) = run(args, &[], true);

    assert_eq!(status, ExitStatus::Match);
    assert_eq!(stdout, b"missing\n");
    assert!(stderr.is_empty());
}

#[test]
fn embedded_mode_does_not_decode_full_pos_lexicon() {
    let temp = TempDir::new();
    temp.write(FULL_POS_FILE, "not a lexicon");
    let input = temp.write("input.txt", "길을 걸었다.\n");
    let args = Args::try_parse_from([
        "kfind",
        "--embedded",
        "--broad",
        "--explain",
        "query",
        "--data-dir",
        temp.0.to_str().unwrap(),
        "v:걷다",
        input.to_str().unwrap(),
    ])
    .unwrap();

    let (status, stdout, stderr) = run(args, &[], true);

    assert_eq!(status, ExitStatus::Match);
    let stdout = String::from_utf8(stdout).unwrap();
    assert!(stdout.contains("status: not required (embedded mode)"));
    assert!(stdout.contains("길을 걸었다."));
    assert!(stderr.is_empty());
}

#[test]
fn embedded_mode_still_requires_component_evidence_for_smart_queries() {
    let temp = TempDir::new();
    let mut args = component_args(&temp, "권한");
    args.embedded = true;
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();

    let error = run_with_io(
        &args,
        Language::English,
        "사용자권한\n".as_bytes(),
        &mut stdout,
        &mut stderr,
        false,
        false,
    )
    .unwrap_err();

    assert!(matches!(error, CliError::MissingComponent(_)));
    assert!(stdout.is_empty());
}

#[test]
fn nominal_component_query_requires_the_explicit_resource() {
    let temp = TempDir::new();
    let args = component_args(&temp, "권한");
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();

    let error = run_with_io(
        &args,
        Language::English,
        "사용자권한\n".as_bytes(),
        &mut stdout,
        &mut stderr,
        false,
        false,
    )
    .unwrap_err();

    assert!(matches!(error, CliError::MissingComponent(_)));
    assert!(stdout.is_empty());
}

#[test]
fn corrupt_component_resource_fails_before_output() {
    let temp = TempDir::new();
    temp.write(COMPONENT_RESOURCE_FILE, "not a component resource");
    let args = component_args(&temp, "권한");
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();

    let error = run_with_io(
        &args,
        Language::English,
        "사용자권한\n".as_bytes(),
        &mut stdout,
        &mut stderr,
        false,
        false,
    )
    .unwrap_err();

    assert!(matches!(
        error,
        CliError::Data(DataError {
            kind,
            ..
        }) if matches!(kind.as_ref(), kfind_data::DataErrorKind::ComponentResourceCorrupt(_))
    ));
    assert!(stdout.is_empty());
}

#[test]
fn default_smart_loads_component_resource_and_keeps_supported_components() {
    let temp = TempDir::new();
    temp.write_bytes(COMPONENT_RESOURCE_FILE, &component_resource());
    let accepted_args = component_args(&temp, "권한");
    assert_eq!(
        accepted_args.compile_options().boundary,
        kfind_query::BoundaryPolicy::Smart
    );

    let accepted = run(accepted_args, "사용자권한\n".as_bytes(), false);
    assert_eq!(accepted.0, ExitStatus::Match);
    assert_eq!(accepted.1, "사용자권한\n".as_bytes());

    let component = run(component_args(&temp, "학교"), "대학교\n".as_bytes(), false);
    assert_eq!(component.0, ExitStatus::Match);
    assert_eq!(component.1, "대학교\n".as_bytes());
}

#[test]
fn search_issue_context_is_localized() {
    let issue = kfind_search::SearchIssue {
        kind: kfind_search::SearchIssueKind::Input,
        path: Some(PathBuf::from("sample.txt")),
        message: "invalid input encoding: malformed UTF-16".to_owned(),
    };
    let mut stderr = Vec::new();

    write_issue(&mut stderr, &issue, Language::Korean).unwrap();

    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "kfind: sample.txt: 입력 검색 실패: 입력 인코딩이 올바르지 않습니다: malformed UTF-16\n"
    );
}

#[test]
fn product_owned_search_issue_details_are_localized() {
    assert_eq!(
        search_issue_detail(
            "file search stream closed before completion",
            Language::Korean
        ),
        "파일 검색 stream이 완료 전에 닫혔습니다"
    );
}

#[test]
fn missing_full_pos_candidates_are_preserved_for_preview_diagnostics() {
    let temp = TempDir::new();
    let candidates = vec![temp.0.join("first.bin"), temp.0.join("second.bin")];

    let status = select_full_pos(candidates.clone());

    assert_eq!(
        status,
        FullPosStatus::Preview {
            candidate_paths: candidates.into_boxed_slice(),
        }
    );
}

#[test]
fn full_pos_selection_uses_the_first_existing_candidate() {
    let temp = TempDir::new();
    let selected = temp.write("lexicon.bin", "data");
    let candidates = vec![temp.0.join("missing.bin"), selected.clone()];

    assert_eq!(
        select_full_pos(candidates),
        FullPosStatus::Loaded { path: selected }
    );
}

#[test]
fn enriched_predicates_load_from_an_explicit_data_directory() {
    let temp = TempDir::new();
    temp.write(
        ENRICHED_PREDICATES_FILE,
        "lemma\tpos\talternation\tflags\toverrides\n가르다\tVV\tReuDoubleL\t\t\n",
    );
    let args = Args::try_parse_from(["kfind", "--data-dir", temp.0.to_str().unwrap(), "v:가르다"])
        .unwrap();

    let loaded = load_lexicons(
        &args,
        FullPosMode::Disabled(FullPosNotRequiredReason::LiteralQuery),
    )
    .unwrap();

    assert!(
        loaded
            .lexicons
            .lookup("가르다")
            .iter()
            .any(|analysis| { analysis.source == kfind_query::AnalysisSource::EnrichedLexicon })
    );
}

#[test]
fn enriched_predicates_recover_irregular_surfaces_and_mixed_regular_analysis() {
    let temp = TempDir::new();
    temp.write_bytes(FULL_POS_FILE, &full_pos_resource());
    temp.write_bytes(COMPONENT_RESOURCE_FILE, &component_resource());
    temp.write(
        ENRICHED_PREDICATES_FILE,
        concat!(
            "lemma\tpos\talternation\tflags\toverrides\n",
            "가깝다\tVA\tBToWo\t\t\n",
            "결정짓다\tVV\tDropS\t\t\n",
            "곱다\tVA\tBToWa\t\t\n",
            "곱다\tVA\tRegular\t\t\n",
            "깨닫다\tVV\tDToL\t\t\n",
            "노랗다\tVA\tDropH\t\t\n",
        ),
    );

    for (pos, query, text) in [
        ("v", "깨닫다", "그제야 진실을 깨달았다.\n"),
        ("v", "결정짓다", "한 표가 승부를 결정지었다.\n"),
        ("adj", "가깝다", "이전보다 훨씬 가까워졌다.\n"),
        ("adj", "곱다", "한복의 자태가 고와 보였다.\n"),
        ("adj", "곱다", "추위에 손이 곱아 버렸다.\n"),
        ("adj", "노랗다", "얼굴빛이 노래졌다.\n"),
    ] {
        let tagged = format!("{pos}:{query}");
        let args = Args::try_parse_from(["kfind", "--data-dir", temp.0.to_str().unwrap(), &tagged])
            .unwrap();

        let (status, stdout, stderr) = run(args, text.as_bytes(), false);

        assert_eq!(status, ExitStatus::Match, "{query} should match {text}");
        assert_eq!(stdout, text.as_bytes());
        assert!(stderr.is_empty());
    }
}

#[test]
fn auto_pos_does_not_expand_reviewed_inflected_aliases() {
    let temp = TempDir::new();
    let extraction = extract_mecab_ko_dic(
        "mecab-ko-dic.csv",
        Cursor::new(concat!(
            "그,2420,3577,8137,VV,*,F,그,*,*,*,*\n",
            "그,2420,3577,8137,VV,*,F,그,Inflect,VV,VV,긋/VV/*\n",
            "그,1,1,0,NP,*,F,그,*,*,*,*\n",
        )),
    )
    .unwrap();
    temp.write_bytes(
        FULL_POS_FILE,
        &encode_pos_lexicon(&extraction.into_pos_lexicon()).unwrap(),
    );
    temp.write_bytes(COMPONENT_RESOURCE_FILE, &component_resource());
    temp.write(
        ENRICHED_PREDICATES_FILE,
        "lemma\tpos\talternation\tflags\toverrides\n긋다\tVV\tDropS\t\t\n",
    );
    for (query, sentence, expected) in [
        ("그다", "그는 서류에 줄을 그었다.\n", ExitStatus::NoMatch),
        ("그다", "그 선수는 금메달을 땄다.\n", ExitStatus::NoMatch),
        (
            "그다",
            "내일은 지금보다 더 추울 것이다.\n",
            ExitStatus::NoMatch,
        ),
        ("그다", "거기에 열쇠를 두었다.\n", ExitStatus::NoMatch),
        ("그다", "뒤늦게 문제가 불거졌다.\n", ExitStatus::NoMatch),
        ("그", "그는 서류에 줄을 그었다.\n", ExitStatus::Match),
        ("긋다", "그는 서류에 줄을 그었다.\n", ExitStatus::Match),
    ] {
        let args =
            Args::try_parse_from(["kfind", "--data-dir", temp.0.to_str().unwrap(), query]).unwrap();
        let (status, _, stderr) = run(args, sentence.as_bytes(), false);
        assert_eq!(status, expected, "{query} in {sentence}");
        assert!(stderr.is_empty());
    }
}

#[test]
fn explicit_verb_keeps_a_user_lemma_in_a_pronoun_topic_surface() {
    let temp = TempDir::new();
    temp.write_bytes(FULL_POS_FILE, &full_pos_resource());
    let component = encode_component_resource(
        COMPONENT_RESOURCE_SOURCE_DIGEST,
        &[
            component_entry("그", "NP", 0),
            component_entry("그", "VV", 0),
            component_entry("는", "JX", 0),
            component_entry("는", "ETM", 0),
        ],
    )
    .unwrap();
    temp.write_bytes(COMPONENT_RESOURCE_FILE, &component);
    let user = temp.write(
        "user.toml",
        "[[predicate]]\nlemma = \"그다\"\npos = \"verb\"\nalternation = \"Regular\"\n",
    );
    for (boundary, user_lexicon, expected) in [
        (None, None, ExitStatus::NoMatch),
        (None, Some(user), ExitStatus::Match),
        (Some("--exact"), None, ExitStatus::Match),
        (Some("--broad"), None, ExitStatus::Match),
    ] {
        let mut args = Args::try_parse_from(
            ["kfind", "--data-dir", temp.0.to_str().unwrap()]
                .into_iter()
                .chain(boundary)
                .chain(["v:그다"]),
        )
        .unwrap();
        args.user_lexicon = user_lexicon;
        let (status, _, stderr) = run(args, "그는 새 책을 읽었다.\n".as_bytes(), false);
        assert_eq!(status, expected, "{boundary:?}");
        assert!(stderr.is_empty());
    }
}

#[test]
fn embedded_mode_skips_enriched_predicates() {
    let temp = TempDir::new();
    temp.write(
        ENRICHED_PREDICATES_FILE,
        "lemma\tpos\talternation\tflags\toverrides\n가르다\tVV\tReuDoubleL\t\t\n",
    );
    let args = Args::try_parse_from([
        "kfind",
        "--embedded",
        "--data-dir",
        temp.0.to_str().unwrap(),
        "v:가르다",
    ])
    .unwrap();

    let loaded = load_lexicons(
        &args,
        FullPosMode::Disabled(FullPosNotRequiredReason::EmbeddedMode),
    )
    .unwrap();

    assert!(loaded.lexicons.lookup("가르다").is_empty());
}

fn component_args(temp: &TempDir, query: &str) -> Args {
    temp.write_bytes(FULL_POS_FILE, &full_pos_resource());
    let tagged = format!("n:{query}");
    Args::try_parse_from(["kfind", "--data-dir", temp.0.to_str().unwrap(), &tagged]).unwrap()
}

fn full_pos_resource() -> Vec<u8> {
    let extraction = extract_mecab_ko_dic(
        "fixture.csv",
        Cursor::new("권한,1,1,0,NNG,*,T,권한,*,*,*,*\n학교,1,1,0,NNG,*,T,학교,*,*,*,*\n"),
    )
    .unwrap();
    encode_pos_lexicon(&extraction.into_pos_lexicon()).unwrap()
}

fn component_resource() -> Vec<u8> {
    let entries = [
        component_entry("사용자", "NNG", -5_000),
        component_entry("권한", "NNG", -5_000),
        component_expression_entry("사용자권한", "NNG+NNG", "사용자/NNG/*+권한/NNG/*", 5_000),
        component_entry("대", "XPN", 5_000),
        component_entry("학교", "NNG", 5_000),
        component_expression_entry("대학교", "XPN+NNG", "대/XPN/*+학교/NNG/*", -5_000),
        component_entry("깨달", "VV", -5_000),
        component_entry("결정지", "VV", -5_000),
        component_entry("가까워", "VA", -5_000),
        component_entry("고와", "VA", -5_000),
        component_entry("곱아", "VA", -5_000),
        component_entry("노래", "VA", -5_000),
    ];
    encode_component_resource(COMPONENT_RESOURCE_SOURCE_DIGEST, &entries).unwrap()
}

fn component_entry(surface: &str, pos: &str, word_cost: i32) -> MecabSourceMorphologyEntry {
    component_expression_entry(surface, pos, "*", word_cost)
}

fn component_expression_entry(
    surface: &str,
    pos: &str,
    expression: &str,
    word_cost: i32,
) -> MecabSourceMorphologyEntry {
    MecabSourceMorphologyEntry {
        surface: surface.to_owned(),
        pos: pos.to_owned(),
        left_id: 1,
        right_id: 1,
        word_cost,
        analysis_type: "*".to_owned(),
        start_pos: "*".to_owned(),
        end_pos: "*".to_owned(),
        expression: expression.to_owned(),
    }
}

#[test]
fn adjacent_tokens_do_not_exhaust_the_structural_candidate_budget() {
    let temp = TempDir::new();
    temp.write_bytes(COMPONENT_RESOURCE_FILE, &component_resource());
    for (neighbor, token, expected) in [("가", "대학교", "학교"), ("가", "대학교", "학교")]
    {
        let mut args = component_args(&temp, "학교");
        args.json = true;
        let neighbor = neighbor.repeat(31);
        let input = format!("{neighbor} {token} {neighbor}\n");
        let (status, stdout, stderr) = run(args, input.as_bytes(), false);
        assert_eq!(status, ExitStatus::Match, "{token}");
        assert!(stderr.is_empty());
        let record: serde_json::Value = serde_json::from_slice(&stdout).unwrap();
        let [matched] = record["spans"].as_array().unwrap().as_slice() else {
            panic!("expected one match for {token}");
        };
        let end = neighbor.len() + 1 + token.len();
        let expected_span = serde_json::json!({"start": end - expected.len(), "end": end});
        assert_eq!(matched["surface"], expected);
        assert_eq!(matched["core"], expected_span);
        assert_eq!(matched["token"], expected_span);
    }
}

#[test]
fn incomplete_structural_verification_is_reported_in_every_output_mode() {
    let temp = TempDir::new();
    temp.write_bytes(COMPONENT_RESOURCE_FILE, &component_resource());
    for mode in ["text", "json", "count", "files", "quiet"] {
        for suffix in ["", "\n학교"] {
            let mut args = component_args(&temp, "학교");
            args.json = mode == "json";
            args.count = mode == "count";
            args.files_with_matches = mode == "files";
            args.quiet = mode == "quiet";
            let input = format!("{} 대학교{suffix}\n", "가".repeat(70));
            let (status, stdout, stderr) = run(args, input.as_bytes(), false);
            assert_eq!(status, ExitStatus::Error, "{mode}");
            assert!(
                String::from_utf8(stderr)
                    .unwrap()
                    .lines()
                    .any(|line| line.ends_with(": partial"))
            );
            if suffix.is_empty() {
                assert!(stdout.is_empty() || mode == "count", "{mode}");
            } else if mode == "json" {
                let record: serde_json::Value = serde_json::from_slice(&stdout).unwrap();
                assert_eq!(record["type"], "match");
                assert_eq!(record["line"], 2);
            }
        }
    }
    let (_, _, stderr) = run(component_args(&temp, "학교"), "학교\n".as_bytes(), false);
    assert!(stderr.is_empty());
}

#[test]
fn structural_diagnostics_do_not_leak_between_files_or_workers() {
    let temp = TempDir::new();
    temp.write_bytes(COMPONENT_RESOURCE_FILE, &component_resource());
    temp.write("bad.txt", &format!("{} 대학교\n", "가".repeat(70)));
    temp.write("good.txt", "대학교\n");
    for threads in [1, 2] {
        let mut args = component_args(&temp, "학교");
        args.paths = vec![temp.0.join("bad.txt"), temp.0.join("good.txt")];
        args.threads = Some(threads);
        let (status, stdout, stderr) = run(args, b"", false);
        assert_eq!(status, ExitStatus::Error);
        let stderr = String::from_utf8(stderr).unwrap();
        assert_eq!(
            stderr
                .lines()
                .filter(|line| line.ends_with(": partial"))
                .count(),
            1
        );
        assert!(stderr.contains("bad.txt"));
        assert!(!stderr.contains("good.txt"));
        assert!(String::from_utf8(stdout).unwrap().contains("대학교"));
    }
}
