import type {
  AdvancedSearchRequest,
  AdvancedSearchResponse,
} from './playground-advanced-search';

import { siteAssetHref } from './app/site-build';
import workerUrl from './playground-advanced-search.worker?worker&url';

interface SearchTask {
  readonly request: AdvancedSearchRequest;
  readonly onResponse: (response: AdvancedSearchResponse) => void;
}

export function createSearchWorker() {
  let worker: Worker | undefined;
  let current: SearchTask | undefined;
  let pending: SearchTask | undefined;
  let sequence = 0;

  function send(task: SearchTask): void {
    worker ??= open();
    current = task;
    worker.postMessage(task.request);
  }

  function open(): Worker {
    const opened = new Worker(siteAssetHref(workerUrl), { type: 'module' });
    opened.addEventListener(
      'message',
      (event: MessageEvent<AdvancedSearchResponse>) => {
        const response = event.data;
        if (current?.request.id !== response.id) {
          return;
        }
        const finished = current;
        if (pending === undefined) {
          finished.onResponse(response);
        }
        if (!('loading' in response)) {
          current = undefined;
          if (pending !== undefined) {
            const next = pending;
            pending = undefined;
            send(next);
          }
        }
      },
    );
    opened.addEventListener('error', (event) => {
      const failed = pending ?? current;
      opened.terminate();
      worker = undefined;
      current = undefined;
      pending = undefined;
      if (failed !== undefined) {
        failed.onResponse({
          id: failed.request.id,
          error:
            event.message === ''
              ? 'Search worker failed to load'
              : event.message,
        });
      }
    });
    return opened;
  }

  return {
    search(
      request: Omit<AdvancedSearchRequest, 'id'>,
      onResponse: SearchTask['onResponse'],
    ): void {
      sequence += 1;
      const task = { request: { ...request, id: sequence }, onResponse };
      if (current === undefined) {
        send(task);
      } else {
        pending = task;
      }
    },
    discardPending(): void {
      pending = undefined;
    },
    dispose(): void {
      worker?.terminate();
    },
  };
}
