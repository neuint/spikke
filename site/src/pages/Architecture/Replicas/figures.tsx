// The drawings the steppers of this page light up: an element is lit while its id is in `hot`.

type Props = { hot: string[] };

export function TickFigure({ hot }: Props) {
  const on = (name: string, id: string) => (hot.includes(id) ? `${name} hot` : name);
  return (
    <svg
      id="gpu-svg"
      viewBox="0 0 940 410"
      role="img"
      aria-label="Stepped view of a replica's tick on the CPU and the GPU">
      <rect className="lane" x="10" y="10" width="920" height="110" rx="8" />
      <text className="t-soft" x="22" y="30">
        CPU (host)
      </text>
      <rect className="lane" x="10" y="134" width="920" height="266" rx="8" />
      <text className="t-soft" x="22" y="154">
        GPU
      </text>
      <rect className={on('box', 'h-net')} x="40" y="42" width="200" height="62" rx="6" />
      <text className="t-title" x="54" y="66">
        network thread
      </text>
      <text className="t-soft" x="54" y="86">
        votes in and out · cancel flag
      </text>
      <rect className={on('box', 'h-loop')} x="270" y="42" width="200" height="62" rx="6" />
      <text className="t-title" x="284" y="66">
        tick loop
      </text>
      <text className="t-soft" x="284" y="86">
        chunks up and down · reads flag
      </text>
      <rect className={on('box', 'h-canon')} x="500" y="42" width="200" height="62" rx="6" />
      <text className="t-title" x="514" y="66">
        batches
      </text>
      <text className="t-soft" x="514" y="86">
        sort · merge · BLAKE3
      </text>
      <rect className={on('box', 'h-vote')} x="730" y="42" width="180" height="62" rx="6" />
      <text className="t-title" x="744" y="66">
        vote
      </text>
      <text className="t-soft" x="744" y="86">
        D + signature
      </text>
      <rect className={on('box', 'b-neu')} x="40" y="166" width="200" height="46" rx="6" />
      <text className="t-title" x="54" y="186">
        neuron chunk
      </text>
      <text className="t-soft" x="54" y="203">
        17 B each
      </text>
      <rect className={on('box', 'b-inbox')} x="40" y="222" width="200" height="46" rx="6" />
      <text className="t-title" x="54" y="242">
        inboxes
      </text>
      <text className="t-soft" x="54" y="259">
        whole shard · stay on the GPU
      </text>
      <rect className={on('box', 'b-out')} x="40" y="278" width="200" height="46" rx="6" />
      <text className="t-title" x="54" y="298">
        outputs
      </text>
      <text className="t-soft" x="54" y="315">
        4 B per neuron
      </text>
      <rect className={on('box', 'b-syn')} x="40" y="334" width="200" height="46" rx="6" />
      <text className="t-title" x="54" y="354">
        synapse chunk
      </text>
      <text className="t-soft" x="54" y="371">
        16 B each · read-only
      </text>
      <rect className={on('box', 'g-neurons')} x="270" y="166" width="200" height="62" rx="8" />
      <text className="t-mid t-title" x="370" y="192">
        neurons
      </text>
      <text className="t-mid t-soft" x="370" y="211">
        calls your neuron()
      </text>
      <rect className={on('box', 'g-synapses')} x="270" y="242" width="200" height="62" rx="8" />
      <text className="t-mid t-title" x="370" y="268">
        synapses
      </text>
      <text className="t-mid t-soft" x="370" y="287">
        calls your synapse()
      </text>
      <rect className={on('box', 'g-seal')} x="270" y="318" width="200" height="62" rx="8" />
      <text className="t-mid t-title" x="370" y="344">
        seal · deliver
      </text>
      <text className="t-mid t-soft" x="370" y="363">
        framework only
      </text>
      <rect className={on('box', 'b-digest')} x="500" y="166" width="200" height="62" rx="6" />
      <text className="t-title" x="514" y="190">
        digest words
      </text>
      <text className="t-soft" x="514" y="210">
        4 atomic words per block
      </text>
      <rect className={on('box', 'b-outbox')} x="500" y="242" width="200" height="62" rx="6" />
      <text className="t-title" x="514" y="266">
        outbox
      </text>
      <text className="t-soft" x="514" y="286">
        signals for other shards
      </text>
      <rect className={on('box', 'b-remote')} x="500" y="318" width="200" height="62" rx="6" />
      <text className="t-title" x="514" y="342">
        committed batches
      </text>
      <text className="t-soft" x="514" y="362">
        from the other shards
      </text>
      <rect className={on('box', 'b-delta')} x="730" y="166" width="180" height="214" rx="6" />
      <text className="t-title" x="744" y="190">
        delta
      </text>
      <text className="t-soft" x="744" y="210">
        from a replica that
      </text>
      <text className="t-soft" x="744" y="227">
        finished the tick:
      </text>
      <text className="t-soft" x="744" y="252">
        · block digests
      </text>
      <text className="t-soft" x="744" y="269">
        · neuron blocks this
      </text>
      <text className="t-soft" x="744" y="286">
        {' '}
        replica lacks
      </text>
      <text className="t-soft" x="744" y="303">
        · inboxes, as a sparse
      </text>
      <text className="t-soft" x="744" y="320">
        {' '}
        list of non-zero sums
      </text>
    </svg>
  );
}
