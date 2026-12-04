import { useId, useState } from 'react';

import { useDocumentTranslation } from '../../app/i18n';
import examples from '../../generated-benchmark/site-search-pipeline.json';
import * as frame from '../figure.css';

import * as styles from './search-pipeline.css';

enum Mode {
  Smart = 'smart',
  Exact = 'exact',
  Broad = 'broad',
  Literal = 'literal',
}

enum Stage {
  Compile = 'compile',
  Scan = 'scan',
  Verify = 'verify',
  Emit = 'emit',
}

enum Sample {
  Inflection = 'inflection',
  Boundary = 'boundary',
  Phrase = 'phrase',
}

interface Span {
  readonly start: number;
  readonly end: number;
}

interface PipelineResult {
  readonly hits: ReadonlyArray<Span & { readonly text: string }>;
  readonly matches: ReadonlyArray<
    Span & {
      readonly atoms: ReadonlyArray<{
        readonly core: Span;
        readonly token: Span;
        readonly origins?: ReadonlyArray<{
          readonly analysisIndex: number;
          readonly lemma?: string;
          readonly pos: string;
          readonly source: string;
          readonly rulePath: readonly string[];
        }>;
      }>;
    }
  >;
  readonly verification: string;
}

const sampleOptions = Object.values(Sample);

function rangeLabel({ start, end }: Span): string {
  return `[${start}, ${end})`;
}

