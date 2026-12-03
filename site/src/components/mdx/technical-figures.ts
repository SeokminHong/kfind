export interface ListFigure {
  readonly rows: ReadonlyArray<readonly [string, string?]>;
  readonly ordered: boolean;
}

interface Edge {
  readonly from: number;
  readonly to: number;
  readonly rise: number;
  readonly label: string;
  readonly alternate?: true;
}

export interface ArcFigure {
  readonly nodes: readonly string[];
  readonly positions?: readonly number[];
  readonly edges: readonly Edge[];
  readonly directed: boolean;
}

export const listFigures = {
  candidate: {
    ordered: false,
    rows: [
      ['anchor', '걸었'],
      ['core_mapping'],
      ['consumption'],
      ['decision'],
      ['origins'],
    ],
  },
  dependencies: {
    ordered: false,
    rows: [
      ['kfind-cli', 'kfind-search'],
      ['kfind-wasm · kfind-sqlite', 'kfind'],
      ['kfind-search · kfind', 'kfind-query · kfind-matcher'],
      ['kfind-query · kfind-matcher', 'kfind-morph · kfind-data'],
    ],
  },
  anchors: {
    ordered: false,
    rows: [
      ['걷-', '걷고 · 걷는 · 걷지 · 걷겠'],
      ['걸- + 어', '걸어 · 걸었'],
      ['걸- + 으', '걸으 · 걸은 · 걸을'],
    ],
  },
  particles: {
    ordered: false,
    rows: [
      ['학교에서는', '학교 · 에서 · 는'],
      ['길로', '길 · 로'],
      ['집로', '집 · 로'],
    ],
  },
  pipeline: {
    ordered: true,
    rows: [['v:걷다'], ['길을 걸었다.'], ['걸었 + 다'], ['걸었다 · [7, 16)']],
  },
  competition: {
    ordered: false,
    rows: [['산길 / NNG + 을 / JKO'], ['산 / NNG + 길 / NNG + 을 / JKO']],
  },
  recovery: {
    ordered: true,
    rows: [['학 교에서'], ['학교에서'], ['학 교 · 학 교에서']],
  },
  projection: {
    ordered: false,
    rows: [
      ['🙂가 (NFD)', '[4, 10)'],
      ['🙂가 (NFC)', '[4, 7)'],
      ['🙂가 (UTF-16)', '[2, 4)'],
    ],
  },
} satisfies Record<string, ListFigure>;

export const arcFigures = {
  ending: {
    nodes: ['VV', 'EP · 1', 'EP · 2', 'EC'],
    edges: [
      { from: 0, to: 1, rise: 29, label: '었 / EP' },
      { from: 1, to: 2, rise: 29, label: '겠 / EP' },
      { from: 2, to: 3, rise: 29, label: '지만 / EC' },
    ],
    directed: true,
  },
  lattice: {
    nodes: ['0', '3', '6', '9'],
    edges: [
      { from: 0, to: 1, rise: 27, label: '산 / NNG', alternate: true },
      { from: 1, to: 2, rise: 27, label: '길 / NNG', alternate: true },
      { from: 0, to: 2, rise: 71, label: '산길 / NNG' },
      { from: 2, to: 3, rise: 27, label: '을 / JKO' },
    ],
    directed: false,
  },
  syntax: {
    nodes: ['아름다운', '그림을', '전시했다'],
    edges: [
      { from: 0, to: 1, rise: 39, label: 'modifier' },
      { from: 1, to: 2, rise: 39, label: 'object' },
    ],
    directed: true,
  },
  phrase: {
    nodes: ['0', '6', '7', '16'],
    positions: [0, 6 / 16, 7 / 16, 1],
    edges: [
      { from: 0, to: 3, rise: 73, label: 'phrase' },
      { from: 0, to: 1, rise: 28, label: '길을' },
      { from: 2, to: 3, rise: 28, label: '걸었다' },
    ],
    directed: false,
  },
} satisfies Record<string, ArcFigure>;
