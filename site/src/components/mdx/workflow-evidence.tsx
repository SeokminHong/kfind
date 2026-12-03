import { useDocumentLocale } from '../../app/i18n';
import snapshot from '../../generated-benchmark/site-search-workflows.json';

import { BenchmarkChart } from './benchmark-chart';
import labels from './benchmark-labels.json';

const copy = {
  ko: {
    scale: '원문 크기와 질의 시간',
    scaleCaption:
      '분할 문서의 혼합 질의에서 프로세스별 질의 중앙값의 중앙값을 표시합니다. Literal과 kfind Any는 검색 의미가 다릅니다. 두 축은 로그 눈금입니다.',
    cumulative: '반복 질의의 누적 비용',
    cumulativeCaption:
      '분할 문서의 혼합 질의에서 준비 비용과 해당 질의 수까지의 실제 실행 시간을 더한 뒤 프로세스 간 중앙값을 표시합니다. 검색 방식마다 반환 범위의 의미가 다릅니다. 두 축은 로그 눈금입니다.',
    distribution: 'kfind Any의 질의 지연 분포',
    distributionCaption:
      '같은 반복 질의 일정에서 실행한 질의 중 가로축의 지연 시간 이내에 완료된 비율입니다. 가로축은 로그 눈금입니다.',
    scatter: 'Canonical 정밀도와 재현율',
    scatterCaption:
      '검색 워크플로 보고서의 명시 품사 Canonical 1,000건에서 측정한 원문 범위 품질입니다. 채운 점은 raw, 빈 원은 contract-adjusted입니다. 측정값도 같은 순서입니다.',
    values: '측정값',
    source: '검색 워크플로 벤치마크 원본과 재현 방법',
    workload: '반복 질의 입력',
    bytes: '바이트',
    docs: '문서',
    processes: '프로세스',
    samples: '질의 관측',
    scatterCounts: '혼동 행렬과 F1',
  },
  en: {
    scale: 'Input size and query time',
    scaleCaption:
      'Median of the process query medians for mixed queries on split documents. Literal and kfind Any have different search semantics. Both axes use log scales.',
    cumulative: 'Cumulative cost of repeated queries',
    cumulativeCaption:
      'Median across processes of setup plus the measured query prefix on split documents with mixed queries. The methods differ in their match semantics. Both axes use log scales.',
    distribution: 'Query latency distribution for kfind Any',
    distributionCaption:
      'Share of measured queries completed within the time on the horizontal axis, for the same repeated-query schedule. The horizontal axis uses a log scale.',
    scatter: 'Canonical precision and recall',
    scatterCaption:
      'Source-span quality on 1,000 explicit-POS Canonical cases from the search workflow report. Solid dots are raw and open circles are contract-adjusted. The numeric values follow the same order.',
    values: 'Measured values',
    source: 'Search workflow observations and reproduction instructions',
    workload: 'Repeated-query input',
    bytes: 'bytes',
    docs: 'documents',
    processes: 'processes',
    samples: 'query observations',
    scatterCounts: 'Confusion matrix and F1',
  },
};

const adapterLabels: Readonly<Record<string, string>> = labels.workflows;

function ChartValues({
  axes,
  title,
  rows,
}: {
  readonly axes: readonly string[];
  readonly title: string;
  readonly rows: typeof snapshot.sizeScaling;
}): React.JSX.Element {
  const locale = useDocumentLocale();
  const format = new Intl.NumberFormat(locale, { maximumSignificantDigits: 5 });
  return (
    <details>
      <summary>
        {title} ({axes.join(' / ')})
      </summary>
      <dl>
        {rows.map(({ adapter, points }) => (
          <div key={adapter}>
            <dt>{adapterLabels[adapter] ?? adapter}</dt>
            <dd>
              {points
                .map((point) =>
                  point.map((value) => format.format(value)).join(' / '),
                )
                .join(' · ')}
            </dd>
          </div>
        ))}
      </dl>
    </details>
  );
}

export function WorkflowPerformance(): React.JSX.Element {
  const locale = useDocumentLocale();
  const text = copy[locale];
  return (
    <>
      <BenchmarkChart
        chart="sizeScaling"
        caption={text.scaleCaption}
        description={labels.axes[locale].sizeScaling.join(' / ')}
        title={text.scale}
      />
      <ChartValues
        axes={labels.axes[locale].sizeScaling}
        title={text.values}
        rows={snapshot.sizeScaling}
      />
      <BenchmarkChart
        chart="repeated"
        caption={`${text.cumulativeCaption} ${text.workload} · ${snapshot.repeatedBytes} ${text.bytes} / ${snapshot.repeatedDocuments} ${text.docs}`}
        description={labels.axes[locale].repeated.join(' / ')}
        title={text.cumulative}
      />
      <ChartValues
        axes={labels.axes[locale].repeated}
        title={text.values}
        rows={snapshot.repeated}
      />
      <BenchmarkChart
        chart="distribution"
        caption={`${text.distributionCaption} ${snapshot.processes} ${text.processes} · ${snapshot.sampleCount.toLocaleString(locale)} ${text.samples}`}
        description={labels.axes[locale].distribution.join(' / ')}
        title={text.distribution}
      />
      <WorkflowSource />
    </>
  );
}

export function WorkflowQuality(): React.JSX.Element {
  const locale = useDocumentLocale();
  const text = copy[locale];
  return (
    <>
      <BenchmarkChart
        chart="precisionRecall"
        caption={text.scatterCaption}
        description={labels.axes[locale].precisionRecall.join(' / ')}
        title={text.scatter}
      />
      <ChartValues
        axes={labels.axes[locale].precisionRecall}
        title={text.values}
        rows={snapshot.precisionRecall}
      />
      <details>
        <summary>{text.scatterCounts} (TP / FP / TN / FN · F1)</summary>
        <dl>
          {snapshot.precisionRecall.map(({ adapter, metrics }) => (
            <div key={adapter}>
              <dt>{adapterLabels[adapter] ?? adapter}</dt>
              {metrics.map(({ counts, f1 }, index) => (
                <dd key={index}>
                  {index === 0 ? 'Raw' : 'Contract-adjusted'} ·{' '}
                  {counts.join(' / ')} · {f1.toFixed(2)}%
                </dd>
              ))}
            </div>
          ))}
        </dl>
      </details>
      <WorkflowSource />
    </>
  );
}

function WorkflowSource(): React.JSX.Element {
  const locale = useDocumentLocale();
  return (
    <p className="reference-link">
      <a href="https://github.com/kfind-project/kfind/blob/main/docs/benchmarks/2026-12-02-search-workflows.md">
        {copy[locale].source}
      </a>
    </p>
  );
}
