import { createRoot } from 'react-dom/client';
import '../../site.css';
import { Tag } from '../../components';
import { Block, Card, Link, Text } from '../../ds';

type Entry = { href: string; title: string; tag?: string; about: string };

const BUILT: Entry[] = [
  {
    href: 'guide.html',
    title: 'The guide',
    tag: 'built',
    about:
      'Everything that exists today, from the command line down to the GPU words, with calculators and animations to try: the space, the file, planning, a run, shards and replicas that vote, the shader, the monitor and the encrypted link.',
  },
];
const PLANNED: Entry[] = [
  {
    href: 'architecture/architecture-overview.html',
    title: 'Architecture overview',
    about:
      'The whole architecture, top to bottom: what is built, what is planned, and how the proposals below fit together. Start here.',
  },
  {
    href: 'architecture/spike-propagation-proposal.html',
    title: 'spikke as a framework',
    tag: 'proposal',
    about:
      'The model API: your own neuron and synapse functions, ticks, and signals travelling along synapses. Mostly built; the page says where the code differs.',
  },
  {
    href: 'architecture/replication-and-quorum-proposal.html',
    title: 'Replicas and quorum',
    tag: 'proposal',
    about:
      'Several copies of a shard computing the same tick: first result wins, or a result counts when enough agree. Mostly built; the page says where the code differs.',
  },
  {
    href: 'architecture/web-monitor-proposal.html',
    title: 'The monitor',
    tag: 'proposal',
    about: 'Replicas, traffic, the network in its space and any record as bytes, in a web page.',
  },
];

function Entries({ title, entries }: { title: string; entries: Entry[] }) {
  return (
    <section>
      <Text as="h2" variant="caption" type="secondary" typing={false}>
        {title}
      </Text>
      {entries.map(entry => (
        <a key={entry.href} className="entry" href={entry.href}>
          <Card
            type={entry.tag === 'built' ? 'primary' : 'secondary'}
            title={entry.title}
            extra={entry.tag && <Tag>{entry.tag}</Tag>}>
            {entry.about}
          </Card>
        </a>
      ))}
    </section>
  );
}

function Home() {
  return (
    <main className="home">
      <Block />
      <Text as="h1" variant="title">
        spikke
      </Text>
      <p className="lede">
        Creates neural networks larger than GPU memory and RAM and runs ticks of your neuron model
        over them, on WebGPU from Rust.
      </p>
      <Entries title="How it works" entries={BUILT} />
      <Entries title="Where it is going" entries={PLANNED} />
      <footer>
        Source: <Link href="https://github.com/neuint/spikke">github.com/neuint/spikke</Link>
      </footer>
    </main>
  );
}

const root = document.getElementById('root');
if (root) createRoot(root).render(<Home />);
