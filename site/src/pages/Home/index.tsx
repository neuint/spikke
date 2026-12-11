import { createRoot } from 'react-dom/client';
import '../../site.css';
import { Block, Card, Link, Text } from '../../ds';

type Entry = { href: string; title: string; about: string };

const GUIDE: Entry = {
  href: 'guide.html',
  title: 'The guide',
  about:
    'Everything spikke does, from the command line down to the GPU words, with calculators and animations to try: the space, the file, planning, a run, shards and replicas that vote, the shader, the monitor and the encrypted link.',
};
const STARTS: Entry[] = [
  {
    href: 'guide.html#quick',
    title: 'Five-minute tour',
    about: 'Build it, create a network, run ticks, look at it in the browser.',
  },
  {
    href: 'guide.html#model',
    title: 'Writing a model',
    about: 'Your own neuron and synapse functions, in one WESL file.',
  },
  {
    href: 'guide.html#replicas',
    title: 'Replicas, votes and quorum',
    about: 'A network on several machines, where copies of a shard check each other.',
  },
  {
    href: 'guide.html#cli',
    title: 'Every command and option',
    about: 'The reference, with every refusal and what it means after it.',
  },
];

function EntryCard({ entry, type }: { entry: Entry; type: 'primary' | 'secondary' }) {
  return (
    <a className="entry" href={entry.href}>
      <Card type={type} title={entry.title}>
        {entry.about}
      </Card>
    </a>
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
      <section>
        <EntryCard entry={GUIDE} type="primary" />
      </section>
      <section>
        <Text as="h2" variant="caption" type="secondary" typing={false}>
          Start with
        </Text>
        {STARTS.map(entry => (
          <EntryCard key={entry.href} entry={entry} type="secondary" />
        ))}
      </section>
      <footer>
        Source: <Link href="https://github.com/neuint/spikke">github.com/neuint/spikke</Link>
      </footer>
    </main>
  );
}

const root = document.getElementById('root');
if (root) createRoot(root).render(<Home />);
