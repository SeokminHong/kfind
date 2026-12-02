# 한국어 형태 분석과 전문 검색 기술 조사

조사일은 2026년 12월 2일입니다. 표의 실행 상태는 Apple arm64 환경의
설치 또는 구성별 확인 범위입니다. 서버 제품의 추천 설정과 엔진의
기본 분석기가 제공하는 검색 의미는 별도입니다.

## 형태 분석기

| 구현 | 안정 버전과 모델·사전 | 라이선스·실행 환경 | 검색 어댑터와 조사 결과 |
| --- | --- | --- | --- |
| [Kiwi](https://github.com/bab2min/Kiwi/releases), [kiwipiepy](https://pypi.org/project/kiwipiepy/) | C++ 0.25.0, Python 0.25.1, `kiwipiepy_model` 0.25.0. 이전 Python 0.23.2, 모델 0.23.0 | Apache-2.0 코드. C++·Python, C API, Java, Android, C#, WASM 배포 | Python 최신·이전 설치 확인. 기본 1-best의 표제어·품사와 원문 좌표 사용. 교정·spacing API와 다른 바인딩은 공통 엔진을 공유하며 별도 호출 비용에 해당 |
| [MeCab-ko Python](https://pypi.org/project/mecab-ko/) | 1.0.3, `mecab-ko-dic` 1.0.0. 종전 1.0.2 | Python 바인딩 BSD, ko-dic Apache-2.0. Python 네이티브 wheel 및 원시 C++ | 최신 설치·실행. 활용형 분석 표현을 분해하고, 분해된 토큰은 native 분석에서 공유하는 원문 범위에 돌려놓음. 이전 wheel은 CPython 3.12 환경에서 사용 |
| [Lindera](https://crates.io/crates/lindera/7.3.0) | 7.3.0, `lindera-ko-dic` 7.3.0. 종전 4.0.0 | MIT 코드, 내장 ko-dic은 별도 사전 고지. Rust 및 Python·WASM 바인딩 | 최신 Rust `Segmenter` Normal과 내장 사전 실행. 한국어 공백 비용과 필터 변화가 있어 MeCab-ko와 별도 분석기로 유지 |
| [Rust MeCab-ko](https://crates.io/crates/mecab-ko/0.7.2) | 0.7.2, 별도 MeCab-ko 사전 또는 변환한 Rust용 사전 | [프로젝트 라이선스와 환경](https://github.com/hephaex/mecab-ko). Rust, Python·Node·WASM 경로 제공 | 같은 이름의 Python 바인딩과 별개 구현. 최신 등록과 사전 변환 경로 확인. 독립 실행 비교 미수록 |
| [KOMORAN](https://github.com/shineware/KOMORAN), [PyKomoran](https://pypi.org/project/PyKomoran/) | JVM 3.3.9 FULL, PyKomoran 0.1.6 배포물의 JAR SHA 고정 | Apache-2.0. Java JVM, Python bridge | 공식 FULL 모델 실행. UTF-16 offset을 원문 UTF-8 범위로 변환. 원문 폭이 0인 형태는 범위 결과에서 제외하고 개수 기록 |
| [Garu](https://github.com/ongjin/garu/releases/tag/v0.15.3) | `garu-ko` 0.15.3, 동봉 `base.gmdl`. 12월 2일 릴리스 | Apache-2.0 코드, [데이터별 고지](https://github.com/ongjin/garu/blob/main/NOTICE). Node·브라우저 WASM | 새 비교 대상. 기본 1-best Sejong POS와 코드포인트 좌표. MiniSearch·Orama 공식 연결도 제공 |
| [PeCab](https://pypi.org/project/pecab/) | 1.0.8, 패키지에 포함된 사전 | [프로젝트 라이선스](https://github.com/hyunwoongko/pecab), pure Python | 설치와 `pos()` 확인. 공개 POS 반환에는 원문 범위가 없어 exact-span 공통 표에서 제외. 토큰 캐시가 있어 동일 질의 반복의 비용 경계도 별도 |
| [Bareun](https://github.com/bareun-nlp/bareunpy) | `bareunpy` 2.2.0, 서버 모델은 접속 배포판에 종속 | Python 클라이언트 BSD-3-Clause, 서버 모델의 사용 조건 별도 | 클라이언트 설치. 네트워크·인증·서버 버전 및 모델 확인을 위한 운영 인스턴스가 필요 |
| [Khaiii](https://github.com/kakao/khaiii/releases/tag/v0.4) | 0.4, 세종 코퍼스 기반 CNN 모델 | Apache-2.0 코드. C++ 빌드 및 Python 래퍼 | 공식 안정 릴리스 날짜 2019-06-17. 원문 위치가 있는 신경망 비교 후보이며 현행 환경에서 전체 모델 빌드와 실행 미검증 |
| [Kkma·KoNLPy](https://konlpy.org/en/latest/api/konlpy.tag/), [Okt](https://github.com/open-korean-text/open-korean-text/releases) | KoNLPy 0.6.0의 동봉 JAR은 Kkma 2.0·Okt 2.1.0. Okt standalone 2.3.1 | JVM과 Python bridge, KoNLPy GPL v3, Okt Apache-2.0. Kkma 원 배포 조건 별도 | Okt의 정규화·stemming과 품사 체계가 Sejong coarse POS와 다름. 공개 래퍼를 설치했으며 원문 범위 비교는 미수록 |
| [kma](https://github.com/songhyunje/kma), [OpenKorPOS 논문](https://aclanthology.org/2022.lrec-1.531/) | kma는 공개 학습 코드·사전 학습 모델 경로, OpenKorPOS는 비교·평가 데이터 | 연구 코드·가중치·말뭉치 이용조건 개별 확인 | LSTM/pointer-generator/CRF와 학습 기반 후보. 서브워드 토크나이저나 ELECTRA 계열 base checkpoint는 형태·품사·원문 범위 검색 모델로 바로 사용할 수 없음 |

## 전문 검색과 원문 검색

| 구현 | 등록 버전·환경 | 분석 및 검색 단위 | 실행·선정 범위 |
| --- | --- | --- | --- |
| [Lucene Nori](https://repo.maven.apache.org/maven2/org/apache/lucene/lucene-analysis-nori/10.6.0/) | 10.6.0, Java 21 이상, Apache-2.0. MeCab-ko-dic 파생 사전 동봉 | 토큰화, POS stop filter, 복합어, postings offset | 동일 JAR 체크섬으로 실행. 기본 분석기의 term union과 원문 범위. 형태소 분석판과 색인·flush·reopen 비용 구분 |
| [Elasticsearch Nori](https://www.elastic.co/docs/reference/elasticsearch/plugins/analysis-nori), [OpenSearch Nori](https://docs.opensearch.org/latest/install-and-configure/plugins/) | Elastic 안내 일치 플러그인 9.5.6, OpenSearch 3.10.1의 matching ZIP. 서버 배포 라이선스는 각 제품 고지 | Lucene Nori에 shard, refresh 및 HTTP를 결합 | 형태 분석 엔진은 공유. 네트워크·지속 쓰기·동시 질의의 비교는 별도 서버군이며 여기서는 Lucene 직접 경로 계측 |
| [Solr Nori](https://solr.apache.org/guide/solr/latest/indexing-guide/language-analysis.html) | Solr 배포판에 맞춘 Lucene Nori, Apache-2.0 JVM | schema field analyzer와 postings·highlight | 별도 Nori 알고리즘으로 중복 집계할 근거가 없고 서버 경로는 직접 계측 밖 |
| [Tantivy](https://crates.io/crates/tantivy/0.27.0), [Charabia](https://github.com/meilisearch/charabia/blob/main/charabia/README.md) / [Meilisearch](https://github.com/meilisearch/meilisearch/releases/tag/v1.59.0) | Tantivy 0.27.0 MIT, Meilisearch 1.59.0 배포판별 라이선스. Rust | Tantivy custom tokenizer와 segment index. Charabia의 한국어 경로는 Lindera ko-dic | 별도 토크나이저·분해 설정이 필요. 분석기 공유 비용은 Lindera 실행에서 관측하고 서버/인덱스는 미측정 |
| [SQLite FTS5](https://www.sqlite.org/fts5.html) | SQLite public domain, 빌드 시 FTS5 활성화 | `unicode61` 단어, trigram 후보, custom tokenizer, 별도 posting | 실제 SQLite 버전을 각 관측에 포함. 원문 후보 정제, Kiwi B-tree, kfind native 후보 인덱스를 분리 |
| [PostgreSQL pg_trgm](https://www.postgresql.org/docs/current/pgtrgm.html), [PGroonga](https://pgroonga.github.io/) | PostgreSQL 서버, PGroonga 4.1.0. 확장과 배포 패키지 자체 라이선스 | pg_trgm은 문자열·미리 변환한 gram, PGroonga는 Groonga의 다국어 tokenizer, PostgreSQL FTS는 dictionary 설정 | 기존 kfind PostgreSQL 후보 예제가 있음. 서버 구성·동시성은 이 조사와 별도 성능 항목 |
| [MiniSearch](https://www.npmjs.com/package/minisearch), [FlexSearch](https://www.npmjs.com/package/flexsearch), [Garu MiniSearch tokenizer](https://www.npmjs.com/package/garu-minisearch-tokenizer) | 7.2.0 MIT, 0.8.212 Apache-2.0, Garu adapter 0.10.0 Apache-2.0 | JS 인메모리 역색인, custom segmentation. Garu 조합은 어간을 색인 | 세 패키지 설치 및 MiniSearch·Garu 조합 실행. 공통 Garu 분석의 비용을 실측했으며 제품별 순위와 인덱스 갱신은 별도 |
| [ripgrep](https://github.com/BurntSushi/ripgrep/releases), [regex](https://crates.io/crates/regex), [Aho-Corasick](https://crates.io/crates/aho-corasick) | ripgrep 16.0.0 안정 릴리스, 로컬 재현에 사용한 바이너리 버전은 보고서에 표기. Rust, MIT/Unlicense 또는 각 crate 고지 | byte/Unicode 원문, 정규식, 여러 패턴 자동자. 활용 규칙은 질의 작성 또는 별도 생성기에서 주어짐 | 기존 112-case 수동 정규식과 같은 런타임 비교를 재실행. 공통 실행기에는 Python bytes와 리터럴 정규식도 포함 |
| NFC·NFD·자모 및 문자 gram | Unicode 표준과 런타임 구현 | 정규화 동등성, 후보 검색 및 어절/형태 제약 후처리 | 문서 정규화 입력과 trigram 후보를 지원. NFD나 자모 매칭을 형태 검색과 같은 품질 점수로 해석하지 않음 |

## 기존 벤치마크 자산

- `tools/morph-compare`는 UD 2.18의 KAIST·KSL과 고정 seed,
  문장·질의 계약 registry 및 외부 raw span snapshot을 관리합니다.
  Canonical 1,000, 자연 오류 500, 다중 질의 matrix, human-untagged,
  사전/품사/CandidatePlan 회귀를 같은 점수로 합산하지 않습니다.
- `tools/search-baseline`, `tools/query-cli-benchmark`,
  `tools/no-match-cli-benchmark`는 각각 정규식 기준선, 질의 컴파일과
  CLI no-match 경로를 측정합니다. 정렬 출력, TUI scroll·메모리,
  에이전트 호출은 전용 도구와 단위를 유지합니다.
- `scripts/benchmark-criterion.sh`와 `crates/kfind-testkit/benches`는
  검색 컴파일과 matcher에 대한 독립 microbenchmark입니다.
  `tools/morph-index-benchmark`는 형태 사전 접두 index의 ART/FST 계열
  자료구조 비용을, 본문 검색은 SQLite retrieval의 비용을 다룹니다.
- `crates/kfind-sqlite/examples`, `tools/retrieval-prototype`는
  인덱스 후보와 최종 kfind matcher를 검증합니다. Node·SQLite와
  PostgreSQL의 후보 조회, 실제 source 크기별 처리 및 병렬 읽기는
  같은 질의 의미로 확인할 수 있습니다.
- `scripts/benchmark-npm-startup.sh`, `benchmark-contextual-packages.mjs`,
  `benchmark-wasm-retrieval.cjs`는 WASM startup 및 호출 비용입니다.
  `docs/benchmarks/site-*.json`은 각각 고정 기준선의 공개 차트 입력이며
  같은 JSON으로 다른 환경의 랭킹을 만들지 않습니다.

실행 라이선스와 데이터 출처는 각 배포물에 동봉된 고지를 따릅니다.
현재 범위와 재현 명령은 [종합 실행기](../../tools/morph-compare/workflows/README.md),
이전 스냅샷의 측정 계약은 [벤치마크 계약](README.md)에 있습니다.
