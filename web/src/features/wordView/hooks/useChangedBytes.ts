import { useEffect, useRef, useState } from 'react';
import { CHANGE_SHOWN_MS } from '../constants';
import { changedBytes, type Read } from '../utils/words';

const NONE: ReadonlySet<number> = new Set();

/**
 * The bytes that changed between two reads of the same section, for a moment after the read
 * that showed it: their indices in the section. `key` names what is read (the network and the
 * section): bytes of another one are not compared. `bytes` is the section from byte `first` on.
 */
export function useChangedBytes(key: string, first: number, bytes: number[]): ReadonlySet<number> {
  const before = useRef<{ key: string; read: Read } | null>(null);
  const [marks, setMarks] = useState<{ key: string; until: Map<number, number> }>({
    key,
    until: new Map(),
  });

  useEffect(() => {
    // Nothing read yet (a new range is on its way) says nothing about what changed.
    if (bytes.length === 0) return;
    const now: Read = { first, bytes };
    const last = before.current?.key === key ? before.current.read : null;
    before.current = { key, read: now };
    const changed = changedBytes(last, now);
    if (changed.length === 0) return;
    const until = Date.now() + CHANGE_SHOWN_MS;
    setMarks(marks => {
      const next = new Map(marks.key === key ? marks.until : []);
      for (const at of changed) next.set(at, until);
      return { key, until: next };
    });
  }, [key, first, bytes]);

  // A mark goes when its time is over, also when nothing is read any more.
  useEffect(() => {
    if (marks.until.size === 0) return;
    const soonest = Math.min(...marks.until.values());
    const timer = setTimeout(
      () => {
        const now = Date.now();
        setMarks(marks => ({
          key: marks.key,
          until: new Map([...marks.until].filter(([, until]) => until > now)),
        }));
      },
      Math.max(0, soonest - Date.now()) + 20,
    );
    return () => clearTimeout(timer);
  }, [marks]);

  if (marks.key !== key || marks.until.size === 0) return NONE;
  return new Set(marks.until.keys());
}
