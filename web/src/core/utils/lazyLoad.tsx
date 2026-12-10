import { type ComponentType, type FC, lazy, Suspense } from 'react';
import { Fallback } from '../components/Fallback';

/** Loads a page in its own chunk and shows the fallback meanwhile. */
export function lazyLoad(load: () => Promise<{ default: ComponentType }>): FC {
  const Component = lazy(load);
  return () => (
    <Suspense fallback={<Fallback />}>
      <Component />
    </Suspense>
  );
}
