import { useId } from 'react';

import { useDocumentLocale } from '../../app/i18n';
import * as frame from '../figure.css';

const assets = import.meta.glob<string>(
  '../../generated-benchmark/charts/*.svg',
  {
    eager: true,
    import: 'default',
    query: '?url&no-inline',
  },
);

export function BenchmarkChart({
  caption,
  description,
  chart,
  title,
}: {
  readonly caption: string;
  readonly description: string;
  readonly chart: string;
  readonly title: string;
}): React.JSX.Element {
  const locale = useDocumentLocale();
  const titleId = useId();
  const prefix = `../../generated-benchmark/charts/${chart}-${locale}`;
  const light = assets[`${prefix}-light.svg`];
  const dark = assets[`${prefix}-dark.svg`];
  if (light === undefined || dark === undefined) {
    throw new Error(`Missing benchmark chart ${chart} (${locale})`);
  }
  return (
    <figure className={frame.figure} aria-labelledby={titleId}>
      <div id={titleId}>
        <strong>{title}</strong>
      </div>
      <picture className={frame.chart}>
        <source srcSet={dark} media="(prefers-color-scheme: dark)" />
        <img className={frame.chartImage} alt={description} src={light} />
      </picture>
      <figcaption className={frame.caption}>{caption}</figcaption>
    </figure>
  );
}
