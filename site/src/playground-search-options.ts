export enum PrecisionPolicy {
  Morphology = 'morphology',
  Syntax = 'syntax',
  Frame = 'frame',
}

export enum RecoveryPolicy {
  Off = 'off',
  Conservative = 'conservative',
  Exploratory = 'exploratory',
}

export enum ResultDetail {
  Basic = 'basic',
  Summary = 'summary',
  Evidence = 'evidence',
}

export interface SearchPolicies {
  readonly precision: PrecisionPolicy;
  readonly recovery: RecoveryPolicy;
  readonly detail: ResultDetail;
}

export const defaultSearchPolicies: SearchPolicies = {
  precision: PrecisionPolicy.Morphology,
  recovery: RecoveryPolicy.Off,
  detail: ResultDetail.Basic,
};

export function usesAdvancedSearch(input: SearchPolicies): boolean {
  return (
    input.precision !== PrecisionPolicy.Morphology ||
    input.recovery !== RecoveryPolicy.Off
  );
}
