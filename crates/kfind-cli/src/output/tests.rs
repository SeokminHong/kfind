use std::io::{self, Write};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use clap::Parser;
use kfind_morph::RuleId;
use kfind_query::{
    CompileOptions, LexiconQueryAnalyzer, Lexicons, Origin, PhraseMatch, QueryPlan, VerifiedSpan,
    compile_query,
};
use kfind_search::{FileSearchResult, SearchLine, SearchLineKind, SearchRecord};
use serde_json::Value;

use super::*;
use crate::Args;

fn query_plan() -> QueryPlan {
    let lexicons = Arc::new(Lexicons::embedded().unwrap());
    let analyzer = LexiconQueryAnalyzer::new(lexicons);
    compile_query("걷다", &CompileOptions::default(), &analyzer).unwrap()
}

fn matched_span(range: Range<usize>) -> PhraseMatch {
    PhraseMatch {
        span: range.clone(),
        atoms: vec![VerifiedSpan {
            core: range.start..range.start + "걸".len(),
            token: range,
            origins: vec![Origin {
                analysis_index: 0,
                rule_path: vec![RuleId::from("lexical.d-to-l")],
            }],
        }],
    }
}

fn match_line(line_number: u64, bytes: &[u8]) -> SearchLine {
    let start = std::str::from_utf8(bytes)
        .ok()
        .and_then(|text| text.find("걸어"))
        .expect("test line contains a UTF-8 match");
    SearchLine {
        kind: SearchLineKind::Match,
        line_number: Some(line_number),
        absolute_byte_offset: 0,
        source: bytes.to_vec().into(),
        matches: vec![matched_span(start..start + "걸어".len())],
        query_atom_indices: Vec::new(),
        atom_fragments: Vec::new(),
        evidence: Vec::new(),
    }
}

fn result(records: Vec<SearchRecord>, matching_lines: u64) -> FileSearchResult {
    FileSearchResult {
        path: PathBuf::from("sample.txt"),
        records,
        matching_lines,
        matched_spans: Some(matching_lines),
        binary_byte_offset: None,
        progress: Default::default(),
    }
}

#[test]
fn standard_output_supports_prefixes_columns_context_and_safe_text() {
    let records = vec![
        SearchRecord::Line(SearchLine {
            kind: SearchLineKind::BeforeContext,
            line_number: Some(1),
            absolute_byte_offset: 0,
            source: b"before\x1b\t\n".to_vec().into(),
            matches: Vec::new(),
            query_atom_indices: Vec::new(),
            atom_fragments: Vec::new(),
            evidence: Vec::new(),
        }),
        SearchRecord::ContextBreak,
        SearchRecord::Line(match_line(3, "길을 걸어 갔다.\n".as_bytes())),
    ];
    let options = OutputOptions {
        filename: FilenameMode::Always,
        line_number: true,
        column: true,
        ..OutputOptions::default()
    };
    let mut output = OutputWriter::new(Vec::new(), options);

    output
        .write_file(&result(records, 1), &query_plan())
        .unwrap();
    let text = String::from_utf8(output.into_inner()).unwrap();

    assert_eq!(
        text,
        "sample.txt-1- before\\u{001B}\\t\n--\nsample.txt:3:4: 길을 걸어 갔다.\n"
    );
}

#[test]
fn color_highlights_token_spans_only() {
    let records = vec![SearchRecord::Line(match_line(
        1,
        "길을 걸어 갔다.\n".as_bytes(),
    ))];
    let options = OutputOptions {
        color: ResolvedColor::Enabled,
        ..OutputOptions::default()
    };
    let mut output = OutputWriter::new(Vec::new(), options);

    output
        .write_file(&result(records, 1), &query_plan())
        .unwrap();

    assert_eq!(
        String::from_utf8(output.into_inner()).unwrap(),
        "길을 \x1b[1;31m걸어\x1b[0m 갔다.\n"
    );
}

