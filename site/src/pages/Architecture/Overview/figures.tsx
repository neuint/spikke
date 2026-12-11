// The drawings the steppers of this page light up: an element is lit while its id is in `hot`.

type Props = { hot: string[] };

export function WalkFigure({ hot }: Props) {
  const on = (name: string, id: string) => (hot.includes(id) ? `${name} hot` : name);
  return (
    <svg
      id="walk-svg"
      viewBox="0 0 940 470"
      role="img"
      aria-label="The eight levels of the architecture">
      <defs>
        <marker
          id="ah"
          viewBox="0 0 10 10"
          refX="9"
          refY="5"
          markerWidth="7"
          markerHeight="7"
          orient="auto-start-reverse">
          <path className="head" d="M0 0L10 5L0 10z" />
        </marker>
      </defs>
      <a href="#l1">
        <rect className={on('lv', 'lv-1')} x="10" y="8" width="700" height="50" rx="8" />
        <text className="t-title" x="26" y="30">
          1 · Run
        </text>
        <text className="t-soft" x="26" y="48">
          one network in one space · a manifest: shards, replicas, quorum, model
        </text>
      </a>
      <a href="#l2">
        <rect className={on('lv', 'lv-2')} x="30" y="66" width="680" height="50" rx="8" />
        <text className="t-title" x="46" y="88">
          2 · Instances (shards)
        </text>
        <text className="t-soft" x="46" y="106">
          a contiguous range of neurons, with its synapses and inboxes, in one file
        </text>
      </a>
      <a href="#l3">
        <rect className={on('lv', 'lv-3')} x="50" y="124" width="660" height="50" rx="8" />
        <text className="t-title" x="66" y="146">
          3 · Replication
        </text>
        <text className="t-soft" x="66" y="164">
          R copies of a shard compute the same tick · Q equal votes commit it
        </text>
      </a>
      <a href="#l4">
        <rect className={on('lv', 'lv-4')} x="70" y="182" width="640" height="50" rx="8" />
        <text className="t-title" x="86" y="204">
          4 · Communications
        </text>
        <text className="t-soft" x="86" y="222">
          TLS links between replicas · VOTE, BATCH, DELTA · the barrier
        </text>
      </a>
      <a href="#l6">
        <rect className={on('lv', 'lv-6')} x="90" y="240" width="620" height="50" rx="8" />
        <text className="t-title" x="106" y="262">
          6 · Rust application
        </text>
        <text className="t-soft" x="106" y="280">
          one process per replica: tick loop, network thread, plan, file, GPU host code
        </text>
      </a>
      <a href="#l7">
        <rect className={on('lv', 'lv-7')} x="110" y="298" width="600" height="50" rx="8" />
        <text className="t-title" x="126" y="320">
          7 · Parallel computation
        </text>
        <text className="t-soft" x="126" y="338">
          chunks through the GPU · workgroups of 256 invocations · 4 neurons each
        </text>
      </a>
      <a href="#l8">
        <rect className={on('lv', 'lv-8')} x="130" y="356" width="580" height="50" rx="8" />
        <text className="t-title" x="146" y="378">
          8 · GPU
        </text>
        <text className="t-soft" x="146" y="396">
          arrays of 32-bit words: neurons, synapses, inboxes, outputs, outbox, digest
        </text>
      </a>
      <a href="#l5">
        <rect className={on('lv', 'lv-5')} x="730" y="182" width="200" height="224" rx="8" />
        <text className="t-title" x="746" y="206">
          5 · Web application
        </text>
        <text className="t-soft" x="746" y="228">
          spikke monitor, on your
        </text>
        <text className="t-soft" x="746" y="245">
          machine: replicas, traffic,
        </text>
        <text className="t-soft" x="746" y="262">
          the network in its space,
        </text>
        <text className="t-soft" x="746" y="279">
          any record as bytes
        </text>
        <text className="t-soft" x="746" y="310">
          reads levels 2 to 8,
        </text>
        <text className="t-soft" x="746" y="327">
          changes nothing
        </text>
      </a>
      <path className="wire dash" markerEnd="url(#ah)" d="M730 265H714" />
      <text className="t-soft" x="10" y="436">
        Each level contains the next. The web application stands beside them: it looks in from the
        side.
      </text>
      <text className="t-soft" x="10" y="456">
        Level numbers follow the sections of this document.
      </text>
    </svg>
  );
}
