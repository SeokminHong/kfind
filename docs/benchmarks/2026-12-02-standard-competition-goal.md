# 표준 한국어 경쟁 분석 검증 기록

시작 기준은 b0a6cdff1607e8b739f928eeebb824ef90ab9491이다.

## 기준선과 개발 기록

| 작업 | 확인 근거 |
| --- | --- |
| Gold 검증 모드 | #1278에서 기존 차이의 정확한 범위와 실행 옵션 확인 |
| UD 개발 투영 | #1279에서 Kaist 2,066문장 투영, 수작업 주석으로 변환 범위 점검 |
| 수작업 주석 | #1280에서 Kaist·PUD 40문장과 195개 어절 역할 고정 |
| 합성 명사 조사 경로 | #1281에서 새 Kaist 22문장의 후보 포함률 85/109 → 96/109 |
| 의문절 조사 연쇄 | 검색 작업 20건에서 전체 범위 적중 9 → 20, 고정 71,941행 동일 |
| Kaist 평가 보존 분할 | 개발 문서와 겹치지 않는 17문서에서 40문장과 필수 관계 86개 고정 |

[원천 변환](2026-12-02-ud-local-structure-projection.md) ·
[수작업 주석](2026-12-02-local-structure-annotation-pilot.md) ·
[합성 명사 경로](2026-12-02-compound-case-paths.md) ·
[제품 검색 범위](2026-12-02-interrogative-clause-particles.md) ·
[국소 구조 보존 분할](2026-12-02-local-structure-source-reserve.md)

## Gold 검증

| 기준 revision | 기본 실행 종료 코드 | 사례표 적용 종료 코드 |
| --- | ---: | ---: |
| dcab420e0f67720aaad798599e3f4e7ef9795ddd | 1 | 0 |
| b0a6cdff1607e8b739f928eeebb824ef90ab9491 | 1 | 0 |

두 revision에서 기본 gold 927건 중 raw 차이 11건이 관측됐다.
기본 실행에서 실패한 기본 gold는 `ha:하다:해가며` 한 건이다.
`일을 해가며 배운다.`의 동사 `하다` Smart 검사는 문장 전체에서
미반환(`[]`)을 기대한다. 실제 전체 반환은 UTF-8 바이트 `[7..16]`
(`해가며`)이다. 사례표의 원문, 질의, 품사, 검색 모드, 미반환 기대와
전체 반환이 일치하며, 이 조건으로 기록된 기본 gold 차이는 한 건이다.
UD 5,822검사의 raw 차이 680건과 계약 차이 656건도 두 revision에서
같았고, 사례표 적용 실행은 656건을 모두 기록된 차이로 확인했다.
Walk/hang 검사는 두 모드에서 기존 범위를 충족했다.

`해가며`는 본용언 `하다`의 연결형 `해`와 보조 동사 `가다`의 결합이다.
한국어기초사전의 `-여 가다` 항목에 `해 가며`가 예문으로 실려 있고,
한글 맞춤법 제47항은 이 연결 어미를 쓴 단일 본용언 뒤에서 보조 용언을
붙여 쓰는 것도 허용한다. 검색 범위는 기존 Smart 계약에 부합한다.
#1238의 사례표에 이미 같은 원문과 반환이 기록되어 있다.
[한국어기초사전 용례](https://krdict.korean.go.kr/kor/dicSearch/SearchView?ParaWordNo=72246) ·
[국립국어원 제47항 해설](https://www.korean.go.kr/front/onlineQna/onlineQnaView.do?mn_id=216&pageIndex=1&qna_seq=313140) ·
[등록된 사례표](2026-12-01-competition-proof-residual.tsv)

#1268에서 통과를 기록한 실행은 release의 `verify-gold`에 full POS
사전, compact 성분 리소스와 `--reviewed-differences` 사례표를
전달했다. 당시 검증 로그에도 해당 추가 반환 한 건이 기록되어 있다.
#1277의 기본 실행과 사례표 적용 로그는 이번 b0a6cdff 재실행 결과와
각각 바이트 단위로 같다.

```sh
cargo build --release --locked -p kfind-testkit --bin verify-gold
target/release/verify-gold "$full_pos" "$component"
target/release/verify-gold "$full_pos" "$component" \
  --reviewed-differences docs/benchmarks/2026-12-01-competition-proof-residual.tsv
```

리소스 SHA-256은 full POS
`83dbefd455b04d9e8a00e059f34711ec6e31cfb9dcf4f48a72f27c12654a94d0`,
compact 성분
`272834e6dde1719ead389f7d0e7fe606961b41cbbe8945120e9bd965dfe1af01`이다.
