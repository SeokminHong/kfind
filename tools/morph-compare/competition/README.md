# 문형과 용례 비교

## 실제 Smart 반환의 문맥 실험

`contextual-evidence`를 켠 별도 Rust CLI와 WASM에서 실행한다.
입력 JSONL에는 작업 ID `id`, 질의 `query`, 원문 `text`, 선택적인
`pos`와 `precision`이 들어간다. 예제와 정답은 아래 명령으로 분리한다.
판정 후보 및 좌표를 정답 파일에서 가져오는 기존 비교 도구는 뒤에 설명한다.

```sh
suite=tools/morph-compare/competition
cargo build --locked --release -p kfind-cli --features contextual-evidence --bin kfind-contextual-evidence
wasm-pack build crates/kfind-wasm --target nodejs --out-dir "$wasm" --out-name kfind --release --features contextual-evidence
node "$suite/contextual-reserve.cjs" jobs "$suite/contextual-search-reserve.tsv" > "$out/jobs.jsonl"
node "$suite/contextual-reserve.cjs" gold "$suite/contextual-search-reserve.tsv" > "$out/gold.jsonl"
target/release/kfind-contextual-evidence "$full_pos" "$component" "$frames" \
  < "$out/jobs.jsonl" > "$out/native.jsonl"
node "$suite/run-contextual.cjs" "$wasm" "$full_pos" "$component" "$predicates" "$frames" \
  < "$out/jobs.jsonl" > "$out/wasm.jsonl"
node "$suite/score-contextual.cjs" "$out/jobs.jsonl" "$out/native.jsonl" "$out/wasm.jsonl" "$out/gold.jsonl"
```

두 실행에서 문형 파일 인자에 `-`를 주면 문형 자원을 열지 않고
통사 증거와 통사 정밀 판정을 사용한다. WASM에서는
`findAllWithSyntax(text, precision)`을 호출한다.

기존 207작업을 재실행할 때는 `contextual-replay.cjs`에 모드
`jobs` 또는 `gold`, 첫 문형 실험의 `automatic.jsonl`과
`targets.tsv`, 절 범위 실험의 `scope.jsonl`과 `targets.tsv`를
차례로 전달한다. 도구는 의문절·대조 보조사·부정 보조 용언
자료를 함께 읽는다. `jobs` 출력에는 위치나 정답 관계가 들어가지 않는다.
NFC·NFD와 모드를 따로 비교할 때는 각 입력의 `id`에
`:NFC:false`와 같은 접미사를 붙이고, 원문을 지정 정규화로 변환한다.

## 국소 격과 용례 비교

개발 및 pilot에는 `overt.tsv`와 `targets.tsv`를 사용한다.
보존 분할의 원문과 어절 번호는 `pos-reserve.tsv`에 함께 있다.
어절 번호는 문장부호를 제외한 원문 순서이며 첫 어절은 1이다.

저장소 root에서 release `verify-local-structure`, Node WASM,
배포 full POS, compact 성분 및 enriched predicate 자원을 준비한다.
`archive`는 고정 한국어기초사전 XML 압축 파일, `mecab`은
compact 자원의 원천 MeCab 사전 디렉터리, `out`은 산출물
디렉터리다.

~~~sh
cargo build --locked --release -p kfind-testkit --bin verify-local-structure
export PYTHONPATH=tools/nikl-lexicon:tools/nikl-lexicon/python
src=tools/morph-compare/competition
python3 tools/nikl-lexicon/predicate_frames.py export "$archive" > "$out/frames.tsv"
cut -f1-2,4- "$src/pos-reserve.tsv" > "$out/cases.tsv"
tail -n+2 "$src/pos-reserve.tsv" | cut -f1,3 > "$out/targets.tsv"
awk -F '\t' 'BEGIN {OFS="\t"; print "id","edges","alternative_edges","roles","text"}
    NR>1 {print $1,"","","",$6}' "$out/cases.tsv" > "$out/inventory-input.tsv"
