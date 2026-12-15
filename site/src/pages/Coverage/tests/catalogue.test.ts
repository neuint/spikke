/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { CATALOGUE, type Mode } from '../catalogue';
import { ignoredTests, lineOf, linesOf, testNames } from '../source';

const cli = readFileSync(resolve(__dirname, '../../../../../rust/tests/cli.rs'), 'utf8');

const SMALL = `
use std::fs;

fn helper() {}

#[test]
fn plain() {}

/// A doc comment.
#[test]
#[ignore = "bug: it \\"fails\\""]
fn ignored_one() {
    let x = 1;
}

#[test]
#[should_panic]
fn third() {}

fn not_a_test() {}

#[ignore = "bug: first"]
#[test]
fn ignored_first() {}

    #[test]
    // a plain comment
    fn commented() {}
`;

describe('testNames and lineOf', () => {
  it('finds every fn that follows a #[test], attributes between allowed', () => {
    expect(testNames(SMALL)).toEqual([
      'plain',
      'ignored_one',
      'third',
      'ignored_first',
      'commented',
    ]);
  });

  it('does not take a helper fn', () => {
    expect(testNames(SMALL)).not.toContain('helper');
    expect(testNames(SMALL)).not.toContain('not_a_test');
  });

  it('gives the line of the fn', () => {
    expect(lineOf(SMALL, 'plain')).toBe(7);
    expect(lineOf(SMALL, 'ignored_one')).toBe(12);
    expect(lineOf(SMALL, 'commented')).toBe(28);
    expect(lineOf(SMALL, 'missing')).toBe(0);
  });

  it('gives the line of every name, and fails naming those without one', () => {
    expect(linesOf(SMALL, ['plain', 'commented'])).toEqual({ plain: 7, commented: 28 });
    expect(() => linesOf(SMALL, ['plain', 'gone', 'moved'])).toThrow(
      'rust/tests/cli.rs has no fn for these cases of the coverage catalogue: gone, moved',
    );
  });

  it('reads the reason of an ignored test', () => {
    const reasons = ignoredTests(SMALL);
    expect([...reasons.keys()]).toEqual(['ignored_one', 'ignored_first']);
    expect(reasons.get('ignored_one')).toBe('bug: it "fails"');
    expect(reasons.get('ignored_first')).toBe('bug: first');
  });
});

const RUN_MODES: Mode[] = ['one file', 'shards together', 'processes', 'replicas', 'monitor'];

describe('the catalogue of the end-to-end tests', () => {
  const names = CATALOGUE.map(entry => entry.name);

  it('has one entry for every #[test] of rust/tests/cli.rs, and no other', () => {
    const tests = new Set(testNames(cli));
    const listed = new Set(names);
    const missing = [...tests].filter(name => !listed.has(name));
    const extra = [...listed].filter(name => !tests.has(name));
    expect({ missing, extra }).toEqual({ missing: [], extra: [] });
  });

  it('names no test twice', () => {
    const repeated = names.filter((name, at) => names.indexOf(name) !== at);
    expect(repeated).toEqual([]);
  });

  it('has a line in the source for every case, as the build asks', () => {
    expect(() => linesOf(cli, names)).not.toThrow();
  });

  it('finds every test once in the source', () => {
    for (const name of names) {
      const lines = cli.split('\n').filter(line => line.startsWith(`fn ${name}(`));
      expect(lines, name).toHaveLength(1);
      expect(lineOf(cli, name), name).toBeGreaterThan(0);
    }
  });

  it('lists a tier for every case that runs', () => {
    for (const entry of CATALOGUE) {
      if (RUN_MODES.includes(entry.mode)) {
        expect(entry.tiers.length, entry.name).toBeGreaterThan(0);
      }
    }
  });

  it('has no tier twice in a case', () => {
    for (const entry of CATALOGUE) {
      expect(new Set(entry.tiers).size, entry.name).toBe(entry.tiers.length);
    }
  });

  it('describes every case', () => {
    for (const entry of CATALOGUE) {
      expect(entry.scenario.length, entry.name).toBeGreaterThan(20);
      expect(entry.checks.length, entry.name).toBeGreaterThan(0);
      for (const check of entry.checks) expect(check.length, entry.name).toBeGreaterThan(0);
    }
  });

  it('gives every case the detail of its own picture', () => {
    for (const entry of CATALOGUE) {
      expect(entry.detail.kind, entry.name).toBe(entry.picture);
    }
  });

  it('marks as ignored exactly the tests that are, with their reasons', () => {
    const listed = new Map<string, string>();
    for (const entry of CATALOGUE) {
      if (entry.ignored !== undefined) listed.set(entry.name, entry.ignored);
    }
    expect(Object.fromEntries(listed)).toEqual(Object.fromEntries(ignoredTests(cli)));
  });

  it('marks a votes case as voting exactly when a shard has several replicas', () => {
    for (const entry of CATALOGUE) {
      if (entry.detail.kind === 'votes') {
        const grouped = entry.detail.shards.some(shard => shard.replicas.length > 1);
        expect(entry.voting, entry.name).toBe(grouped);
      }
    }
  });

  it('lists as tierUnchecked only tiers the case runs in', () => {
    for (const entry of CATALOGUE) {
      for (const tier of entry.tierUnchecked ?? []) {
        expect(entry.tiers, entry.name).toContain(tier);
      }
    }
  });

  it('keeps the groups together', () => {
    const seen: string[] = [];
    for (const entry of CATALOGUE) {
      if (seen[seen.length - 1] !== entry.group) {
        expect(seen, `${entry.group} comes back after another group`).not.toContain(entry.group);
        seen.push(entry.group);
      }
    }
  });
});
