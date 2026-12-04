import type { DocumentTranslationKey } from './translations.ko';

export const englishTranslation: Readonly<
  Record<DocumentTranslationKey, string>
> = {
  'common.brand.document_suffix': 'Docs',
  'common.brand.home_aria': 'kfind documentation home',
  'common.footer.license': 'Licenses',
  'common.header.external_aria': 'External documentation',
  'common.header.primary_aria': 'Primary documentation',
  'common.header.playground': 'Playground',
  'common.language.aria': 'Document language',
  'common.language.english': 'English',
  'common.language.korean': '한국어',
  'common.loading.document': 'Loading documentation…',
  'common.mobile_navigation.site_trigger': 'Site menu',
  'common.mobile_navigation.trigger': 'Documentation menu',
  'common.navigation.next_page': 'Next page',
  'common.navigation.page_aria': 'Document page navigation',
  'common.navigation.previous_page': 'Previous page',
  'common.navigation.toc_aria': 'Documentation table of contents',
  'common.skip_to_content': 'Skip to content',
  'common.version.aria': 'Documentation version',
  'common.version.latest': '{{version}} (latest published)',
  'common.version.development': 'Development',
  'metadata.analysis.description':
    'The morphology model that compiles query lemmas into searchable plans.',
  'metadata.analysis.title': 'Morphology',
  'metadata.agents.description':
    'The deterministic morphology-search contract for coding agents.',
  'metadata.agents.title': 'Agent integration',
  'metadata.architecture.description':
    'The compile, anchor scan, local verification, and output architecture.',
  'metadata.architecture.title': 'Architecture',
  'metadata.benchmark_comparisons.browser_title':
    'kfind vs. Korean Morphological Analyzers: Quality and Performance',
  'metadata.benchmark_performance.browser_title':
    'kfind Performance Measurement: Throughput, Startup, and Memory',
  'metadata.benchmarks.browser_title':
    'Korean Morphology Search Benchmarks | kfind',
  'metadata.benchmarks.description':
    'Quality and performance contracts with raw and contract-adjusted metrics.',
  'metadata.benchmarks.title': 'Benchmarks',
  'metadata.getting_started.description':
    'Installation and the first lemma-aware search.',
  'metadata.getting_started.title': 'Getting started',
  'metadata.glossary.description':
    'Definitions for search, Korean grammar, and benchmark metrics.',
  'metadata.glossary.title': 'Glossary',
  'metadata.not_found.description':
    'The requested kfind documentation path does not exist.',
  'metadata.not_found.title': 'Page not found',
  'metadata.optimization.description':
    'Bounded compilation, byte scanning, resource loading, and streaming design.',
  'metadata.optimization.title': 'Optimization',
  'metadata.options.description':
    'Query grammar, expansion, boundary, POS, normalization, and phrase options.',
  'metadata.options.title': 'Query and options',
  'metadata.irregulars.browser_title':
    'Korean Irregular Inflection Search | kfind',
  'metadata.overview.browser_title':
    'kfind | Korean Lemma & Inflection Search Engine',
  'metadata.overview.description':
    'kfind searches Korean text by lemma and part of speech and returns matching source ranges. It is available through the CLI, Rust, JavaScript, and WebAssembly.',
  'metadata.overview.title': 'Korean morphology search',
  'metadata.playground.description':
    'Run the kfind WebAssembly search engine in the browser.',
  'metadata.playground.title': 'Playground',
  'metadata.query_language.browser_title':
    'kfind Korean Morphology Query Syntax',
  'metadata.recipes.browser_title':
    'Search Korean Verb Conjugations in Files | kfind',
  'metadata.social_image_alt': 'kfind · Korean morphology search',
  'navigation.primary.agents': 'Agents',
  'navigation.primary.benchmarks': 'Benchmarks',
  'navigation.primary.cli': 'CLI',
  'navigation.primary.get_started': 'Get Started',
  'navigation.primary.home': 'Home',
  'navigation.primary.internals': 'Internals',
  'navigation.primary.reference': 'Reference',
  'navigation.item.agents': 'Agent integration',
  'navigation.item.analysis': 'Morphology',
  'navigation.item.architecture': 'Architecture',
  'navigation.item.benchmarks': 'Benchmarks',
  'navigation.item.getting_started': 'Getting started',
  'navigation.item.glossary': 'Glossary',
  'navigation.item.optimization': 'Optimization',
  'navigation.item.options': 'Query and options',
  'navigation.item.overview': 'Overview',
  'navigation.item.playground': 'Playground',
  'navigation.section.agents.automation': 'Automation patterns',
  'navigation.section.agents.contract': 'Integration contract',
  'navigation.section.agents.search_primitive': 'Search primitive',
  'navigation.section.agents.skill_installation': 'Skill installation',
  'navigation.section.agents.supported_agents': 'Supported agents',
  'navigation.section.agents.workflow': 'Recommended workflow',
  'navigation.section.analysis.derivation': 'Derivation and compounds',
  'navigation.section.analysis.direction': 'Analysis direction',
  'navigation.section.analysis.endings': 'Endings and prefinal endings',
  'navigation.section.analysis.irregulars': 'Irregulars and contractions',
  'navigation.section.analysis.lexicons': 'Lexicon layers',
  'navigation.section.analysis.particles': 'Particles and allomorphs',
  'navigation.section.analysis.structural': 'Local structural verification',
  'navigation.section.architecture.lanes': 'Query and corpus lanes',
  'navigation.section.architecture.output': 'Parallel traversal and output',
  'navigation.section.architecture.phrase': 'Phrase-span join',
  'navigation.section.architecture.programs': 'Candidate programs',
  'navigation.section.architecture.surfaces': 'Execution surfaces',
  'navigation.section.architecture.verification': 'Local verification',
  'navigation.section.benchmarks.canonical': 'Canonical quality',
  'navigation.section.benchmarks.contract': 'Raw and contract metrics',
  'navigation.section.benchmarks.performance': 'Performance units',
  'navigation.section.benchmarks.query_matrix': 'Query-matrix quality',
  'navigation.section.benchmarks.robust': 'Robust quality',
  'navigation.section.benchmarks.scope': 'Evaluation scope',
  'navigation.section.benchmarks.sources': 'Source evidence',
  'navigation.section.getting_started.agent_skill': 'Agent integration',
  'navigation.section.getting_started.automation_output': 'Automation output',
  'navigation.section.getting_started.cli_installation': 'CLI installation',
  'navigation.section.getting_started.first_search': 'Lemma search',
  'navigation.section.getting_started.npm_installation': 'npm installation',
  'navigation.section.getting_started.pos_phrase':
    'POS, phrase, and alternative search',
  'navigation.section.glossary.execution': 'Execution',
  'navigation.section.glossary.grammar': 'Korean grammar',
  'navigation.section.glossary.quality': 'Quality metrics',
  'navigation.section.glossary.resource': 'Resources',
  'navigation.section.glossary.search': 'Search input',
  'navigation.section.optimization.anchors': 'Anchors and matchers',
  'navigation.section.optimization.cost': 'Cost separation',
  'navigation.section.optimization.limits': 'Plan limits',
  'navigation.section.optimization.metrics': 'Metric boundaries',
  'navigation.section.optimization.resources': 'Resource initialization',
  'navigation.section.optimization.scan': 'Scan path',
  'navigation.section.options.boundary': 'Boundary policy',
  'navigation.section.options.expansion': 'Morphological expansion',
  'navigation.section.options.input_output': 'Input and output',
  'navigation.section.options.normalization_phrase':
    'Normalization, phrase distance, and alternatives',
  'navigation.section.options.pos': 'Part-of-speech system',
  'navigation.section.options.query_plan': 'Default query plan',
  'navigation.section.overview.grammar_scope': 'Korean grammar scope',
  'navigation.section.overview.product_purpose': 'Product purpose',
  'navigation.section.overview.search_model': 'Search-directed morphology',
  'navigation.section.overview.usage_profiles': 'Usage profiles',
  'pipeline.anchors': 'Source anchors',
  'pipeline.caption':
    'Scan highlights where anchors occur in the source. Verify and Output show matches returned by the engine. Ranges use JavaScript string indices with exclusive ends.',
  'pipeline.compile.anchors': 'Anchors in this example',
  'pipeline.compile.literal':
    'Use the full query as the string to find in the source.',
  'pipeline.compile.morphology':
    'The dictionary and morphology rules prepare candidates. Each has a string to find first (an anchor) and rules for what may follow, such as particles or endings.',
  'pipeline.core': 'Core span',
  'pipeline.emit': 'Source matches: {{count}}',
  'pipeline.empty': 'No ranges were returned.',
  'pipeline.generation.dictionary':
    'The dictionary marks the verb as ㄷ-irregular. Strip the dictionary-form ending 다.',
  'pipeline.generation.alternation':
    'Keep 걷- before 다. Change final ㄷ to ㄹ before 어 and 으.',
  'pipeline.generation.branches':
    'Example anchors and what the verifier checks',
  'pipeline.generation.stem':
    'Find the stem first, then check for an ending such as -고.',
  'pipeline.generation.final':
    'Include the final ending -다 in the anchor and check the word boundary in the source.',
  'pipeline.generation.vowel':
    'Include -어 in the anchor and check possible following text such as 요 or 서.',
  'pipeline.generation.past':
    'Add final ㅆ to the last syllable of 걸어 to build the start of the past form. In 걸었다, the verifier checks the remaining 다 in the source.',
  'pipeline.generation.eu':
    'Find 걸으, the shared prefix of 걸으면 and 걸으니, then check 면 or 니 in the source.',
  'pipeline.incomplete': 'Verification status',
  'pipeline.matches': 'Source match ranges',
  'pipeline.mode': 'Search mode',
  'pipeline.mode.broad':
    'Check particles and endings, and allow matches inside words.',
  'pipeline.mode.exact':
    'Verify morphology and require word boundaries on both sides.',
  'pipeline.mode.literal':
    'Compare the exact sequence of input characters with the source.',
  'pipeline.mode.smart':
    'Check particles, endings, word boundaries, and component structure where required.',
  'pipeline.query': 'Query',
  'pipeline.sample': 'Example',
  'pipeline.sample.boundary': 'Particles and word boundaries',
  'pipeline.sample.inflection': '걷다 → 걸었다',
  'pipeline.sample.phrase': '책 읽다 → 책을 읽었어요',
  'pipeline.scan':
    'The anchors occur {{count}} times in the source. The engine checks candidates where an anchor matches.',
  'pipeline.source': 'Source text',
  'pipeline.stage.compile': 'Prepare',
  'pipeline.stage.emit': 'Output',
  'pipeline.stage.scan': 'Scan',
  'pipeline.stage.verify': 'Verify',
  'pipeline.stages': 'Search stages',
  'pipeline.token': 'Token span',
  'pipeline.verify.anchor': 'Anchor in the token',
  'pipeline.verify.continuation': 'Text after the anchor',
  'pipeline.verify.gap':
    'The matcher joins spans when the gap fits within its limit of {{count}} (a single space here).',
  'pipeline.verify.rules': 'Morphology rules and dictionary sources',
  'playground.precision.label': 'Contextual precision',
  'playground.precision.morphology': 'Morphology',
  'playground.precision.syntax': 'Syntax Precision',
  'playground.precision.syntaxDescription':
    'Checks the syntax of morphology candidates.',
  'playground.precision.frame': 'Frame Precision',
  'playground.precision.frameDescription':
    'Check syntax together with Korean Basic Dictionary frames.',
  'playground.recovery.label': 'Input recovery',
  'playground.recovery.off': 'Off',
  'playground.recovery.exploratory': 'Exploratory · experimental',
  'playground.recovery.exploratoryDescription':
    'Try repairs for typos, spacing, and inflection variants.',
  'playground.detail.label': 'Result detail',
  'playground.detail.basic': 'Basic results',
  'playground.detail.summary': 'Summary evidence',
  'playground.detail.evidence': 'Detailed evidence',
  'playground.detail.summaryDescription':
    'See decisions and reasons for incomplete analysis.',
  'playground.detail.evidenceDescription':
    'Shows morphological origins, recovery edits, and available syntax and frame evidence.',
  'playground.loading.engine': 'Loading the extended search engine…',
  'playground.loading.component':
    'Checking the component resource for syntax or recovery…',
  'playground.loading.frame':
    'Downloading and verifying Korean Basic Dictionary frames…',
  'playground.result.repair': 'Repaired analysis',
  'playground.result.precision': 'Precise analysis',
  'playground.result.partial': 'Contextual analysis incomplete',
  'playground.result.evidence':
    'Returned ranges and verification status appear in Raw JSON.',
};
