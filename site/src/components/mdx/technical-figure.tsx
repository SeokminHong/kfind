import type { ArcFigure, ListFigure } from './technical-figures';

import { useId } from 'react';

import * as frame from '../figure.css';

import * as styles from './technical-figure.css';
import { arcFigures, listFigures } from './technical-figures';

interface FigureProps {
  readonly legend: string;
}

export function SearchLanes({
  legend,
  labels,
  sourceOffset,
  result,
}: FigureProps & {
  readonly labels: readonly [string, string, string];
  readonly sourceOffset: string;
  readonly result: string;
}): React.JSX.Element {
  const captionId = useId();
  const arrowId = useId();
  return (
    <figure aria-labelledby={captionId} className={frame.figure}>
      <svg
        className={frame.chart}
        role="img"
        aria-labelledby={captionId}
        viewBox="0 0 320 194"
      >
        <defs>
          <marker
            id={arrowId}
            markerHeight="6"
            markerWidth="6"
            orient="auto"
            refX="5"
            refY="3"
          >
            <path className={styles.arrow} d="M0 0 L6 3 L0 6 Z" />
          </marker>
        </defs>
        <g textAnchor="middle">
          <text className={styles.label} x="80" y="25">
            {labels[0]}
          </text>
          <text className={styles.label} x="240" y="25">
            {labels[1]}
          </text>
          <text className={styles.offset} x="80" y="49">
            CandidateProgram
          </text>
          <text className={styles.offset} x="240" y="49">
            {sourceOffset}
          </text>
          <path
            className={styles.path}
            d="M80 60 V86 Q80 110 151 110"
            markerEnd={`url(#${arrowId})`}
          />
          <path
            className={styles.path}
            d="M240 60 V86 Q240 110 169 110"
            markerEnd={`url(#${arrowId})`}
          />
          <circle className={styles.point} r="4" cx="160" cy="110" />
          <text className={styles.label} x="160" y="135">
            {labels[2]}
          </text>
          <path
            className={styles.path}
            d="M160 142 V161"
            markerEnd={`url(#${arrowId})`}
          />
          <text className={styles.offset} x="160" y="182">
            {result}
          </text>
        </g>
      </svg>
      <figcaption className={frame.caption} id={captionId}>
        {legend}
      </figcaption>
    </figure>
  );
}

export function TechnicalList({
  kind,
  legend,
  labels,
}: FigureProps & {
  readonly kind: keyof typeof listFigures;
  readonly labels: readonly string[];
}): React.JSX.Element {
  const captionId = useId();
  const { rows, ordered }: ListFigure = listFigures[kind];
  return (
    <figure aria-labelledby={captionId} className={frame.figure}>
      {ordered ? (
        <ol className={styles.sequence}>
          {rows.map(([name], index) => (
            <li className={styles.step} key={name}>
              <strong>
                {index + 1}. {name}
              </strong>
              <div className={styles.detail}>{labels[index]}</div>
            </li>
          ))}
        </ol>
      ) : (
        <dl className={styles.rows}>
          {rows.map(([name, value], index) => (
            <div className={styles.row} key={name}>
              <dt>
                <strong>{name}</strong>
                {value === undefined ? null : <div>{value}</div>}
              </dt>
              <dd className={styles.detail}>{labels[index]}</dd>
            </div>
          ))}
        </dl>
      )}
      <figcaption className={frame.caption} id={captionId}>
        {legend}
      </figcaption>
    </figure>
  );
}

export function TechnicalArc({
  kind,
  legend,
  labels,
}: FigureProps & {
  readonly kind: keyof typeof arcFigures;
  readonly labels: readonly string[];
}): React.JSX.Element {
  const captionId = useId();
  const markerId = useId();
  const { nodes, edges, directed, positions }: ArcFigure = arcFigures[kind];
  const x = (index: number) =>
    34 + 252 * (positions?.[index] ?? index / (nodes.length - 1));
  const base = 108;
  const height = edges.some((edge) => edge.alternate) ? 171 : 148;
  return (
    <figure aria-labelledby={captionId} className={frame.figure}>
      <svg
        className={frame.chart}
        role="img"
        aria-labelledby={captionId}
        viewBox={`0 0 320 ${height}`}
      >
        <defs>
          <marker
            id={markerId}
            markerHeight="6"
            markerWidth="6"
            orient="auto"
            refX="5"
            refY="3"
          >
            <path className={styles.arrow} d="M0 0 L6 3 L0 6 Z" />
          </marker>
        </defs>
        <line
          className={styles.rail}
          x1={x(0)}
          x2={x(nodes.length - 1)}
          y1={base}
          y2={base}
        />
        {edges.map(({ from, to, rise, label, alternate }, index) => {
          const left = x(from);
          const right = x(to);
          const apex = alternate ? rise : -rise;
          return (
            <g key={label}>
              <path
                className={alternate ? styles.alternative : styles.path}
                d={`M ${left} ${base} Q ${(left + right) / 2} ${base + 2 * apex} ${right} ${base}`}
                markerEnd={directed ? `url(#${markerId})` : undefined}
              />
              <text
                className={styles.label}
                textAnchor="middle"
                x={(left + right) / 2}
                y={base + apex + (alternate ? 19 : -7)}
              >
                {labels[index] ?? label}
              </text>
            </g>
          );
        })}
        {nodes.map((node, index) => (
          <g key={node}>
            <circle className={styles.point} cx={x(index)} cy={base} r="3" />
            <text
              className={directed ? styles.label : styles.offset}
              textAnchor="middle"
              x={x(index)}
              y="132"
            >
              {node}
            </text>
          </g>
        ))}
      </svg>
      <figcaption className={frame.caption} id={captionId}>
        {legend}
      </figcaption>
    </figure>
  );
}
