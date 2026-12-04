import { useEffect, useRef, useState } from 'react';

type State = 'online' | 'offline' | 'reconnecting';

export function useBackendConnection(sync: (signal: AbortSignal, recovering: boolean) => Promise<boolean>, needsPolling: boolean) {
  const [state, setState] = useState<State>('online');
  const [recent, setRecent] = useState(false);
  const [elapsed, setElapsed] = useState(false);
  const status = useRef<State>('online');
  const syncRef = useRef(sync);
  syncRef.current = sync;
  const polling = useRef(needsPolling);
  polling.current = needsPolling;
  const actions = useRef({ retry: () => {}, networkError: () => {} });

  useEffect(() => {
    const lifetime = new AbortController();
    let timer: number | undefined, long: number | undefined, success: number | undefined;
    let pending = false, resync = false;
    const update = (next: State) => {
      status.current = next;
      setState(next);
    };
    function disconnected() {
      if (status.current !== 'online') return;
      window.clearTimeout(success);
      setRecent(false);
      setElapsed(false);
      long = window.setTimeout(() => setElapsed(true), 10_000);
      update('offline');
    }
    async function probe() {
      if (pending || lifetime.signal.aborted) return;
      window.clearTimeout(timer);
      pending = true;
      const recovering = status.current !== 'online';
      if (recovering) update('reconnecting');
      try {
        const response = await fetch('/devbox-ping', { cache: 'no-store',
          signal: AbortSignal.any([lifetime.signal, AbortSignal.timeout(2000)]) });
        if (response.status !== 204) throw new Error();
        if (lifetime.signal.aborted) return;
        const connecting = status.current !== 'online';
        if (connecting || polling.current || resync) {
          resync = false;
          const synced = await syncRef.current(AbortSignal.any([lifetime.signal, AbortSignal.timeout(2000)]), connecting);
          if (lifetime.signal.aborted) return;
          if (!synced) {
            if (connecting) update('offline');
            return;
          }
        }
        if (connecting) {
          window.clearTimeout(long);
          setRecent(true);
          success = window.setTimeout(() => setRecent(false), 2000);
        }
        update('online');
      } catch {
        if (lifetime.signal.aborted) return;
        disconnected();
        update('offline');
      } finally {
        pending = false;
        if (!lifetime.signal.aborted) timer = window.setTimeout(probe, 3000);
      }
    }
    function retry() { resync = true; void probe(); }
    function networkError() { disconnected(); void probe(); }
    actions.current = { retry, networkError };
    const hot = import.meta.hot;
    hot?.on('vite:ws:disconnect', networkError);
    hot?.on('vite:ws:connect', retry);
    timer = window.setTimeout(probe, 3000);
    return () => {
      lifetime.abort();
      window.clearTimeout(timer);
      window.clearTimeout(long);
      window.clearTimeout(success);
      hot?.off('vite:ws:disconnect', networkError);
      hot?.off('vite:ws:connect', retry);
    };
  }, []);
  return { state, recent, elapsed, retry: () => actions.current.retry(), networkError: () => actions.current.networkError() };
}
