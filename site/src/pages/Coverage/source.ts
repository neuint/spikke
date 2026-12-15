// What the coverage page needs of rust/tests/cli.rs: the names of its tests, where each is, and
// which are ignored. Pure functions of the file's text: rsbuild.config.ts runs them on cli.rs at
// build time (the page gets the lines as `TEST_LINES`, not the file, and the build fails when a
// case of the catalogue has no line), and the site test runs them on the file it reads, so a test
// added or renamed there shows here at once.

/** Where the file is on GitHub, the base of the links to a test's line. */
export const SOURCE_URL = 'https://github.com/neuint/spikke/blob/main/rust/tests/cli.rs';

const FUNCTION = /^(?:pub\s+)?(?:async\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)/;

/** Every `fn` that follows a `#[test]` line, with the attributes between them allowed. */
export function testNames(source: string): string[] {
  return tests(source).map(found => found.name);
}

/** The reason of every `#[ignore = "…"]` test, by the test's name. */
export function ignoredTests(source: string): Map<string, string> {
  const reasons = new Map<string, string>();
  for (const found of tests(source)) {
    if (found.ignore !== undefined) reasons.set(found.name, found.ignore);
  }
  return reasons;
}

/** The line (from 1) of `fn <name>` in `source`, or 0 when there is none. */
export function lineOf(source: string, name: string): number {
  const lines = source.split('\n');
  for (let at = 0; at < lines.length; at += 1) {
    const found = FUNCTION.exec(lines[at].trim());
    if (found && found[1] === name) return at + 1;
  }
  return 0;
}

/**
 * The line of `fn <name>` in `source` for each of `names`, by name. Throws an error that names
 * every one of them that has no line: the page would link it nowhere.
 */
export function linesOf(source: string, names: string[]): Record<string, number> {
  const lines: Record<string, number> = {};
  const missing: string[] = [];
  for (const name of names) {
    const line = lineOf(source, name);
    if (line === 0) missing.push(name);
    else lines[name] = line;
  }
  if (missing.length > 0) {
    throw new Error(
      `rust/tests/cli.rs has no fn for these cases of the coverage catalogue: ${missing.join(', ')}`,
    );
  }
  return lines;
}

interface FoundTest {
  name: string;
  /** The reason of an `#[ignore = "…"]`, or an empty string for a bare `#[ignore]`. */
  ignore?: string;
}

function tests(source: string): FoundTest[] {
  const found: FoundTest[] = [];
  // The attribute lines since the last item, in any order; a comment or a blank line between
  // them and the fn does not end the run.
  let attributes: string[] = [];
  for (const raw of source.split('\n')) {
    const line = raw.trim();
    if (line.startsWith('#[')) {
      attributes.push(line);
    } else if (line === '' || line.startsWith('//')) {
      // Kept: the run goes on.
    } else {
      const name = FUNCTION.exec(line)?.[1];
      if (name && attributes.includes('#[test]')) {
        const ignore = attributes.find(attribute => attribute.startsWith('#[ignore'));
        found.push({ name, ignore: ignore === undefined ? undefined : reasonOf(ignore) });
      }
      attributes = [];
    }
  }
  return found;
}

/** The reason in an `#[ignore = "…"]`, with its escapes read; empty for a bare `#[ignore]`. */
function reasonOf(attribute: string): string {
  const quoted = /"((?:[^"\\]|\\.)*)"/.exec(attribute)?.[1] ?? '';
  return quoted.replace(/\\(.)/g, '$1');
}
