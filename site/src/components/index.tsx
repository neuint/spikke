import { type ReactNode, type RefObject, useEffect, useRef, useState } from 'react';
import {
  Accordion,
  Alert,
  Badge,
  Block,
  Button,
  ButtonGroup,
  Card,
  Input,
  Link,
  Table,
  Text,
} from '../ds';

// The parts every page of the site is put together from. All of them are components of the
// design system, arranged; only the drawings in `site.css` are the site's own.

type Tone = 'primary' | 'highlight' | 'secondary' | 'warning' | 'danger';

export type NavGroup = { title: string; links: { id: string; label: string }[] };

/** The page: a list of its sections on the left that follows the reader, the content beside it. */
export function Page({ nav, children }: { nav: NavGroup[]; children: ReactNode }) {
  const [here, setHere] = useState(nav[0]?.links[0]?.id ?? '');
  useEffect(() => {
    const seen = new IntersectionObserver(
      entries => {
        for (const entry of entries) if (entry.isIntersecting) setHere(entry.target.id);
      },
      { rootMargin: '0px 0px -75% 0px' },
    );
    for (const group of nav) {
      for (const link of group.links) {
        const target = document.getElementById(link.id);
        if (target) seen.observe(target);
      }
    }
    return () => seen.disconnect();
  }, [nav]);
  return (
    <div className="page">
      <nav className="nav" aria-label="Sections">
        {nav.map(group => (
          <div key={group.title}>
            <Text variant="caption" type="secondary" typing={false} className="nav-group">
              {group.title}
            </Text>
            {group.links.map(link => (
              <Link
                key={link.id}
                href={`#${link.id}`}
                type={here === link.id ? 'highlight' : 'primary'}
                aria-current={here === link.id ? 'true' : undefined}>
                {link.label}
              </Link>
            ))}
          </div>
        ))}
      </nav>
      <main className="main prose">{children}</main>
    </div>
  );
}

const TAG_TONES: Record<string, Tone> = {
  built: 'primary',
  planned: 'warning',
  proposal: 'warning',
  today: 'primary',
  framework: 'warning',
  replicas: 'highlight',
  monitor: 'secondary',
};

/** A mark beside a title: whether the part is built or planned, or the level it belongs to. */
export function Tag({ children }: { children: string }) {
  return <Badge type={TAG_TONES[children] ?? 'secondary'}>{children}</Badge>;
}

export function Section({
  id,
  title,
  tags = [],
  children,
}: {
  id: string;
  title: string;
  tags?: string[];
  children: ReactNode;
}) {
  return (
    <section id={id} className="section">
      <div className="section-head">
        <Text as="h2" variant="title" typing={false}>
          {title}
        </Text>
        {tags.map(tag => (
          <Tag key={tag}>{tag}</Tag>
        ))}
      </div>
      {children}
    </section>
  );
}

export function H3({ children }: { children: ReactNode }) {
  return (
    <Text variant="heading" type="highlight" typing={false}>
      {children}
    </Text>
  );
}

export function P({ children }: { children: ReactNode }) {
  return (
    <Text type="secondary" typing={false} className="wide">
      {children}
    </Text>
  );
}

/** A side remark, smaller and dimmer than the text around it. */
export function Soft({ children }: { children: ReactNode }) {
  return (
    <Text type="secondary" typing={false} className="wide soft">
      {children}
    </Text>
  );
}

export function Code({ children }: { children: ReactNode }) {
  return (
    <Text variant="code" typing={false}>
      {children}
    </Text>
  );
}

/** A block of code or of program output. */
export function Pre({ children }: { children: string }) {
  return (
    <div className="pre">
      <Block>
        <pre>{children}</pre>
      </Block>
    </div>
  );
}

export function Note({
  tone = 'primary',
  title,
  children,
}: {
  tone?: Tone;
  title?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="stack">
      <Alert type={tone} title={title}>
        {children}
      </Alert>
    </div>
  );
}

/** Detail that most readers can skip: closed until asked for. */
export function More({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="stack">
      <Accordion type="secondary" items={[{ id: title, title, content: children }]} />
    </div>
  );
}

type Row = { key: string; cells: ReactNode[] };

/** A table given as rows of cells; `numeric` names the columns set to the right. */
export function DataTable({
  head,
  rows,
  numeric = [],
}: {
  head: ReactNode[];
  rows: ReactNode[][];
  numeric?: number[];
}) {
  const data: Row[] = rows.map((cells, index) => ({ key: String(index), cells }));
  return (
    <div className="table-scroll">
      <Table<Row>
        type="secondary"
        columns={head.map((title, column) => ({
          key: String(column),
          title,
          align: numeric.includes(column) ? ('right' as const) : ('left' as const),
          render: (row: Row) => row.cells[column],
        }))}
        data={data}
        rowKey={row => row.key}
      />
    </div>
  );
}

/** An interactive block: something to change and watch. */
export function Lab({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Card title={title} type="highlight" className="lab">
      {children}
    </Card>
  );
}

export function Controls({ children }: { children: ReactNode }) {
  return <div className="controls">{children}</div>;
}

/** A text field of the labs; `width` is s, m or l. */
export function Field({
  label,
  value,
  onChange,
  width = 'm',
  placeholder,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  width?: 's' | 'm' | 'l';
  placeholder?: string;
}) {
  return (
    <Input
      className={`w-${width}`}
      size="small"
      label={label}
      value={value}
      onChange={onChange}
      placeholder={placeholder}
      spellCheck={false}
      autoComplete="off"
    />
  );
}

