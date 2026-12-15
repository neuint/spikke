import { useMemo } from 'react';
import { Alert, Badge, Card, Link, Text } from '../../ds';
import type { Case, Mode } from './catalogue';
import { pictureOf } from './pictures';
import { Player } from './pictures/Player';
import { SOURCE_URL } from './source';

const MODE: Record<Mode, string> = {
  create: 'creates a file',
  'one file': 'one process',
  'shards together': 'shards together',
  processes: 'processes',
  replicas: 'replicas',
  monitor: 'monitor',
  refusal: 'refused',
  helper: 'test helper',
};

/** One end-to-end test: what it sets up, its picture, what it checks; `#<name>` lands here. */
export function CaseCard({ test, number, line }: { test: Case; number: number; line: number }) {
  const drawn = useMemo(() => pictureOf(test), [test]);
  const unchecked = new Set(test.tierUnchecked ?? []);
  return (
    <Card
      id={test.name}
      className="case"
      type={test.ignored ? 'danger' : 'secondary'}
      title={
        <span className="case-title">
          <span className="case-number">#{number}</span>
          <code>{test.name}</code>
        </span>
      }
      extra={
        <Link href={`${SOURCE_URL}#L${line}`} target="_blank" rel="noreferrer">
          cli.rs:{line}
        </Link>
      }>
      <div className="case-tags">
        <Badge type="secondary">{MODE[test.mode]}</Badge>
        {test.tiers.map(tier => (
          <Badge key={tier} type={unchecked.has(tier) ? 'warning' : 'primary'}>
            {unchecked.has(tier) ? `${tier}: tier not asserted` : `tier: ${tier}`}
          </Badge>
        ))}
        {test.tiers.length === 0 && <Badge type="secondary">no tier</Badge>}
        {test.voting && <Badge type="highlight">replicas vote</Badge>}
        {test.ignored && <Badge type="danger">known bug: ignored</Badge>}
      </div>
      {test.ignored && (
        <div className="stack">
          <Alert type="danger" title="Known bug">
            The test is marked <code>#[ignore]</code> and covers nothing until the bug is fixed. Its
            reason: “{test.ignored}”.
          </Alert>
        </div>
      )}
      {[...unchecked].map(tier => (
        <Text key={tier} type="warning" typing={false} className="wide case-note">
          {tier}: the test runs here under the default plan but does not assert the "tier: {tier}"
          line.
        </Text>
      ))}
      <Text type="secondary" typing={false} className="wide case-scenario">
        {test.scenario}
      </Text>
      <Player drawn={drawn} checks={test.checks} intended={test.ignored !== undefined} />
    </Card>
  );
}
