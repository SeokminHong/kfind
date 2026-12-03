import { DocumentLocale, useDocumentLocale } from '../../app/i18n';
import snapshot from '../../generated-benchmark/site-main-integration.json';

import { BenchmarkChart } from './benchmark-chart';
import labels from './benchmark-labels.json';
import { MdxTable } from './components';

type Workload = keyof typeof snapshot.workloads;
type Quality = (typeof snapshot.workloads)[Workload][number]['raw'];
const names: Readonly<Record<string, string>> = labels.integration;

export function IntegrationQuality({
  workload,
}: {
  readonly workload: Workload;
}): React.JSX.Element {
  const locale = useDocumentLocale();
  const percentage = new Intl.NumberFormat(locale, {
    style: 'percent',
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  });
  const format = ({ tp, fp, tn, fn, precision, recall, f1 }: Quality) =>
    `${tp}/${fp}/${tn}/${fn} · ${[precision, recall, f1].map((value) => percentage.format(value)).join('/')}`;
  const text =
    locale === DocumentLocale.Korean
      ? {
          mode: '검색 정책 또는 분석기',
          reviewed: '계약 검토',
          title: 'Canonical 검색 F1',
          caption: '같은 질의와 원문에서 표적과 겹치는 반환 범위를 비교합니다.',
        }
      : {
          mode: 'Search policy or analyzer',
          reviewed: 'Contract reviews',
          title: 'Canonical search F1',
          caption:
            'Matches are scored by overlap with labeled spans for the same queries and sources.',
        };
  return (
    <>
      {workload === 'canonical' ? (
        <BenchmarkChart
          chart="integration-canonical"
          caption={text.caption}
          description={text.title}
          title={text.title}
        />
      ) : null}
      <MdxTable>
        <thead>
          <tr>
            <th scope="col">{text.mode}</th>
            <th scope="col">Raw</th>
            <th scope="col">Contract-adjusted</th>
            <th scope="col">{text.reviewed}</th>
          </tr>
        </thead>
        <tbody>
          {snapshot.workloads[workload].map((row) => (
            <tr key={row.adapter}>
              <th scope="row">{names[row.adapter] ?? row.adapter}</th>
              <td>{format(row.raw)}</td>
              <td>{format(row.adjusted)}</td>
              <td>{row.reviewed}</td>
            </tr>
          ))}
        </tbody>
      </MdxTable>
    </>
  );
}

export function IntegrationPerformance(): React.JSX.Element {
  const locale = useDocumentLocale();
  const decimal = new Intl.NumberFormat(locale, { maximumFractionDigits: 2 });
  const show = (value: number | null, divisor: number) =>
    value === null ? '—' : decimal.format(value / divisor);
  const headings =
    locale === DocumentLocale.Korean
      ? [
          '정책·분석기',
          '전체 (ms)',
          '초기화 (ms)',
          '첫 질의 (ms)',
          'p50 (µs)',
          'p95 (µs)',
          'p99 (µs)',
          '최대 RSS (MiB)',
        ]
      : [
          'Policy or analyzer',
          'Total (ms)',
          'Initialize (ms)',
          'First query (ms)',
          'p50 (µs)',
          'p95 (µs)',
          'p99 (µs)',
          'Peak RSS (MiB)',
        ];
  return (
    <MdxTable>
      <thead>
        <tr>
          {headings.map((label) => (
            <th scope="col" key={label}>
              {label}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {snapshot.performance.map((row) => (
          <tr key={row.adapter}>
            <th scope="row">{names[row.adapter] ?? row.adapter}</th>
            <td>{show(row.process, 1e6)}</td>
            <td>{show(row.init, 1e6)}</td>
            <td>{show(row.first, 1e6)}</td>
            <td>{show(row.p50, 1e3)}</td>
            <td>{show(row.p95, 1e3)}</td>
            <td>{show(row.p99, 1e3)}</td>
            <td>{show(row.rss, 1024 ** 2)}</td>
          </tr>
        ))}
      </tbody>
    </MdxTable>
  );
}