/** One of a few choices, as a row of buttons with the chosen one filled. */
export function Choice<Value extends string | number>({
  label,
  options,
  value,
  onChange,
}: {
  label: string;
  options: { value: Value; label: string }[];
  value: Value;
  onChange: (value: Value) => void;
}) {
  return (
    <fieldset style={{ border: 0, margin: 0, padding: 0 }}>
      <legend className="soft">{label}</legend>
      <ButtonGroup>
        {options.map(option => (
          <Button
            key={option.value}
            size="small"
            variant={option.value === value ? 'solid' : 'bordered'}
            type={option.value === value ? 'highlight' : 'primary'}
            aria-pressed={option.value === value}
            onClick={() => onChange(option.value)}>
            {option.label}
          </Button>
        ))}
      </ButtonGroup>
    </fieldset>
  );
}

/** What a lab computed, as lines of text; an error is shown in its place. */
export function Out({ children, error }: { children?: ReactNode; error?: string }) {
  if (error) {
    return (
      <div className="out error" role="alert">
        {error}
      </div>
    );
  }
  return <div className="out">{children}</div>;
}

/** Runs `compute`; an error it throws becomes the text of the error, to show in its place. */
export function attempt<Value>(compute: () => Value): { value?: Value; error?: string } {
  try {
    return { value: compute() };
  } catch (error) {
    return { error: error instanceof Error ? error.message : String(error) };
  }
}

/** A colour of the page by the name of its CSS variable, for drawing on a canvas. */
export function colour(name: string, alpha = 1): string {
  const value = getComputedStyle(document.documentElement).getPropertyValue(`--${name}`).trim();
  return value.includes(',') ? `rgba(${value}, ${alpha})` : value;
}

/** Whether the reader asked their system for less motion. */
export function prefersStill(): boolean {
  return typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/** A canvas that `draw` paints again after every render of the component that holds it. */
export function useCanvas(
  draw: (context: CanvasRenderingContext2D, canvas: HTMLCanvasElement) => void,
): RefObject<HTMLCanvasElement | null> {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current;
    const context = canvas?.getContext('2d');
    if (canvas && context) draw(context, canvas);
  });
  return ref;
}

/** Calls `step` every `milliseconds` while `running`. */
export function useInterval(step: () => void, milliseconds: number, running: boolean) {
  const latest = useRef(step);
  latest.current = step;
  useEffect(() => {
    if (!running) return;
    const timer = setInterval(() => latest.current(), milliseconds);
    return () => clearInterval(timer);
  }, [milliseconds, running]);
}

/** A drawing: scrolls sideways on a narrow screen instead of shrinking until it can't be read. */
export function Figure({ caption, children }: { caption?: ReactNode; children: ReactNode }) {
  return (
    <figure className="figure">
      <div className="scroll">{children}</div>
      {caption && <figcaption className="soft">{caption}</figcaption>}
    </figure>
  );
}

/** What a page is about, in a frame at its top. */
export function Summary({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Card title={title} type="highlight" className="summary">
      {children}
    </Card>
  );
}

export type Step = { title: string; text: string };

/**
 * Something shown one step at a time: Back, Pause and Next, the step's title and text, then what
 * `children` draws for the step. It moves on by itself every `seconds` until paused, and not at
 * all for a reader who asked for less motion.
 */
export function Stepper({
  title,
  steps,
  seconds,
  children,
}: {
  title: string;
  steps: Step[];
  seconds: number;
  children: (step: number) => ReactNode;
}) {
  const [step, setStep] = useState(0);
  const [playing, setPlaying] = useState(() => !prefersStill());
  const go = (delta: number) => setStep(at => (at + delta + steps.length) % steps.length);
  // The wait starts again after every step, so one taken by hand isn't cut short.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `step` restarts the wait.
  useEffect(() => {
    if (!playing) return;
    const timer = setTimeout(() => setStep(at => (at + 1) % steps.length), seconds * 1000);
    return () => clearTimeout(timer);
  }, [playing, step, seconds, steps.length]);
  return (
    <Lab title={title}>
      <Controls>
        <Button size="small" variant="bordered" onClick={() => go(-1)}>
          Back
        </Button>
        <Button size="small" onClick={() => setPlaying(on => !on)}>
          {playing ? 'Pause' : 'Play'}
        </Button>
        <Button size="small" variant="bordered" onClick={() => go(1)}>
          Next
        </Button>
        <span className="soft">
          step {step + 1} of {steps.length}
        </span>
      </Controls>
      <div className="out caption" aria-live="polite">
        <b>{steps[step].title}</b>
        {'\n'}
        {steps[step].text}
      </div>
      {children(step)}
    </Lab>
  );
}

/**
 * Calls `frame` before every repaint while `running`, with the seconds since the last call
 * (0.1 at most, so a tab that was in the background doesn't jump ahead).
 */
export function useFrames(frame: (seconds: number) => void, running: boolean) {
  const latest = useRef(frame);
  latest.current = frame;
  useEffect(() => {
    if (!running) return;
    let last: number | null = null;
    let request = requestAnimationFrame(function step(now) {
      if (last !== null) latest.current(Math.min(0.1, (now - last) / 1000));
      last = now;
      request = requestAnimationFrame(step);
    });
    return () => cancelAnimationFrame(request);
  }, [running]);
}
