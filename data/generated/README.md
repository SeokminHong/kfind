# 생성 데이터

`lexicon.bin`은 검증된 품사 항목을 `kfind_data::encode_pos_lexicon`으로 encode한
릴리즈 산출물입니다. 생성된 binary는 직접 편집하지 않습니다.

어느 디렉터리에서든 `scripts/build-full-pos.sh`를 실행할 수 있습니다. script는
고정한 source를 내려받고 두 checksum을 검증한 뒤 `data/generated/full-pos`를
생성합니다. 출력에는 생성 manifest와 upstream Apache-2.0 라이선스가 포함됩니다.
`STATS.toml`은 전체 entry, 고유 표제어, 품사별 entry와 품사 충돌 표제어 수를
기록합니다.

`morphology-component-compact.sha256`은 component resource 생성물의 고정
SHA-256입니다. Resource build와 site build가 같은 값을 읽으며 실제 생성물이
달라질 때만 갱신합니다.

`scripts/build-component-resource.sh`는 MeCab-Ko 사전과 명사 역할 자료,
표준국어대사전의 접두사·접미사 분석, [별도 출처의 합성어 분석](../rules/attested-nominal-compound-components.csv)을
사용해 component resource를 생성합니다.
두 리소스 생성기는 [국립국어원 사전에 근거한 용언 품사 교정](../rules/mecab-predicate-pos-corrections.rs)을
MeCab-Ko 항목에 적용합니다.
