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
    'Latest Korean Morphology Search Benchmarks | kfind',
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
    'Search 걷다 and find 걷고, 걸어, and 걸었다. kfind is a fast Korean lemma and inflection search engine for files, source code, and documentation through its CLI, Rust, and WebAssembly interfaces.',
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
  'playground.precision.label': 'Contextual precision',
  'playground.precision.morphology': 'Morphology',
  'playground.precision.syntax': 'Syntax Precision',
  'playground.precision.syntaxDescription':
    'Check the syntax of a single Smart atom.',
  'playground.precision.frame': 'Frame Precision',
  'playground.precision.frameDescription':
    'Check syntax together with Korean Basic Dictionary frames.',
  'playground.recovery.label': 'Input recovery',
  'playground.recovery.off': 'Off',
  'playground.recovery.conservative': 'Conservative',
  'playground.recovery.conservativeDescription':
    'Returns the same spans as Off while no recovery rule meets the acceptance criteria.',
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
    'See available morphology, syntax, frames, and recovery evidence in the results and Raw JSON.',
  'playground.error.literal':
    'Literal cannot be combined with contextual precision or input recovery.',
  'playground.error.boundary':
    'Select the Smart boundary to use contextual precision.',
  'playground.loading.engine': 'Loading the extended search engine…',
  'playground.loading.component':
    'Checking the component resource for syntax or recovery…',
  'playground.loading.frame':
    'Downloading and verifying Korean Basic Dictionary frames…',
  'playground.result.repair': 'Repaired analysis',
  'playground.result.partial': 'Contextual analysis incomplete',
  'playground.result.evidence': 'See decisions and evidence in Raw JSON.',
};
