import {
  BenchmarkSourceEvidence,
  DubeolsikQualityEvidence,
  MorphologyEvidence,
  NaturalParticleSurveyEvidence,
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
import {
  IntegrationPerformance,
  IntegrationQuality,
} from './integration-evidence';
import { SearchLanes, TechnicalArc, TechnicalList } from './technical-figure';
import { WorkflowPerformance, WorkflowQuality } from './workflow-evidence';

export const mdxComponents = {
  BenchmarkSourceEvidence,
  Callout,
  CodeTitle,
  DubeolsikQualityEvidence,
  Eyebrow,
  GlossaryIndex,
  IntegrationPerformance,
  IntegrationQuality,
  Lead,
  MorphologyEvidence,
  NaturalParticleSurveyEvidence,
  SearchBaselineEvidence,
  SearchLanes,
  Steps,
  TechnicalArc,
  TechnicalList,
  WorkflowPerformance,
  WorkflowQuality,
  a: MdxLink,
  pre: MdxPre,
  table: MdxTable,
  wrapper: DocumentWrapper,
};
