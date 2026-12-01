# 문형과 용례 비교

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