#[test]
fn json_match_batches_preserve_record_bytes_and_drop_unfinished_input() {
    let plan = query_plan();
    let options = OutputOptions {
        mode: OutputMode::JsonLines,
        column: true,
        ..OutputOptions::default()
    };
    let path = PathBuf::from("sample.txt");
    let text = "🙂 걸어 걸어\r\n";
    let mut full = match_line(2, text.as_bytes());
    let last = text.rfind("걸어").unwrap();
    full.matches.push(matched_span(last..last + "걸어".len()));
    let mut reference = OutputWriter::new(Vec::new(), options);
    reference
        .write_record(&path, &SearchRecord::Line(full.clone()), &plan)
        .unwrap();

    let partial = SearchRecord::MatchBatch(match_line(2, &text.as_bytes()[..last]));
    let mut streamed = OutputWriter::new(Vec::new(), options);
    streamed.write_record(&path, &partial, &plan).unwrap();
    streamed.discard_open_line();
    streamed.write_record(&path, &partial, &plan).unwrap();
    full.matches.remove(0);
    streamed
        .write_record(&path, &SearchRecord::Line(full), &plan)
        .unwrap();
    assert_eq!(streamed.into_inner(), reference.into_inner());
}

#[test]
fn text_match_batches_merge_touching_colors_and_keep_explanation_indices() {
    let plan = query_plan();
    let path = PathBuf::from("sample.txt");
    let options = OutputOptions {
        color: ResolvedColor::Enabled,
        column: true,
        explain_match: true,
        ..OutputOptions::default()
    };
    let text = "🙂 걸어걸어\n";
    let mut full = match_line(2, text.as_bytes());
    let last = text.rfind("걸어").unwrap();
    full.matches.push(matched_span(last..last + "걸어".len()));
    let mut reference = OutputWriter::new(Vec::new(), options);
    reference
        .write_record(&path, &SearchRecord::Line(full.clone()), &plan)
        .unwrap();

    let partial = SearchRecord::MatchBatch(match_line(2, &text.as_bytes()[..last]));
    let mut streamed = OutputWriter::new(Vec::new(), options);
    streamed.write_record(&path, &partial, &plan).unwrap();
    full.matches.remove(0);
    streamed
        .write_record(&path, &SearchRecord::Line(full), &plan)
        .unwrap();
    assert_eq!(streamed.into_inner(), reference.into_inner());
}

#[test]
fn count_means_matching_lines_and_files_mode_filters_non_matches() {
    let plan = query_plan();
    let count_options = OutputOptions {
        mode: OutputMode::Count,
        filename: FilenameMode::Always,
        ..OutputOptions::default()
    };
    let mut count = OutputWriter::new(Vec::new(), count_options);
    count.write_file(&result(Vec::new(), 7), &plan).unwrap();
    assert_eq!(count.into_inner(), b"sample.txt:7\n");

    let file_options = OutputOptions {
        mode: OutputMode::FilesWithMatches,
        ..OutputOptions::default()
    };
    let mut files = OutputWriter::new(Vec::new(), file_options);
    files.write_file(&result(Vec::new(), 0), &plan).unwrap();
    files.write_file(&result(Vec::new(), 1), &plan).unwrap();
    assert_eq!(files.into_inner(), b"sample.txt\n");
}

#[test]
fn json_preserves_offsets_origins_and_escapes_controls() {
    let mut matched = match_line(3, "길을 걸어\u{1b} 갔다.\n".as_bytes());
    matched.absolute_byte_offset = 28;
    let records = vec![SearchRecord::Line(matched)];
    let options = OutputOptions {
        mode: OutputMode::JsonLines,
        column: true,
        ..OutputOptions::default()
    };
    let mut output = OutputWriter::new(Vec::new(), options);
    output
        .write_file(&result(records, 1), &query_plan())
        .unwrap();
    let bytes = output.into_inner();
    let raw = std::str::from_utf8(&bytes).unwrap();

    assert!(raw.contains("\\u001b"));
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["type"], "match");
    assert_eq!(value["column"], 4);
    assert_eq!(value["offset_unit"], "utf8-bytes");
    assert_eq!(value["absolute_byte_offset"], 28);
    assert_eq!(value["spans"][0]["surface"], "걸어");
    assert_eq!(value["spans"][0]["origins"][0]["lemma"], "걷다");
    assert_eq!(
        value["spans"][0]["origins"][0]["rules"][0],
        "lexical.d-to-l"
    );
}

