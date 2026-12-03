import { DurationChart, QualityChart } from '../quality-chart';

import {
  BenchmarkSourceEvidence,
  MorphologyEvidence,
  SearchBaselineEvidence,
} from './benchmark-evidence';
import {
  Callout,
  CodeTitle,
  DocumentWrapper,
  Eyebrow,
  Lead,
  MdxLink,
  MdxPre,
  MdxTable,
  Steps,
} from './components';
import { GlossaryIndex } from './glossary-index';

export const mdxComponents = {
  BenchmarkSourceEvidence,
  Callout,
  CodeTitle,
  Eyebrow,
  GlossaryIndex,
  DurationChart,
  Lead,
  MorphologyEvidence,
  QualityChart,
  SearchBaselineEvidence,
  Steps,
  a: MdxLink,
  pre: MdxPre,
  table: MdxTable,
  wrapper: DocumentWrapper,
};