runner=target/release/verify-local-structure
"$runner" "$component" "$out/inventory-input.tsv" > "$out/inventory.tsv"
python3 "$src/compare.py" "$out/frames.tsv" "$out/cases.tsv" > "$out/manual.jsonl"
python3 "$src/automatic.py" "$out/frames.tsv" "$out/cases.tsv" "$out/targets.tsv" \
    "$out/inventory.tsv" > "$out/automatic.jsonl"
python3 "$src/semantic.py" "$archive" "$out/cases.tsv" "$out/targets.tsv" \
    "$mecab/NNG.csv" > "$out/semantic.jsonl"
python3 "$src/semantic.py" "$archive" "$out/cases.tsv" "$out/targets.tsv" \
    "$mecab/NNG.csv" --examples > "$out/examples.jsonl"
node "$src/locate-examples.cjs" "$wasm" "$full_pos" "$component" "$predicates" \
    "$out/examples.jsonl" > "$out/examples-located.jsonl"
{ printf 'id\tedges\talternative_edges\troles\ttext\n'
    jq -r '[.id,"","","",.text]|@tsv' "$out/examples-located.jsonl"
} > "$out/examples-input.tsv"
"$runner" "$component" "$out/examples-input.tsv" --projected-inventory > "$out/examples-observed.tsv"
python3 "$src/grounded-semantic.py" "$out/cases.tsv" "$out/targets.tsv" "$out/inventory.tsv" \
    "$out/examples-located.jsonl" "$out/examples-observed.tsv" > "$out/grounded.jsonl"
python3 "$src/combine.py" "$out/manual.jsonl" "$out/semantic.jsonl" "$out/automatic.jsonl" \
    characters > "$out/combined.jsonl"
node "$src/search.cjs" "$wasm" "$full_pos" "$component" "$predicates" \
    "$out/combined.jsonl" "$out/targets.tsv" > "$out/search.jsonl"
~~~

`combine.py`의 마지막 인자는 `characters`, `lemmas`, `categories`
또는 직접 귀속 용례의 `core`다. `search.cjs`에 수작업 문형,
자동 문형 또는 결합 정책의 출력을 전달하면 원문마다 각 정책의
실제 전체 반환과 확인된 표적을 JSONL에 기록한다. 표적 이외 반환이
발견되면 주석이 필요하다는 오류가 발생한다.

## 같은 표제어와 품사의 뜻풀이 대조

`sense-development.tsv`와 `sense-lexical-reserve.tsv`를
각각 실행한다. `mecab`은 고정 MeCab 원천을 푼 경로다.
용례와 정답의 표적은 어절 번호와 사전 원천 항목 ID로 연결한다.
앞 절과 같은 리소스 및 환경에서 `fixture`에 한 분할 경로를 준다.

~~~sh
python3 "$src/same_lemma.py" "$archive" "$mecab" "$fixture" > "$out/simple.jsonl"
python3 "$src/grounded_senses.py" examples "$archive" "$fixture" > "$out/sources.jsonl"
node "$src/locate-examples.cjs" "$wasm" "$full_pos" "$component" "$predicates" \
    "$out/sources.jsonl" > "$out/source-spans.jsonl"
{
    printf 'id\tedges\talternative_edges\troles\ttext\n'
    jq -r '[.id,"","","",.text]|@tsv' "$out/source-spans.jsonl"
} > "$out/source-structure.tsv"
awk -F '\t' 'BEGIN{OFS="\t";print "id","edges","alternative_edges","roles","text"} \
    NR>1{print $1,"","","",$7}' "$fixture" > "$out/target-structure.tsv"
"$runner" "$component" "$out/source-structure.tsv" --projected-inventory > "$out/usage-observed.tsv"
"$runner" "$component" "$out/target-structure.tsv" > "$out/target-observed.tsv"
python3 "$src/grounded_senses.py" score "$mecab" "$fixture" "$out/target-observed.tsv" \
    "$out/source-spans.jsonl" "$out/usage-observed.tsv" > "$out/grounded.jsonl"
~~~