#[test]
fn json_uses_base64_for_non_utf8_text() {
    let records = vec![SearchRecord::Line(SearchLine {
        kind: SearchLineKind::Match,
        line_number: Some(1),
        absolute_byte_offset: 0,
        source: b"\xff\x1b\n".to_vec().into(),
        matches: Vec::new(),
        query_atom_indices: Vec::new(),
        atom_fragments: Vec::new(),
        evidence: Vec::new(),
    })];
    let options = OutputOptions {
        mode: OutputMode::JsonLines,
        ..OutputOptions::default()
    };
    let mut output = OutputWriter::new(Vec::new(), options);

    output
        .write_file(&result(records, 1), &query_plan())
        .unwrap();
    let value: Value = serde_json::from_slice(&output.into_inner()).unwrap();

    assert!(value["text"].is_null());
    assert_eq!(value["text_base64"], "/xs=");
    assert_eq!(value["encoding"], "bytes");
    assert_eq!(value["offset_unit"], "bytes");
}

#[cfg(unix)]
#[test]
fn non_utf8_paths_are_safe_in_text_and_lossless_in_json() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let mut non_utf8 = result(Vec::new(), 2);
    non_utf8.path = PathBuf::from(OsString::from_vec(b"bad\xff.txt".to_vec()));
    let plan = query_plan();

    let mut text = OutputWriter::new(
        Vec::new(),
        OutputOptions {
            mode: OutputMode::Count,
            filename: FilenameMode::Always,
            ..OutputOptions::default()
        },
    );
    text.write_file(&non_utf8, &plan).unwrap();
    assert_eq!(text.into_inner(), b"bad\\xFF.txt:2\n");

    non_utf8.records = vec![SearchRecord::ContextBreak];
    let mut json = OutputWriter::new(
        Vec::new(),
        OutputOptions {
            mode: OutputMode::JsonLines,
            ..OutputOptions::default()
        },
    );
    json.write_file(&non_utf8, &plan).unwrap();
    let value: Value = serde_json::from_slice(&json.into_inner()).unwrap();
    assert!(value["path"].is_null());
    assert_eq!(value["path_base64"], "YmFk/y50eHQ=");
    assert_eq!(value["path_encoding"], "bytes");
}

#[test]
fn explain_outputs_show_the_plan_and_match_provenance() {
    let plan = query_plan();
    let mut query = OutputWriter::new(Vec::new(), OutputOptions::default());
    query.write_query_plan(&plan).unwrap();
    let query = String::from_utf8(query.into_inner()).unwrap();
    assert!(query.contains("query: 걷다"));
    assert!(query.contains("composition: phrase"));
    assert!(query.contains("alternation: d-to-l"));
    assert!(query.contains("  programs:"));
    assert!(query.contains("  consumption_states:"));
    assert!(query.contains("normalization: nfc"));
    assert!(query.contains("estimated_matcher_bytes:"));

    let records = vec![SearchRecord::Line(match_line(1, "걸어\n".as_bytes()))];
    let mut matched = OutputWriter::new(
        Vec::new(),
        OutputOptions {
            explain_match: true,
            ..OutputOptions::default()
        },
    );
    matched.write_file(&result(records, 1), &plan).unwrap();
    let matched = String::from_utf8(matched.into_inner()).unwrap();
    assert!(matched.contains("generated_from: 걷다"));
    assert!(matched.contains("- lexical.d-to-l"));
}

#[test]
fn explain_disjunction_reports_composition_without_phrase_gap() {
    let lexicons = Arc::new(Lexicons::embedded().unwrap());
    let analyzer = LexiconQueryAnalyzer::new(lexicons);
    let plan = compile_query("lit:alpha|lit:beta", &CompileOptions::default(), &analyzer).unwrap();
    let mut output = OutputWriter::new(Vec::new(), OutputOptions::default());

    output.write_query_plan(&plan).unwrap();

    let output = String::from_utf8(output.into_inner()).unwrap();
    assert!(output.contains("composition: disjunction"));
    assert!(!output.contains("max_gap:"));
}