function AnchorGeneration(): React.JSX.Element {
  const { t } = useDocumentTranslation();
  const { stem, final, vowel, past, eu } = examples.inflection.anchorExamples;
  const branches = [
    { ...stem, description: t('pipeline.generation.stem') },
    { ...final, description: t('pipeline.generation.final') },
    { ...vowel, description: t('pipeline.generation.vowel') },
    { ...past, description: t('pipeline.generation.past') },
    { ...eu, description: t('pipeline.generation.eu') },
  ];
  return (
    <div className={styles.generation}>
      <div className={styles.items}>
        <code className={styles.code} lang="ko">
          걷다 → 걷-
        </code>
        <span>{t('pipeline.generation.dictionary')}</span>
      </div>
      <div className={styles.items}>
        <code className={styles.code} lang="ko">
          걷- → 걸-
        </code>
        <span>{t('pipeline.generation.alternation')}</span>
      </div>
      <strong>{t('pipeline.generation.branches')}</strong>
      <dl className={styles.branches}>
        {branches.map(({ input, anchor, description }) => (
          <div className={styles.branch} key={anchor}>
            <dt className={styles.items}>
              <code className={styles.code} lang="ko">
                {input}
              </code>
              <span>→</span>
              <code className={`${styles.code} ${styles.highlight}`} lang="ko">
                {anchor}
              </code>
            </dt>
            <dd className={styles.branchDescription}>{description}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

function Source({
  text,
  primary,
  secondary,
}: {
  readonly text: string;
  readonly primary: readonly Span[];
  readonly secondary: readonly Span[];
}): React.JSX.Element {
  const boundaries = [
    0,
    ...new Set(
      [...primary, ...secondary]
        .flatMap(({ start, end }) => [start, end])
        .filter((offset) => offset > 0 && offset < text.length),
    ),
  ].sort((left, right) => left - right);
  const segments: Array<{
    start: number;
    end: number;
    highlight: boolean;
    context: boolean;
  }> = [];
  for (const [index, start] of boundaries.entries()) {
    const end = boundaries[index + 1] ?? text.length;
    const covers = (span: Span) => span.start <= start && span.end >= end;
    const highlight = primary.some((span) => covers(span));
    const context = !highlight && secondary.some((span) => covers(span));
    const previous = segments[segments.length - 1];
    if (previous?.highlight === highlight && previous.context === context) {
      previous.end = end;
    } else {
      segments.push({ start, end, highlight, context });
    }
  }
  return (
    <div className={styles.source} lang="ko">
      {segments.map(({ start, end, highlight, context }) => {
        const content = text.slice(start, end);
        if (highlight) {
          return (
            <mark className={styles.highlight} key={start}>
              {content}
            </mark>
          );
        }
        return (
          <span className={context ? styles.context : undefined} key={start}>
            {content}
          </span>
        );
      })}
    </div>
  );
}

export function SearchPipeline(): React.JSX.Element {
  const { t } = useDocumentTranslation();
  const caption = useId();
  const detail = useId();
  const [sample, setSample] = useState(Sample.Inflection);
  const [mode, setMode] = useState(Mode.Smart);
  const [stage, setStage] = useState(Stage.Compile);
  const [matchIndex, setMatchIndex] = useState(0);
  const example = examples[sample];
  const maxGap = 'maxGap' in example ? example.maxGap : undefined;
  const result: PipelineResult = example.results[mode];
  const showAnchorGeneration =
    stage === Stage.Compile &&
    sample === Sample.Inflection &&
    mode !== Mode.Literal;
  const modeDescriptions = {
    [Mode.Smart]: t('pipeline.mode.smart'),
    [Mode.Exact]: t('pipeline.mode.exact'),
    [Mode.Broad]: t('pipeline.mode.broad'),
    [Mode.Literal]: t('pipeline.mode.literal'),
  };
  const stageLabels = {
    [Stage.Compile]: t('pipeline.stage.compile'),
    [Stage.Scan]: t('pipeline.stage.scan'),
    [Stage.Verify]: t('pipeline.stage.verify'),
    [Stage.Emit]: t('pipeline.stage.emit'),
  };
  const sampleLabels = {
    [Sample.Inflection]: t('pipeline.sample.inflection'),
    [Sample.Boundary]: t('pipeline.sample.boundary'),
    [Sample.Phrase]: t('pipeline.sample.phrase'),
  };
  const selected = result.matches[matchIndex];
  const atoms = selected?.atoms ?? [];
  const compileAnchors =
    mode === Mode.Literal
      ? [example.query]
      : [...new Set(result.hits.map((hit) => hit.text))];
  const primary = {
    [Stage.Compile]: [],
    [Stage.Scan]: result.hits,
    [Stage.Verify]: atoms.map((atom) => atom.core),
    [Stage.Emit]: selected === undefined ? [] : [selected],
  };
  const secondary = {
    [Stage.Compile]: [],
    [Stage.Scan]: [],
    [Stage.Verify]: atoms.map((atom) => atom.token),
    [Stage.Emit]: result.matches,
  };

  return (
    <figure
      aria-labelledby={caption}
      className={`${frame.figure} ${styles.figure}`}
    >
      <div className={styles.controls}>
        <label className={styles.field}>
          {t('pipeline.sample')}
          <select
            className={styles.select}
            value={sample}
            onChange={(event) => {
              const next = sampleOptions[event.currentTarget.selectedIndex];
              if (next !== undefined) {
                setSample(next);
                setMatchIndex(0);
              }
            }}
          >
            {sampleOptions.map((value) => (
              <option key={value} value={value}>
                {sampleLabels[value]}
              </option>
            ))}
          </select>
        </label>
        <div className={styles.field}>
          {t('pipeline.query')}
          <code className={styles.query} lang="ko">
            {example.query}
          </code>
        </div>
      </div>

      <div
        className={styles.modes}
        role="group"
        aria-label={t('pipeline.mode')}
      >
        {Object.values(Mode).map((value) => (
          <button
            aria-pressed={mode === value}
            className={styles.button}
            key={value}
            onClick={() => {
              setMode(value);
              setMatchIndex(0);
            }}
            type="button"
          >
            {value.charAt(0).toUpperCase() + value.slice(1)}
          </button>
        ))}
      </div>

      <div
        className={styles.stages}
        role="group"
        aria-label={t('pipeline.stages')}
      >
        {Object.values(Stage).map((value) => (
          <button
            aria-controls={detail}
            aria-pressed={stage === value}
            className={styles.stage}
            key={value}
            onClick={() => {
              setStage(value);
            }}
            type="button"
          >
            {stageLabels[value]}
          </button>
        ))}
      </div>

      <div
        className={styles.detail}
        id={detail}
        aria-live="polite"
        aria-atomic="true"
      >
        {showAnchorGeneration ? (
          <AnchorGeneration />
        ) : (
          <div className={styles.annotation}>
            {stage === Stage.Compile &&
              t(
                mode === Mode.Literal
                  ? 'pipeline.compile.literal'
                  : 'pipeline.compile.morphology',
              )}
            {stage === Stage.Scan &&
              t('pipeline.scan', { count: result.hits.length })}
            {stage === Stage.Verify && modeDescriptions[mode]}
            {stage === Stage.Emit &&
              t('pipeline.emit', { count: result.matches.length })}
          </div>
        )}
        {stage === Stage.Compile &&
          !showAnchorGeneration &&
          compileAnchors.length > 0 && (
            <div className={styles.items}>
              <span className={styles.annotation}>
                {t('pipeline.compile.anchors')}
              </span>
              {compileAnchors.map((anchor) => (
                <code className={styles.code} key={anchor} lang="ko">
                  {anchor}
                </code>
              ))}
            </div>
          )}
        <div>
          <div className={styles.annotation}>{t('pipeline.source')}</div>
          <Source
            text={example.source}
            primary={primary[stage]}
            secondary={secondary[stage]}
          />
        </div>
        {stage === Stage.Scan && result.hits.length > 0 && (
          <div
            className={styles.items}
            aria-label={t('pipeline.anchors')}
            role="group"
          >
            {result.hits.map((hit) => (
              <code className={styles.code} key={`${hit.start}:${hit.end}`}>
                <b lang="ko">{hit.text}</b> {rangeLabel(hit)}
              </code>
            ))}
          </div>
        )}
        {(stage === Stage.Verify || stage === Stage.Emit) && (
          <>
            {stage === Stage.Verify &&
              maxGap !== undefined &&
              mode !== Mode.Literal && (
                <div className={styles.annotation}>
                  {t('pipeline.verify.gap', { count: maxGap })}
                </div>
              )}
            {result.verification !== 'complete' && (
              <div className={styles.annotation}>
                {t('pipeline.incomplete')}{' '}
                <code className={styles.code}>{result.verification}</code>
              </div>
            )}
            {result.matches.length > 0 && (
              <div
                className={styles.items}
                aria-label={t('pipeline.matches')}
                role="group"
              >
                {result.matches.map((match, index) => (
                  <button
                    aria-pressed={index === matchIndex}
                    className={styles.button}
                    key={`${match.start}:${match.end}`}
                    onClick={() => {
                      setMatchIndex(index);
                      setStage(Stage.Verify);
                    }}
                    type="button"
                  >
                    <b lang="ko">
                      {example.source.slice(match.start, match.end)}
                    </b>{' '}
                    {rangeLabel(match)}
                  </button>
                ))}
              </div>
            )}
            {stage === Stage.Verify &&
              (atoms.length === 0 ? (
                <div className={styles.annotation}>{t('pipeline.empty')}</div>
              ) : (
                <div className={styles.evidence}>
                  {atoms.map((atom) => {
                    const anchor = result.hits.find(
                      (hit) =>
                        hit.start === atom.core.start &&
                        hit.end <= atom.token.end,
                    );
                    const continuation =
                      anchor === undefined
                        ? ''
                        : example.source.slice(anchor.end, atom.token.end);
                    return (
                      <div key={rangeLabel(atom.core)}>
                        {anchor !== undefined && continuation !== '' && (
                          <div className={styles.items}>
                            <span>{t('pipeline.verify.anchor')}</span>
                            <code className={styles.code} lang="ko">
                              {anchor.text}
                            </code>
                            <span>{t('pipeline.verify.continuation')}</span>
                            <code className={styles.code} lang="ko">
                              {continuation}
                            </code>
                          </div>
                        )}
                        {t('pipeline.core')}{' '}
                        <code
                          className={`${styles.code} ${styles.highlight}`}
                          lang="ko"
                        >
                          {example.source.slice(atom.core.start, atom.core.end)}
                        </code>{' '}
                        {t('pipeline.token')}{' '}
                        <code
                          className={`${styles.code} ${styles.context}`}
                          lang="ko"
                        >
                          {example.source.slice(
                            atom.token.start,
                            atom.token.end,
                          )}
                        </code>
                        {atom.origins !== undefined &&
                          atom.origins.length > 0 && (
                            <details className={styles.origin}>
                              <summary className={styles.summary}>
                                {t('pipeline.verify.rules')}
                              </summary>
                              {atom.origins.map((origin) => (
                                <div key={JSON.stringify(origin)}>
                                  {origin.lemma !== undefined && (
                                    <b lang="ko">{origin.lemma} · </b>
                                  )}
                                  <code className={styles.code}>
                                    {origin.pos} · {origin.source}
                                  </code>
                                  {origin.rulePath.length > 0 && (
                                    <>
                                      {' '}
                                      <code className={styles.code}>
                                        {origin.rulePath.join(' → ')}
                                      </code>
                                    </>
                                  )}
                                </div>
                              ))}
                            </details>
                          )}
                      </div>
                    );
                  })}
                </div>
              ))}
          </>
        )}
      </div>

      <figcaption className={frame.caption} id={caption}>
        {t('pipeline.caption')}
      </figcaption>
    </figure>
  );
}
