import {
  type ReactNode,
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from 'react';
import { createPortal } from 'react-dom';
import { Text } from '../ds';

// A function's declaration whose parameters can be asked about: a click on one opens what it is.
// The library has a tooltip (one line, on hover) and no popup that a click opens, so this one is
// the site's own, in the library's colours (`site.css`).

/** A parameter of a function: its name and type as the source declares them, and what to pass. */
export type Param = { name: string; type: string; about: string };

/** A function as its source declares it. */
export type Declaration = { name: string; params: Param[]; returns?: string };

/** A declaration with what the function does. */
export type FunctionDoc = Declaration & { does: string };

/** Text in which `backticks` mark code: the pieces, in order. */
export function codeSpans(text: string): { code: boolean; text: string }[] {
  return text
    .split('`')
    .map((piece, index) => ({ code: index % 2 === 1, text: piece }))
    .filter(piece => piece.text !== '');
}

/** Text in which `backticks` mark code, as the page shows it. */
export function withCode(text: string): ReactNode {
  return codeSpans(text).map((piece, index) =>
    piece.code ? (
      <Text key={index} variant="code" typing={false}>
        {piece.text}
      </Text>
    ) : (
      piece.text
    ),
  );
}

/** Pixels between a parameter and its popup, and between the popup and the window's edge. */
const GAP = 6;

type Place = { left: number; top: number };

/** Where a popup of this size goes for an anchor: under it, or above when only that fits. */
function placeFor(anchor: DOMRect, width: number, height: number): Place {
  const room = document.documentElement.clientWidth;
  const left = Math.max(GAP, Math.min(anchor.left, room - width - GAP));
  const below = anchor.bottom + GAP;
  const above = anchor.top - GAP - height;
  const top = below + height > window.innerHeight && above >= 0 ? above : below;
  return { left: left + window.scrollX, top: top + window.scrollY };
}

/**
 * What a parameter is, beside the parameter. It is drawn in the page's body, not where the
 * parameter is: a table scrolls sideways in a box of its own, which would cut it off.
 */
function ParamPopup({
  id,
  anchor,
  param,
  of,
  onClose,
}: {
  id: string;
  anchor: HTMLElement;
  param: Param;
  of: string;
  onClose: () => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<Place | null>(null);
  useLayoutEffect(() => {
    const settle = () => {
      const popup = box.current;
      if (!popup) return;
      setPlace(placeFor(anchor.getBoundingClientRect(), popup.offsetWidth, popup.offsetHeight));
    };
    settle();
    window.addEventListener('resize', settle);
    return () => window.removeEventListener('resize', settle);
  }, [anchor]);
  useEffect(() => {
    const pressed = (event: PointerEvent) => {
      const target = event.target;
      if (!(target instanceof Node)) return;
      if (!box.current?.contains(target) && !anchor.contains(target)) onClose();
    };
    const typed = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      onClose();
      anchor.focus();
    };
    // The page's own scroll moves the popup with its parameter; a table's doesn't.
    const scrolled = (event: Event) => {
      if (event.target !== document) onClose();
    };
    document.addEventListener('pointerdown', pressed);
    document.addEventListener('keydown', typed);
    document.addEventListener('scroll', scrolled, true);
    return () => {
      document.removeEventListener('pointerdown', pressed);
      document.removeEventListener('keydown', typed);
      document.removeEventListener('scroll', scrolled, true);
    };
  }, [anchor, onClose]);
  return createPortal(
    <div
      ref={box}
      id={id}
      role="status"
      className="param-popup"
      style={place ?? { visibility: 'hidden' }}>
      <div className="param-popup-head">
        {param.name}: {param.type}
      </div>
      <div className="param-popup-of">parameter of {of}</div>
      <p>{withCode(param.about)}</p>
    </div>,
    document.body,
  );
}

/**
 * A function's declaration, `name(parameter: Type, …) -> Type`. Each parameter's name is a
 * button: a click shows what the parameter is, and a second click, a click elsewhere or Escape
 * puts it away.
 */
export function Signature({ of: declaration }: { of: Declaration }) {
  const [open, setOpen] = useState<{ index: number; anchor: HTMLElement } | null>(null);
  const close = useCallback(() => setOpen(null), []);
  const id = useId();
  const last = declaration.params.length - 1;
  return (
    <code className="signature">
      <span className="signature-name">{declaration.name}</span>(
      {declaration.params.length === 0 && ')'}
      {declaration.params.map((param, index) => (
        <span key={param.name}>
          <span className="signature-part">
            <button
              type="button"
              className="param"
              title={`What ${param.name} is`}
              aria-expanded={open?.index === index}
              aria-controls={open?.index === index ? id : undefined}
              onClick={event => {
                const anchor = event.currentTarget;
                setOpen(open?.index === index ? null : { index, anchor });
              }}>
              {param.name}
            </button>
            <span className="signature-type">: {param.type}</span>
            {index < last ? ',' : ')'}
          </span>
          {index < last && ' '}
        </span>
      ))}
      {declaration.returns && (
        <>
          {' '}
          <span className="signature-part signature-type">-&gt; {declaration.returns}</span>
        </>
      )}
      {open && (
        <ParamPopup
          key={open.index}
          id={id}
          anchor={open.anchor}
          param={declaration.params[open.index]}
          of={declaration.name}
          onClose={close}
        />
      )}
    </code>
  );
}