#[test]
fn explain_query_reports_each_full_pos_status() {
    let plan = query_plan();
    let candidates = [
        PathBuf::from("first/missing/lexicon.bin"),
        PathBuf::from("second/missing/lexicon.bin"),
    ];
    let preview = FullPosStatus::Preview {
        candidate_paths: candidates.clone().into(),
    };
    let mut output = OutputWriter::new(Vec::new(), OutputOptions::default());
    output
        .write_query_plan_with_full_pos(&plan, &preview)
        .unwrap();
    let text = String::from_utf8(output.into_inner()).unwrap();

    assert!(text.contains("status: preview (core lexicon only)"));
    let first = text.find("first/missing/lexicon.bin").unwrap();
    let second = text.find("second/missing/lexicon.bin").unwrap();
    assert!(first < second);

    let loaded = FullPosStatus::Loaded {
        path: PathBuf::from("share/kfind/lexicon.bin"),
    };
    let mut output = OutputWriter::new(Vec::new(), OutputOptions::default());
    output
        .write_query_plan_with_full_pos(&plan, &loaded)
        .unwrap();
    let text = String::from_utf8(output.into_inner()).unwrap();
    assert!(text.contains("status: loaded"));
    assert!(text.contains("path: share/kfind/lexicon.bin"));

    let mut output = OutputWriter::new(Vec::new(), OutputOptions::default());
    output
        .write_query_plan_with_full_pos(
            &plan,
            &FullPosStatus::NotRequired(FullPosNotRequiredReason::LiteralQuery),
        )
        .unwrap();
    let text = String::from_utf8(output.into_inner()).unwrap();
    assert!(text.contains("status: not required (literal query)"));

    let mut output = OutputWriter::new(Vec::new(), OutputOptions::default());
    output
        .write_query_plan_with_full_pos(
            &plan,
            &FullPosStatus::NotRequired(FullPosNotRequiredReason::EmbeddedMode),
        )
        .unwrap();
    let text = String::from_utf8(output.into_inner()).unwrap();
    assert!(text.contains("status: not required (embedded mode)"));
}

#[test]
fn explain_text_uses_the_selected_language() {
    let plan = query_plan();
    let mut query = OutputWriter::new(
        Vec::new(),
        OutputOptions {
            language: Language::Korean,
            ..OutputOptions::default()
        },
    );
    query.write_query_plan(&plan).unwrap();
    let query = String::from_utf8(query.into_inner()).unwrap();
    assert!(query.contains("쿼리: 걷다"));
    assert!(query.contains("요소[0]:"));
    assert!(query.contains("분석:"));
    assert!(query.contains("품사: 동사"));
    assert!(query.contains("정규화: nfc"));
    assert!(!query.contains("query:"));

    let records = vec![SearchRecord::Line(match_line(1, "걸어\n".as_bytes()))];
    let mut matched = OutputWriter::new(
        Vec::new(),
        OutputOptions {
            explain_match: true,
            language: Language::Korean,
            ..OutputOptions::default()
        },
    );
    matched.write_file(&result(records, 1), &plan).unwrap();
    let matched = String::from_utf8(matched.into_inner()).unwrap();
    assert!(matched.contains("생성_표제어: 걷다"));
    assert!(matched.contains("일치[0]:"));
    assert!(matched.contains("요소[0]:"));
    assert!(matched.contains("토큰: 걸어"));
    assert!(matched.contains("핵심: 걸"));
    assert!(matched.contains("규칙:"));
}

#[test]
fn json_output_is_locale_independent() {
    let plan = query_plan();
    let records = vec![SearchRecord::Line(match_line(
        3,
        "길을 걸어 갔다.\n".as_bytes(),
    ))];
    let render = |language| {
        let mut output = OutputWriter::new(
            Vec::new(),
            OutputOptions {
                mode: OutputMode::JsonLines,
                language,
                ..OutputOptions::default()
            },
        );
        output
            .write_file(&result(records.clone(), 1), &plan)
            .unwrap();
        output.into_inner()
    };

    assert_eq!(render(Language::English), render(Language::Korean));
}

