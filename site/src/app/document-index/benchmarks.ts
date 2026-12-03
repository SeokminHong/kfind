import type { DocumentGroupIndex } from './types';

import { RoutePath } from '../route-path';

import { localized, page } from './types';

export const benchmarksGroup: DocumentGroupIndex = {
  labelKey: 'navigation.primary.benchmarks',
  categories: [
    {
      label: localized('결과', 'RESULTS'),
      pages: [
        page(
          RoutePath.Benchmarks,
          '평가와 최신 결과',
          'Overview and current results',
          '평가 계약과 승인 snapshot의 최신 품질·성능 결과를 한곳에 표시합니다.',
          'Present the evaluation contract and current approved quality and performance snapshot.',
          [
            ['evaluation-scope', '평가 범위', 'Evaluation scope'],
            ['quality-contract', '품질 계약', 'Quality contract'],
            ['canonical-quality', '표준문 품질', 'Canonical quality'],
            [
              'query-matrix-quality',
              'Query matrix 품질',
              'Query-matrix quality',
            ],
            ['robust-quality', '오류 문장 품질', 'Robust quality'],
            [
              'search-strategy-baseline',
              '형태 질의와 정규식',
              'Morphology queries and regex',
            ],
            [
              'comprehensive-workflows',
              '종합 검색 워크로드',
              'End-to-end search workloads',
            ],
            ['release-2-0', '문맥 정밀도 비교', 'Contextual precision'],
            ['source-evidence', '원본 자료', 'Source evidence'],
          ],
        ),
      ],
    },
    {
      label: localized('품질', 'QUALITY'),
      pages: [
        page(
          RoutePath.BenchmarkMethodology,
          '평가 방법',
          'Methodology',
          'fixture, gold, backend와 confusion matrix 산출 절차를 정의합니다.',
          'Define fixtures, gold labels, backends, and confusion-matrix computation.',
          [
            ['fixtures', '평가 입력', 'Fixtures'],
            ['gold', '정답과 표적 범위', 'Gold labels'],
            ['aggregation', '집계', 'Aggregation'],
          ],
        ),
        page(
          RoutePath.BenchmarkContract,
          '품질 계약',
          'Quality contract',
          '원본 평가와 계약 보정의 채점 기준, 분모와 사례별 판정 절차를 설명합니다.',
          'Explain the scoring rules, denominators, and case decisions for raw and contract-adjusted evaluation.',
          [
            ['raw', '원본 혼동 행렬', 'Raw matrix'],
            [
              'contract-adjusted',
              '계약 보정 혼동 행렬',
              'Contract-adjusted matrix',
            ],
            ['dispositions', '사례별 판정 기록', 'Case decisions'],
          ],
        ),
        page(
          RoutePath.BenchmarkCanonical,
          '표준문 품질',
          'Canonical quality',
          '표준 맞춤법 fixture의 positive·negative 구성과 비교 기준을 설명합니다.',
          'Describe positive and negative cases in the canonical-spelling fixture.',
          [
            ['dataset', '데이터셋', 'Dataset'],
            ['metrics', '지표', 'Metrics'],
            ['limits', '해석 한계', 'Interpretation limits'],
            [
              'particle-search',
              '조사 검색 별도 평가',
              'Separate particle search evaluation',
            ],
          ],
        ),
        page(
          RoutePath.BenchmarkQueryMatrix,
          '질의 조합 평가',
          'Query matrix',
          '같은 문장의 양성·음성 질의를 품사와 경계 조건별로 채점합니다.',
          'Measure grammar and option combinations with case-level dispositions.',
          [
            ['dimensions', '원문과 질의의 조합', 'Dimensions'],
            ['coverage', '원문 범위 채점', 'Coverage'],
            ['disposition-ledger', '계약 보정 기록', 'Disposition ledger'],
          ],
        ),
        page(
          RoutePath.BenchmarkRobustness,
          '오류 문장 품질',
          'Robustness quality',
          'target-span과 context-only 오류를 분리한 500-case 평가를 설명합니다.',
          'Evaluate 500 noisy cases while separating target-span from context-only errors.',
          [
            ['dataset', '오류 dataset', 'Noisy dataset'],
            ['classes', '오류 class', 'Error classes'],
            ['reporting', '분리 보고', 'Separate reporting'],
          ],
        ),
        page(
          RoutePath.BenchmarkComparisons,
          '외부 제품 비교',
          'External comparisons',
          '동일 gold에서 kfind와 외부 분석기의 raw·contract-adjusted 지표를 비교합니다.',
          'Compare kfind and external analyzers on identical raw and adjusted gold.',
          [
            ['alignment', '출력 정렬', 'Output alignment'],
            ['quality', '품질 비교', 'Quality comparison'],
            ['cost', '비용 비교', 'Cost comparison'],
          ],
        ),
      ],
    },
    {
      label: localized('성능과 근거', 'PERFORMANCE AND EVIDENCE'),
      pages: [
        page(
          RoutePath.BenchmarkPerformance,
          '성능 측정',
          'Performance measurement',
          '질의 컴파일, 검색, 초기화, 처리량과 RSS를 측정 작업별로 설명합니다.',
          'Measure compile, matcher, startup, throughput, and RSS as separate workloads.',
          [
            ['workloads', '측정 작업', 'Workloads'],
            [
              'statistics',
              '배포 크기와 측정 통계',
              'Distribution sizes and statistics',
            ],
            ['regression', '회귀 판정', 'Regression decision'],
          ],
        ),
        page(
          RoutePath.BenchmarkReproducibility,
          '재현 방법',
          'Reproducibility',
          'revision, input checksum, 환경, warm-up과 실행 명령을 고정합니다.',
          'Pin revisions, input checksums, environments, warm-ups, and commands.',
          [
            ['provenance', '측정 환경과 입력', 'Provenance'],
            ['commands', '실행 명령', 'Commands'],
            ['verification', '산출물 검증', 'Artifact verification'],
          ],
        ),
        page(
          RoutePath.BenchmarkReports,
          '벤치마크 기록',
          'Benchmark reports',
          '측정 revision과 기준선 대조를 기록한 원본 자료입니다.',
          'Source reports with measured revisions and baseline comparisons.',
          [
            ['reports', '보고서 구조', 'Report structure'],
            [
              'prepared-native',
              '준비된 Native 검색 지연',
              'Prepared native search latency',
            ],
            [
              'natural-git',
              '공개 기술 원문의 자연 교정',
              'Natural corrections in technical sources',
            ],
            ['snapshots', '보관된 품질 차트', 'Archived quality charts'],
            [
              'structured-search',
              '구조화 검색 성능',
              'Structured search performance',
            ],
            [
              'comment-markdown',
              '주석 내부 Markdown 검색',
              'Markdown in comments',
            ],
            [
              'local-markdown',
              '큰 Markdown의 지역 검색',
              'Local search in large Markdown',
            ],
            ['retention', '원시 관측의 범위', 'Raw observations'],
          ],
        ),
      ],
    },
  ],
};
