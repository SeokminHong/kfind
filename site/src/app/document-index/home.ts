import type { DocumentGroupIndex } from './types';

import { RoutePath } from '../route-path';

import { page } from './types';

export const homeGroup: DocumentGroupIndex = {
  labelKey: 'navigation.primary.home',
  categories: [
    {
      pages: [
        page(
          RoutePath.Overview,
          '개요',
          'Overview',
          'kfind의 검색 방식과 반환 범위, 지원하는 실행 환경입니다.',
          'How kfind searches, what it returns, and where it runs.',
          [
            ['product-purpose', '검색 예제', 'A search example'],
            ['usage-profiles', '사용 환경', 'Where kfind runs'],
            ['grammar-scope', '검색 범위', 'What a search can match'],
            ['search-directed-morphology', '검색 실행', 'How search runs'],
          ],
        ),
      ],
    },
  ],
};