#[test]
fn args_resolve_auto_color_and_filename_policy() {
    let args = Args::try_parse_from(["kfind", "걷다"]).unwrap();
    let options = OutputOptions::from_args_with_language(&args, Language::English, true, true);
    assert_eq!(options.color, ResolvedColor::Enabled);
    assert!(options.with_filename());

    let json_args = Args::try_parse_from(["kfind", "--json", "걷다"]).unwrap();
    let json_options =
        OutputOptions::from_args_with_language(&json_args, Language::English, true, false);
    assert_eq!(json_options.color, ResolvedColor::Disabled);
}

#[test]
fn spilled_source_keeps_utf8_base64_columns_and_highlights_across_reads() {
    let plan = query_plan();
    let matcher = kfind_search::SearchProgram::from(Arc::new(
        kfind_matcher::MorphMatcher::new(Arc::new(plan.clone())).unwrap(),
    ));
    let hit = "걸어";
    for valid in [true, false] {
        let mut input = vec![b'a'; 64 * 1024 - 1];
        input.push(b' ');
        input.extend_from_slice(hit.as_bytes());
        input.extend_from_slice(b" \t");
        input.resize(3 * 64 * 1024 - 1, b'x');
        input.extend_from_slice("한".as_bytes());
        if !valid {
            input.extend_from_slice(&[0xff, 0x80]);
        }
        let expected = input.clone();
        input.extend_from_slice(b"\r\n");
        let mut searchable = input.clone();
        if !valid {
            let invalid = searchable.len() - 4;
            searchable[invalid..invalid + 2].copy_from_slice(b"ab");
        }
        let mut file = kfind_search::search_reader(
            &matcher,
            PathBuf::from("source.txt"),
            searchable.as_slice(),
            kfind_search::InputOptions::default(),
        )
        .unwrap();
        if !valid {
            let mut backing = tempfile::tempfile().unwrap();
            backing.write_all(&input).unwrap();
            let SearchRecord::Line(line) = &mut file.records[0] else {
                panic!("expected a complete physical line");
            };
            line.source = kfind_search::RecordFile::from(backing).range(0, input.len());
        }
        assert_eq!(file.matched_spans, Some(1));
        let mut json = Vec::new();
        super::json::write_file(
            &mut json,
            &file,
            &plan,
            OutputOptions {
                column: true,
                ..OutputOptions::default()
            },
        )
        .unwrap();
        let value: Value = serde_json::from_slice(&json).unwrap();
        assert_eq!(value["spans"][0]["surface"], hit);
        assert_eq!(value["column"], 64 * 1024 + 1);
        if valid {
            assert_eq!(value["text"].as_str().unwrap().as_bytes(), expected);
        } else {
            use base64::Engine as _;
            assert_eq!(
                value["text_base64"],
                base64::engine::general_purpose::STANDARD.encode(&expected)
            );
        }
        let mut text = Vec::new();
        let mut output = OutputWriter::new(
            &mut text,
            OutputOptions {
                color: ResolvedColor::Enabled,
                ..OutputOptions::default()
            },
        );
        output.write_file(&file, &plan).unwrap();
        let text = std::str::from_utf8(&text).unwrap();
        assert!(text.contains(&format!(" \x1b[1;31m{hit}\x1b[0m \\t")));
        assert!(text.ends_with(if valid { "한\n" } else { "한\\xFF\\x80\n" }));
    }
}

#[test]
fn broken_pipe_is_reported_without_hiding_its_kind() {
    struct BrokenWriter(usize);

    impl Write for BrokenWriter {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            if self.0 == 0 {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"));
            }
            let consumed = self.0.min(buffer.len());
            self.0 -= consumed;
            Ok(consumed)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let file = result(
        vec![SearchRecord::Line(match_line(1, "걸어\n".as_bytes()))],
        1,
    );
    for (mode, before_close) in [(OutputMode::Count, 0), (OutputMode::JsonLines, 55)] {
        let mut output = OutputWriter::new(
            BrokenWriter(before_close),
            OutputOptions {
                mode,
                ..OutputOptions::default()
            },
        );
        let error = output.write_file(&file, &query_plan()).unwrap_err();
        assert!(error.is_broken_pipe());
    }
}
