import { useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import '../../site.css';
import { Code, type NavGroup, P, Page, Section } from '../../components';
import { Link, Text } from '../../ds';
import { CaseCard } from './CaseCard';
import { CATALOGUE, type Case } from './catalogue';
import { Matrix, MatrixLegend } from './Matrix';
import { pictureOf } from './pictures';
import { Player } from './pictures/Player';

// The coverage page, coverage.html: every end-to-end test of the binary, from the catalogue. First
// the two ideas the tests are sorted by (the tiers, and replicas that vote), then the matrix of
// what is covered where, then a card for each test, grouped as the catalogue groups them.

const GROUPS: string[] = [];
for (const test of CATALOGUE) if (!GROUPS.includes(test.group)) GROUPS.push(test.group);

const groupId = (group: string) => `group-${group.toLowerCase().replace(/[^a-z0-9]+/g, '-')}`;

const NAV: NavGroup[] = [
  {
    title: 'This page',
    links: [
      { id: 'top', label: 'What this page is' },
      { id: 'about-tiers', label: 'The tiers' },
      { id: 'about-voting', label: 'Voting' },
      { id: 'matrix', label: 'The matrix' },
    ],
  },
  {
    title: 'The tests',
    links: GROUPS.map(group => ({
      id: groupId(group),
      label: `${group} (${CATALOGUE.filter(test => test.group === group).length})`,
    })),
  },
];

// Two made-up cases, for the pictures of the ideas at the top: not tests of the catalogue.
const TIERS_EXAMPLE: Case = {
  name: 'tiers',
  group: '',
  mode: 'one file',
  tiers: ['gpu', 'ram', 'file'],
  voting: false,
  scenario: '',
  checks: [
    'A test that runs in a tier asserts the plan line "tier: gpu", "tier: ram" or "tier: file".',
    'Most compare the bytes the tiers give: a tier must never change what a tick computes.',
  ],
  picture: 'tiers',
  detail: { kind: 'tiers', space: '7x11x13', edges: 3, ticks: 3 },
};

const VOTING_EXAMPLE: Case = {
  name: 'voting',
  group: '',
  mode: 'replicas',
  tiers: ['gpu'],
  voting: true,
  scenario: '',
  checks: [
    'The tests look at what every replica wrote and printed: the committed ticks, the outvoted replica, the files equal to the whole network.',
  ],
  picture: 'votes',
  detail: {
    kind: 'votes',
    space: '7x11x13',
    edges: 3,
    ticks: 4,
    shards: [
      {
        quorum: 2,
        replicas: [{ name: '0a' }, { name: '0b' }, { name: '0c', role: 'lies', fromTick: 2 }],
      },
      { quorum: 2, replicas: [{ name: '1a' }, { name: '1b' }] },
    ],
  },
};

const tiersDrawn = pictureOf(TIERS_EXAMPLE);
const votingDrawn = pictureOf(VOTING_EXAMPLE);

function Coverage() {
  // The cards exist only once React has drawn them, after the browser looked for `#<name>`.
  useEffect(() => {
    const id = decodeURIComponent(window.location.hash.slice(1));
    if (id) document.getElementById(id)?.scrollIntoView({ behavior: 'instant' });
  }, []);
  const ignored = CATALOGUE.filter(test => test.ignored !== undefined).length;
  const unchecked = CATALOGUE.filter(test => (test.tierUnchecked ?? []).length > 0).length;
  return (
    <Page nav={NAV}>
      <Text as="h1" variant="title" id="top" typing={false}>
        spikke: what the end-to-end tests cover
      </Text>
      <p className="lede">
        Every end-to-end test of the <Code>spikke</Code> binary ({CATALOGUE.length} tests of{' '}
        <Code>rust/tests/cli.rs</Code>): what it sets up, what it asserts, in which tiers it runs
        and whether replicas vote. The matrix shows what is covered where, and the gaps, with a row
        for each test; each card plays what its test does, step by step.
        {ignored > 0 ? ` ${ignored} tests are known bugs, ignored for now.` : ''}
        {unchecked > 0 ? ` ${unchecked} run in a tier without asserting it.` : ''} The details of
        what is built are in <Link href="index.html">the guide</Link>.
      </p>

      <Section id="about-tiers" title="The tiers">
        <P>
          A run is planned in one of three tiers, by the GPU's limits and the RAM and GPU budgets (
          <Link href="index.html#plan">the guide</Link>). In <b>gpu</b> every record stays on the
          GPU for the whole run. In <b>ram</b> the file is read into RAM and chunks of nodes go
          through the GPU and back in every tick. In <b>file</b> chunks go from the file through the
          GPU and back to the file in every tick, and RAM holds none of them. The tests force a tier
          with small budgets (<Code>--gpu-budget</Code>, <Code>--ram-budget</Code>) and check the
          plan line.
        </P>
        <Player drawn={tiersDrawn} checks={TIERS_EXAMPLE.checks} />
      </Section>

      <Section id="about-voting" title="Voting">
        <P>
          A run of several processes (<Code>spikke run NETWORK</Code>) has one or more replicas of
          each shard. Every replica computes every tick and signs a vote for the digest of its
          result; a shard's tick is committed when its quorum of replicas voted the same. A replica
          that differs is outvoted and takes the committed result; a tick no group can commit is
          computed again or stops the run (<Link href="index.html#replicas">the guide</Link>). A
          test is marked "replicas vote" when a shard has more than one replica.
        </P>
        <Player drawn={votingDrawn} checks={VOTING_EXAMPLE.checks} />
      </Section>

      <Section id="matrix" title="The matrix">
        <P>
          A column is a way of running in a tier. Each group of tests has a heading row, which
          counts its tests in every cell, and under it a row for each of its tests, whose name links
          to its card: the test's cells are those of its own column, a mark in each tier it runs in
          and a gap in each it doesn't. The button of a heading row folds its tests away.
        </P>
        <MatrixLegend />
        <Matrix catalogue={CATALOGUE} />
      </Section>

      {GROUPS.map(group => {
        const tests = CATALOGUE.filter(test => test.group === group);
        return (
          <Section key={group} id={groupId(group)} title={group} tags={[`${tests.length} tests`]}>
            <div className="cases">
              {tests.map(test => (
                <CaseCard
                  key={test.name}
                  test={test}
                  number={CATALOGUE.indexOf(test) + 1}
                  line={TEST_LINES[test.name]}
                />
              ))}
            </div>
          </Section>
        );
      })}
    </Page>
  );
}

const root = document.getElementById('root');
if (root) createRoot(root).render(<Coverage />);
