import { toHex } from '@shared/utils';
import { type FC, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { LIST_HEIGHT, MAX_SCROLL_HEIGHT, ROW_HEIGHT } from '../../constants';
import { listWindow, scrollHeight, scrollTopOf } from '../../utils/words';
import * as styles from './WordList.css';
import type { WordListProps } from './WordList.props';

/** A list this tall can't scroll by pixels: see `MAX_SCROLL_HEIGHT`. */
const isScaled = (total: number) => total * ROW_HEIGHT > MAX_SCROLL_HEIGHT;

/**
 * A section as its 32-bit words, one a row. Only the rows in view exist, so the list is as
 * quick for a network of a billion words as for one of a hundred.
 */
export const WordList: FC<WordListProps> = ({
  total,
  wordAt,
  describe,
  isSelected,
  anchor,
  onFirst,
  onSelect,
}) => {
  const scroller = useRef<HTMLDivElement>(null);
  // The first row in view and how far it is moved up. Kept here and not read back from the
  // scroll bar: in a list too tall to scroll by pixels the bar can't say which row it is.
  const [view, setView] = useState({ first: 0, shift: 0 });
  // Where this component last put the scroll bar itself: a scroll event that only reports
  // that is not the user's.
  const placed = useRef<number | null>(null);
  const lastFirst = Math.max(0, total - Math.floor(LIST_HEIGHT / ROW_HEIGHT));

  const goTo = (row: number) => {
    const first = Math.max(0, Math.min(Math.floor(row), lastFirst));
    setView({ first, shift: 0 });
    const top = scrollTopOf(first, total, ROW_HEIGHT, LIST_HEIGHT, MAX_SCROLL_HEIGHT);
    placed.current = top;
    if (scroller.current) scroller.current.scrollTop = top;
  };
  const goToRef = useRef(goTo);
  goToRef.current = goTo;
  const firstRef = useRef(view.first);
  firstRef.current = view.first;

  // biome-ignore lint/correctness/useExhaustiveDependencies: the serial says when to go, and a list of another length starts where it is sent too
  useLayoutEffect(() => {
    goToRef.current(anchor.word);
  }, [anchor.serial, total]);

  useEffect(() => {
    onFirst(view.first);
  }, [onFirst, view.first]);

  // In a list too tall to scroll by pixels one pixel of the bar is many rows, so the wheel
  // moves by rows itself. The listener is added by hand: React's can't stop the scroll.
  useEffect(() => {
    const element = scroller.current;
    if (!element || !isScaled(total)) return;
    const onWheel = (event: WheelEvent) => {
      event.preventDefault();
      const rows =
        Math.sign(event.deltaY) * Math.max(1, Math.round(Math.abs(event.deltaY) / ROW_HEIGHT));
      goToRef.current(firstRef.current + rows);
    };
    element.addEventListener('wheel', onWheel, { passive: false });
    return () => element.removeEventListener('wheel', onWheel);
  }, [total]);

  const onScroll = () => {
    const top = scroller.current?.scrollTop ?? 0;
    if (placed.current !== null && Math.abs(top - placed.current) < 1) return;
    placed.current = null;
    const next = listWindow(top, total, ROW_HEIGHT, LIST_HEIGHT, MAX_SCROLL_HEIGHT);
    setView({ first: next.first, shift: next.shift });
  };

  const inView = Math.ceil(LIST_HEIGHT / ROW_HEIGHT) + 1;
  const count = Math.max(0, Math.min(inView, total - view.first));
  const digits = Math.max(6, String(Math.max(0, total - 1)).length);
  const rows = [];
  for (let index = view.first; index < view.first + count; index++) {
    const word = wordAt(index);
    rows.push(
      <button
        key={index}
        type="button"
        className={styles.row}
        style={{ height: ROW_HEIGHT }}
        data-selected={word ? isSelected(word) : false}
        disabled={!word}
        onClick={() => word && onSelect(word)}>
        <span className={styles.index}>{String(index).padStart(digits, '0')}</span>
        {word ? (
          <>
            <span className={styles.bytes}>
              {word.bytes.map((byte, at) => (
                <span
                  // biome-ignore lint/suspicious/noArrayIndexKey: a word's bytes are told apart by their place only
                  key={at}
                  className={styles.byte[byte.kind]}
                  data-starts={byte.starts}
                  data-changed={byte.changed}>
                  {toHex(byte.value)}
                </span>
              ))}
            </span>
            <span className={styles.value} data-changed={word.bytes.some(byte => byte.changed)}>
              0x{word.value.toString(16).padStart(8, '0')}
            </span>
            <span className={styles.about}>{describe(word)}</span>
          </>
        ) : (
          <span className={styles.about}>…</span>
        )}
      </button>,
    );
  }

  return (
    <div
      ref={scroller}
      className={styles.list}
      style={{ height: LIST_HEIGHT }}
      onScroll={onScroll}
      data-testid="word-list"
      // biome-ignore lint/a11y/noNoninteractiveTabindex: the list scrolls, so the keyboard must reach it
      tabIndex={0}>
      <div style={{ height: scrollHeight(total, ROW_HEIGHT, MAX_SCROLL_HEIGHT) }}>
        <div className={styles.window} style={{ height: LIST_HEIGHT }}>
          <div style={{ transform: `translateY(${view.shift}px)` }}>{rows}</div>
        </div>
      </div>
    </div>
  );
};
