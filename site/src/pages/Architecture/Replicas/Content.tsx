import { Code, DataTable, Figure, H3, Note, P, Pre, Section, Summary } from '../../../components';
import { Link } from '../../../ds';
import { QuorumCalc } from './sims/QuorumCalc';
import { ReplicaSim } from './sims/ReplicaSim';
import { TickSim } from './sims/TickSim';

/** The text of the page; the interactive parts are in `sims/`. */
export function Content() {
  return (
    <>
      <Summary title="The proposal in seven points">
        <ul>
          <li>
            <b>Two words, kept apart.</b> A <i>shard</i> is one part of the network (what version 3
            called "instance <Code>k</Code> of <Code>K</Code>"). A <i>replica</i> is one running
            copy of a whole shard. You replicate whole shards, never pieces of one.
          </li>
          <li>
            <b>All replicas of a shard compute every tick in parallel.</b> They have the same file,
            the same model and the same input, so they produce the same bytes.
          </li>
          <li>
            <b>A result is a digest.</b> A replica that finishes a tick sends a signed <i>vote</i>:
            a hash over the signals it wants to send and the state it reached.
          </li>
          <li>
            <b>One number decides when a result counts: the quorum Q.</b> A tick of a shard is{' '}
            <i>committed</i> when Q of its replicas voted for the same digest.
          </li>
          <li>
            <b>Q = 1 is "first result wins".</b> For your own machines and for partners who will
            never change a result. The first replica to finish commits the tick.
          </li>
          <li>
            <b>Q ≥ 2 is "accepted only if several agree".</b> A wrong or forged result needs Q
            replicas that lie in exactly the same way.
          </li>
          <li>
            <b>Replicas that haven't finished when the tick commits stop.</b> They drop the work,
            take the missing state from a replica that has it, check it against the committed
            digest, and start the next tick together with the others.
          </li>
        </ul>
      </Summary>
      <Note tone="highlight" title="What is built of this proposal">
        <P>
          Steps 1, 2, 4 and most of 5 of the build order (section 10) are in the repository and
          tested; the <Link href="../guide.html#replicas">guide</Link> describes them as they are.
          Where the code differs from this text:
        </P>
        <ul>
          <li>
            The manifest is a file of lines (<Code>replica NAME SHARD ADDRESS KEY</Code>,{' '}
            <Code>quorum</Code>, <Code>checkpoint</Code>), not TOML, and every hash is SHA-256, not
            BLAKE3.
          </li>
          <li>
            Messages are questions over the link, on connections kept between them: a vote is
            posted, and votes, batches and state are asked for (<Code>/replica/…</Code>). There is
            no <Code>HAVE</Code>: a replica asks the members of a group in turn. A replica that
            can't reach another asks a third one to pass its question on, which passes it on again
            if it must, through at most three replicas (<Code>/replica/relay/NAME/…</Code>).
          </li>
          <li>
            A replica that lost a tick, or computed a result that wasn't committed, takes the result
            (records and next inbox) from its group and checks the digest words against the
            committed vote. One that holds a result of its own takes only the blocks whose digest
            words differ: there is no <Code>DELTA</Code> message, it asks for byte ranges. There is
            no cancel flag inside a tick.
          </li>
          <li>
            A checkpoint is the file written every C ticks at a barrier; its full hash isn't voted
            on. The log is the votes and batches of the last <Code>log</Code> ticks, not everything
            since a checkpoint: a late replica computes the ticks it missed from it when it reaches
            back to its file, and takes the group's latest result otherwise, as{' '}
            <Code>spikke sync</Code> always does.
          </li>
          <li>
            A stop is agreed before it happens: the replica that got Ctrl-C asks everyone to hold,
            takes the highest tick anyone reached and tells all to stop there.
          </li>
          <li>
            A tick without a quorum is computed again up to <Code>retries</Code> times, each attempt
            with votes of its own, not once after a timeout.
          </li>
          <li>
            Membership changes while a run goes on, without a vote on the manifest: the next
            manifest names the tick it holds from, every operator gives it to their own replica as a
            file, and no replica starts that tick before all that stay hold it.
          </li>
          <li>Relays (step 6) aren't built.</li>
        </ul>
      </Note>
      <Section id="s1" title="1. Requirements, as understood">
        <DataTable
          head={[<>#</>, <>Requirement</>, <>How the design answers it</>]}
          rows={[
            [
              <>R1</>,
              <>
                Instances sit in different places, even on different continents. A connection can be
                slow, break, or never come up.
              </>,
              <>
                Nobody waits for one particular machine or link. A tick needs Q of R replicas per
                shard, reached over any path (section 6).
              </>,
            ],
            [
              <>R2</>,
              <>Run several copies of the same instance, not copies of a part of it.</>,
              <>The unit of replication is the whole shard: file, model and inboxes (section 2).</>,
            ],
            [
              <>R3</>,
              <>The copies work in parallel. The first to return submits the result.</>,
              <>Q = 1 (section 4).</>,
            ],
            [
              <>R4</>,
              <>The others stop computing.</>,
              <>Stop and catch-up with a checked delta (sections 4 and 8).</>,
            ],
            [
              <>R5</>,
              <>Share computation with partners who are guaranteed not to change results.</>,
              <>
                Partners run replicas named in the run manifest. With Q = 1 their first result is
                accepted like your own.
              </>,
            ],
            [
              <>R6</>,
              <>
                Optionally accept a result only when a number of instances return the same one. The
                number is configurable.
              </>,
              <>Q in the manifest, for the run or per shard (sections 4 and 5).</>,
            ],
          ]}
        />
        <P>
          <b>One thing all of this rests on:</b> replicas must produce identical bytes. Version 3
          already requires deterministic model functions. With replicas it becomes a hard rule: what
          crosses between neurons is integers, and a model that uses floats inside its functions may
          only be replicated on GPUs that round the same way. A model that breaks the rule is not
          silently wrong: its replicas disagree and the tick doesn't commit.
        </P>
      </Section>
      <Section id="s2" title="2. The whole picture, from the run down to the GPU">
        <Figure>
          <svg
            viewBox="0 0 920 520"
            role="img"
            aria-label="Five levels: run, shard group, replica, tick, GPU">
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
            <text className="t-title" x="20" y="24">
              1 · Run
            </text>
            <rect className="box" x="150" y="8" width="750" height="64" rx="6" />
            <text x="166" y="33">
              One network, one
              <tspan fontWeight="700">run manifest</tspan>: the shards, every replica with its
              address and public key,
            </text>
            <text x="166" y="54">
              the quorum Q, the model hash. Every replica starts from the same manifest.
            </text>
            <text className="t-title" x="20" y="124">
              2 · Shard
            </text>
            <text className="t-soft" x="20" y="142">
              a replica group
            </text>
            <rect className="acc" x="150" y="92" width="240" height="72" rx="6" />
            <text className="t-mid t-title" x="270" y="118">
              shard 0 · neurons 0 … N/3
            </text>
            <text className="t-mid t-soft" x="270" y="140">
              3 replicas · Q = 2
            </text>
            <rect className="vio" x="405" y="92" width="240" height="72" rx="6" />
            <text className="t-mid t-title" x="525" y="118">
              shard 1 · N/3 … 2N/3
            </text>
            <text className="t-mid t-soft" x="525" y="140">
              3 replicas · Q = 2
            </text>
            <rect className="warm" x="660" y="92" width="240" height="72" rx="6" />
            <text className="t-mid t-title" x="780" y="118">
              shard 2 · 2N/3 … N
            </text>
            <text className="t-mid t-soft" x="780" y="140">
              2 replicas · Q = 1
            </text>
            <path className="wire" markerStart="url(#ah)" markerEnd="url(#ah)" d="M390 128H405" />
            <path className="wire" markerStart="url(#ah)" markerEnd="url(#ah)" d="M645 128H660" />
            <text className="t-title" x="20" y="216">
              3 · Replica
            </text>
            <text className="t-soft" x="20" y="234">
              one process
            </text>
            <path className="wire dash" d="M270 164L270 186" />
            <rect className="box" x="150" y="186" width="240" height="72" rx="6" />
            <text className="t-title" x="166" y="210">
              0a · Frankfurt · yours
            </text>
            <text className="t-soft" x="166" y="230">
              whole shard file + inboxes
            </text>
            <text className="t-soft" x="166" y="247">
              its own key
            </text>
            <rect className="box" x="405" y="186" width="240" height="72" rx="6" />
            <text className="t-title" x="421" y="210">
              0b · Virginia · yours
            </text>
            <text className="t-soft" x="421" y="230">
              the same bytes
            </text>
            <text className="t-soft" x="421" y="247">
              its own key
            </text>
            <rect className="box" x="660" y="186" width="240" height="72" rx="6" />
            <text className="t-title" x="676" y="210">
              0c · Singapore · partner
            </text>
            <text className="t-soft" x="676" y="230">
              the same bytes
            </text>
            <text className="t-soft" x="676" y="247">
              its own key
            </text>
            <text className="t-title" x="20" y="310">
              4 · Tick
            </text>
            <text className="t-soft" x="20" y="328">
              inside a replica
            </text>
            <path className="wire dash" d="M270 258L270 280" />
            <rect className="acc" x="150" y="280" width="140" height="72" rx="6" />
            <text className="t-mid t-title" x="220" y="312">
              compute
            </text>
            <text className="t-mid t-soft" x="220" y="332">
              two phases, v3
            </text>
            <rect className="acc" x="302" y="280" width="140" height="72" rx="6" />
            <text className="t-mid t-title" x="372" y="312">
              digest
            </text>
            <text className="t-mid t-soft" x="372" y="332">
              signals + state
            </text>
            <rect className="warm" x="454" y="280" width="140" height="72" rx="6" />
            <text className="t-mid t-title" x="524" y="312">
              vote
            </text>
            <text className="t-mid t-soft" x="524" y="332">
              signed, to everyone
            </text>
            <rect className="vio" x="606" y="280" width="140" height="72" rx="6" />
            <text className="t-mid t-title" x="676" y="312">
              commit
            </text>
            <text className="t-mid t-soft" x="676" y="332">
              Q equal votes
            </text>
            <rect className="box" x="758" y="280" width="142" height="72" rx="6" />
            <text className="t-mid t-title" x="829" y="312">
              barrier
            </text>
            <text className="t-mid t-soft" x="829" y="332">
              all shards committed
            </text>
            <path className="wire" markerEnd="url(#ah)" d="M290 316H300" />
            <path className="wire" markerEnd="url(#ah)" d="M442 316H452" />
            <path className="wire" markerEnd="url(#ah)" d="M594 316H604" />
            <path className="wire" markerEnd="url(#ah)" d="M746 316H756" />
            <text className="t-title" x="20" y="404">
              5 · GPU
            </text>
            <text className="t-soft" x="20" y="422">
              inside compute
            </text>
            <path className="wire dash" d="M220 352L220 374" />
            <rect className="box" x="150" y="374" width="240" height="96" rx="6" />
            <text className="t-title" x="166" y="398">
              neurons entry point
            </text>
            <text className="t-soft" x="166" y="418">
              take inbox · neuron() · write record
            </text>
            <text className="t-soft" x="166" y="436">
              + add a mix of each neuron to the
            </text>
            <text className="t-soft" x="166" y="454">
              digest words of its block
            </text>
            <rect className="box" x="405" y="374" width="240" height="96" rx="6" />
            <text className="t-title" x="421" y="398">
              synapses entry point
            </text>
            <text className="t-soft" x="421" y="418">
              synapse() · atomicAdd to inboxes
            </text>
            <text className="t-soft" x="421" y="436">
              signals for other shards → outbox
            </text>
            <rect className="box" x="660" y="374" width="240" height="96" rx="6" />
            <text className="t-title" x="676" y="398">
              seal entry point (new)
            </text>
            <text className="t-soft" x="676" y="418">
              digest of the inboxes filled by this
            </text>
            <text className="t-soft" x="676" y="436">
              replica's own synapses, before
            </text>
            <text className="t-soft" x="676" y="454">
              signals from other shards are added
            </text>
            <text className="t-soft" x="20" y="504">
              Levels 1 to 3 are new. Level 4 adds digest, vote and commit to the tick of version 3.
              Level 5 adds digest words and one small entry point.
            </text>
          </svg>
        </Figure>
        <DataTable
          head={[<>Term</>, <>Meaning</>]}
          rows={[
            [
              <b>Shard</b>,
              <>
                A contiguous range of neuron indices with their outgoing synapses and inboxes: one
                shard file. Unchanged from version 3.
              </>,
            ],
            [
              <b>Replica</b>,
              <>
                One process running one whole shard on one GPU. Named by shard and letter:{' '}
                <Code>0a</Code>, <Code>0b</Code>, <Code>1a</Code>.
              </>,
            ],
            [
              <b>Replica group</b>,
              <>All replicas of one shard. R is its size. Groups may have different sizes.</>,
            ],
            [
              <b>Vote</b>,
              <>
                "I, replica 0b, finished tick <i>t</i> of shard 0 and got digest D", signed with the
                replica's key.
              </>,
            ],
            [
              <b>Commit</b>,
              <>
                Q votes with the same digest for one tick of one shard. Everyone who holds them
                accepts that result. There is no coordinator: each replica counts votes itself.
              </>,
            ],
            [
              <b>Barrier</b>,
              <>
                As in version 3, but it now waits for <i>commits</i>, not for machines: a replica
                starts tick <i>t</i> + 1 when tick <i>t</i> of every shard is committed and its
                signals are delivered.
              </>,
            ],
          ]}
        />
      </Section>
      <Section id="s3" title="3. See it run: two shards, three replicas each">
        <P>
          A model of the protocol running in your browser. Change Q, make one replica lie or take
          one offline, and watch what commits. Replica 0c is fast on purpose, so that its lie
          arrives first.
        </P>
        <ReplicaSim />
        <DataTable
          head={[<>What you see</>, <>What it is</>]}
          rows={[
            [
              <>Green bar growing</>,
              <>A replica computing the tick: neuron phase, synapse phase, digest.</>,
            ],
            [
              <>"voted" and four hex digits</>,
              <>The replica finished and sent its vote. Equal digits mean equal results.</>,
            ],
            [
              <>Box under the group turns green</>,
              <>The tick of that shard is committed: Q equal votes are in.</>,
            ],
            [
              <>Violet bar, "stopped"</>,
              <>
                A replica that was still computing when the tick committed. It stops and takes the
                result (section 8).
              </>,
            ],
            [
              <>Red bar, "differs"</>,
              <>
                A replica whose vote is not the committed one. It is out of step and must resync;
                the evidence is signed.
              </>,
            ],
            [
              <>Orange packets crossing</>,
              <>
                The signal batches of the committed results, delivered to the other shard's
                replicas.
              </>,
            ],
            [
              <>Red result box</>,
              <>
                With Q = 1 a changed result that arrives first is accepted. That is the meaning of
                "trusted".
              </>,
            ],
          ]}
        />
      </Section>
      <Section id="s4" title="4. One tick of one shard">
        <H3>What a result is</H3>
        <DataTable
          head={[<>Part</>, <>Content</>, <>How it is made identical on every replica</>]}
          rows={[
            [
              <>
                <b>Signal batches</b>, one per other shard
              </>,
              <>Every signal of this tick whose target lives on that shard.</>,
              <>
                The GPU fills the outbox in no fixed order. The host sorts it by (target index,
                channel) and merges signals with the same target and channel by adding their
                amounts. The framework would add them anyway, and the batch gets smaller.
              </>,
            ],
            [
              <b>Neuron digest</b>,
              <>
                For every neuron: its index, the inbox it consumed, its new info bytes, its output.
              </>,
              <>
                Computed on the GPU in the neuron phase, as an order-independent sum per block of
                neurons (section 8).
              </>,
            ],
            [
              <b>Local inbox digest</b>,
              <>The inboxes as filled by this shard's own synapses in this tick.</>,
              <>
                The <Code>seal</Code> entry point, after the synapse phase and before signals from
                other shards are added.
              </>,
            ],
            [
              <>
                <b>Recording</b> (if any)
              </>,
              <>The outputs of the recorded region.</>,
              <>Already ordered by neuron index.</>,
            ],
          ]}
        />
        <Pre>{`D = BLAKE3( graph ID, shard, tick,
            BLAKE3(batch to shard 0), …, BLAKE3(batch to shard K−1),
            root of the neuron digests, root of the local inbox digests, BLAKE3(recording) )
vote = ( shard, replica, tick, D, the component hashes, Ed25519 signature )`}</Pre>
        <P>
          The local inbox digest stops before signals from other shards on purpose. Those signals
          depend on the other shards' commits of the same tick. If a vote covered them, every shard
          would wait for every other shard's vote and no tick could ever commit. They are covered
          one tick later, by the neuron digest of the tick that consumes them.
        </P>
        <H3>The commit rule</H3>
        <Figure
          caption={
            <>
              R = 3, Q = 2. The tick commits when the second equal vote exists. The slowest replica
              never delays anyone; it is brought into step and takes part in the next tick again.
            </>
          }>
          <svg
            viewBox="0 0 920 250"
            role="img"
            aria-label="Timeline of one tick in a group of three replicas with quorum two">
            <text x="20" y="72">
              0a · Frankfurt
            </text>
            <text x="20" y="122">
              0b · Virginia
            </text>
            <text x="20" y="172">
              0c · Singapore
            </text>
            <rect className="acc" x="140" y="54" width="300" height="28" rx="4" />
            <text className="t-mid" x="290" y="73">
              compute
            </text>
            <rect className="acc" x="140" y="104" width="420" height="28" rx="4" />
            <text className="t-mid" x="350" y="123">
              compute
            </text>
            <rect className="acc" x="140" y="154" width="420" height="28" rx="4" />
            <text className="t-mid" x="350" y="173">
              compute …
            </text>
            <rect className="warm" x="440" y="54" width="120" height="28" rx="4" />
            <text className="t-mid" x="500" y="73">
              voted 3fa1
            </text>
            <path className="commit" d="M562 40L562 196" />
            <text className="t-mid t-title" x="562" y="30">
              commit: 2 votes for 3fa1
            </text>
            <rect className="vio" x="566" y="154" width="150" height="28" rx="4" />
            <text className="t-mid" x="641" y="173">
              stop · take delta
            </text>
            <rect className="wait" x="566" y="54" width="234" height="28" rx="4" />
            <rect className="wait" x="566" y="104" width="234" height="28" rx="4" />
            <rect className="wait" x="716" y="154" width="84" height="28" rx="4" />
            <path className="barrier" d="M804 40L804 196" />
            <text className="t-mid t-vio" x="804" y="30">
              barrier
            </text>
            <text className="t-soft" x="566" y="216">
              waiting for the commits of the other shards, delivering their batches
            </text>
            <text className="t-soft" x="20" y="240">
              With Q = 1 the green line would sit at the end of 0a's bar, and both 0b and 0c would
              stop there.
            </text>
          </svg>
        </Figure>
        <ol className="steps">
          <li>
            <b>Compute.</b>
            <span>
              Every replica of the group runs the tick of version 3 on the same state and the same
              delivered signals.
            </span>
          </li>
          <li>
            <b>Vote.</b>
            <span>
              A finished replica sends its vote to its group and to every replica of the other
              shards, and starts pushing its batches.
            </span>
          </li>
          <li>
            <b>Commit.</b>
            <span>
              Anyone holding Q votes with the same D for (shard, tick) treats that result as final.
              With Q = 1 that is the first vote.
            </span>
          </li>
          <li>
            <b>Deliver.</b>
            <span>
              A receiving replica takes each batch once, from whoever offers it first, checks its
              hash against the committed vote and adds it to its inboxes. Batches are named by their
              hash, so any holder can serve them, including a neighbour in the receiver's own group.
            </span>
          </li>
          <li>
            <b>Stop.</b>
            <span>
              A replica of the group that hasn't voted yet stops at its next chunk boundary and
              catches up (section 8). One that voted something else is out of step: it leaves the
              run, resyncs and reports.
            </span>
          </li>
          <li>
            <b>Barrier.</b>
            <span>
              When the tick of every shard is committed and delivered, the replica starts the next
              tick.
            </span>
          </li>
        </ol>
      </Section>
      <Section id="s5" title="5. Choosing R and Q">
        <QuorumCalc />
        <DataTable
          head={[<>Setup</>, <>R, Q</>, <>What you get</>]}
          rows={[
            [
              <>Your own machines on three continents</>,
              <>3, 1</>,
              <>
                First result wins. Any two machines or links may fail. Protects against outages, not
                against a wrong result.
              </>,
            ],
            [
              <>Partners you fully trust</>,
              <>any, 1</>,
              <>The same. Every partner replica speeds the run up; none can slow it down.</>,
            ],
            [
              <>Partners you don't fully trust</>,
              <>3, 2</>,
              <>
                One replica may fail <i>or</i> lie. A forged result needs two partners lying
                identically.
              </>,
            ],
            [
              <>Guard against broken hardware only</>,
              <>2, 2</>,
              <>
                Every result is computed twice and compared. No tolerance for outages: one replica
                down stops the shard.
              </>,
            ],
            [<>Stricter</>, <>5, 3</>, <>Two may fail or lie.</>],
          ]}
        />
        <ul>
          <li>
            <b>Q is set in the manifest</b>, for the whole run, with an optional value per shard. A
            shard that only your own machines run can use Q = 1 while a shard that partners run uses
            Q = 2.
          </li>
          <li>
            <b>The safety rule is Q − 1 ≥ the number of replicas that might lie together.</b> Then
            every quorum contains at least one honest replica, so only the true result can commit.
          </li>
          <li>
            <b>Two different commits for one tick</b> can only happen when at least Q replicas lied
            together. Whoever sees both stops the run and keeps both signed vote sets as evidence.
          </li>
          <li>
            <b>No quorum</b> (too few replicas alive, or all disagree): the shard waits. It never
            proceeds with an unconfirmed result. After a timeout it reports which votes it has; if
            the votes disagree it recomputes the tick once from the barrier state, which clears a
            one-off hardware fault.
          </li>
        </ul>
      </Section>
      <Section id="s6" title="6. The network between continents">
        <DataTable
          head={[<>Problem</>, <>Answer</>]}
          rows={[
            [
              <>A link is slow</>,
              <>The result arrives from another replica first. The slow one is not waited for.</>,
            ],
            [
              <>A link breaks mid-tick</>,
              <>
                Every message is named by (shard, replica, tick) or by content hash, so resending
                after a reconnect is harmless and duplicates are dropped.
              </>,
            ],
            [
              <>Two replicas can never connect directly</>,
              <>
                Votes are signed and batches are hash-named, so any third replica that holds them
                can pass them on. A vote is as good from a relay as from its author.
              </>,
            ],
            [
              <>A replica is gone for minutes or hours</>,
              <>
                The group runs without it while Q others agree. When it returns it rejoins (below).
              </>,
            ],
            [
              <>Someone on the path reads or alters traffic</>,
              <>
                TLS 1.3 between replicas, both sides proving the keys listed in the manifest. Votes
                are signed separately so they stay valid when relayed.
              </>,
            ],
            [
              <>Traffic volume</>,
              <>
                Votes are tiny. A batch is normally transferred once per receiving replica: a
                receiver announces <Code>HAVE</Code> as soon as it holds a batch and later offers
                are skipped. Worst case it arrives R times.
              </>,
            ],
          ]}
        />
        <H3>Messages</H3>
        <DataTable
          head={[<>Message</>, <>Carries</>, <>Purpose</>]}
          rows={[
            [
              <Code>HELLO</Code>,
              <>manifest hash, replica name, last committed tick, signature</>,
              <>Version 3's check, plus: same manifest, known key.</>,
            ],
            [
              <Code>VOTE</Code>,
              <>shard, replica, tick, D, component hashes, signature</>,
              <>
                The whole agreement protocol. Replaces <Code>TICK_DONE</Code>.
              </>,
            ],
            [
              <Code>BATCH</Code>,
              <>from shard, to shard, tick, sorted and merged signals</>,
              <>
                Replaces <Code>SIGNALS</Code>. Checked against a committed vote before use.
              </>,
            ],
            [<Code>HAVE</Code>, <>batch hash</>, <>Stops duplicate transfers.</>],
            [
              <>
                <Code>DELTA_REQUEST</Code>, <Code>DELTA</Code>
              </>,
              <>tick, block numbers; block digests, neuron blocks, inboxes as a sparse list</>,
              <>Catch-up of a stopped replica, inside its group.</>,
            ],
            [
              <>
                <Code>SYNC_REQUEST</Code>, <Code>SYNC</Code>
              </>,
              <>checkpoint tick; file blocks and the batches committed since</>,
              <>Rejoin of a replica that was away or out of step.</>,
            ],
            [
              <>
                <Code>STOP</Code>, <Code>ABORT</Code>
              </>,
              <>as in version 3</>,
              <>
                <Code>ABORT</Code> now also carries evidence: conflicting signed votes.
              </>,
            ],
          ]}
        />
        <H3>Rejoining and checkpoints</H3>
        <ul>
          <li>
            <b>Checkpoint.</b> Every C ticks, at a barrier, each replica writes its file as today
            (status flag first, cleared after the sync) and votes on a full BLAKE3 hash of its
            sections. A committed checkpoint is a state everyone agreed on.
          </li>
          <li>
            <b>Log.</b> Each replica keeps the batches it received since the last committed
            checkpoint.
          </li>
          <li>
            <b>Rejoin.</b> A replica that was away takes the last checkpoint from its group, checks
            it against the committed hash, replays the logged ticks locally without waiting for
            anyone, and joins at the next barrier.
          </li>
          <li>
            <b>A crashed overwrite is no longer fatal.</b> A file left with status "being written"
            is replaced by a sync from the group instead of being refused for good.
          </li>
          <li>
            <b>Membership is static in the first version:</b> the replicas are those in the
            manifest. Adding one means a new manifest at a checkpoint.
          </li>
        </ul>
        <H3>Manifest and command line</H3>
        <Pre>{`# run.toml: identical on every replica; its hash is checked in HELLO
graph = "9f2c…"            # graph ID from the shard headers
model = "blake3:41aa…"
quorum = 2                 # Q for every shard, unless a shard sets its own
checkpoint_every = 1000

[[shard]]                  # shard 0
replicas = [
  { name = "0a", address = "fra.example.net:7000", key = "ed25519:…" },
  { name = "0b", address = "iad.example.net:7000", key = "ed25519:…" },
  { name = "0c", address = "partner.example.org:7000", key = "ed25519:…" },
]

[[shard]]                  # shard 1: only your own machines
quorum = 1
replicas = [ … ]`}</Pre>
        <Pre>{`spikke key new 0b.key                                   # prints the public key for the manifest
spikke run net.0of2.bin --ticks 100000 --model m.wesl --manifest run.toml --identity 0b.key
spikke sync net.0of2.bin --manifest run.toml --identity 0b.key   # fetch the shard from its group`}</Pre>
      </Section>
      <Section id="s7" title="7. What can go wrong">
        <DataTable
          head={[<>Event</>, <>Q = 1</>, <>Q ≥ 2</>]}
          rows={[
            [
              <>A replica is slow</>,
              <>
                It is stopped at each commit and catches up. If catching up is always slower than
                the ticks, it is marked <i>lagging</i>, takes no part in votes and resyncs at the
                next checkpoint.
              </>,
            ],
            [
              <>A replica crashes</>,
              <>Nothing, while one replica of the group lives.</>,
              <>Nothing, while Q live. Below Q the shard waits.</>,
            ],
            [
              <>A GPU computes a wrong value</>,
              <span className="cost">
                Accepted if it is first. Found only if another replica finishes on its own and
                compares.
              </span>,
              <>Its vote differs, it is out of step and resyncs.</>,
            ],
            [
              <>A partner changes a result</>,
              <span className="cost">Accepted if it is first. Q = 1 means you trust them.</span>,
              <>Rejected, with a signed vote as evidence, unless Q partners collude.</>,
            ],
            [
              <>A replica signs two different votes for one tick</>,
              <>Both votes together prove it. The replica is dropped from the run.</>,
            ],
            [
              <>The network splits in two</>,
              <span className="cost">
                Both sides can commit and continue apart if each has a full set of shards. Avoid by
                keeping Q above R / 2 when a split is possible.
              </span>,
              <>With Q above R / 2 at most one side has a quorum; the other waits.</>,
            ],
            [
              <>Different GPU vendors round floats differently</>,
              <span className="cost">Replicas drift apart unnoticed.</span>,
              <>Votes differ, nothing commits, the report names the first differing block.</>,
            ],
          ]}
        />
      </Section>
      <Section id="s8" title="8. See it run: one replica's tick on the CPU and the GPU">
        <P>
          The same tick from inside one replica. Step through to see where the digest comes from and
          what "stop" means for a program whose GPU dispatches cannot be interrupted.
        </P>
        <TickSim />
        <H3>The digest on the GPU</H3>
        <Pre>{`// neurons entry point, after the record of neuron n is written (framework code, not the model's)
let m = mix128(globalIndex(n), inboxTaken, result.info, result.output);   // 4 words
let block = n / NEURONS_PER_BLOCK;
atomicAdd(&digest[4u * block + 0u], m[0]);   // … and words 1, 2, 3; wrapping addition

// seal entry point: one invocation per neuron, over the inboxes that stay on the GPU
atomicAdd(&inboxDigest[4u * block + w], mix128(globalIndex(n), inbox[n])[w]);`}</Pre>
        <DataTable
          head={[<>Decision</>, <>Why</>]}
          rows={[
            [
              <>A sum of per-neuron mixes, not a running hash</>,
              <>
                Invocations run in any order. A wrapping sum is the same in every order, like the
                inboxes themselves. The neuron's index is mixed in, so swapped neurons don't cancel
                out.
              </>,
            ],
            [
              <>Computed inside the neuron phase</>,
              <>
                The record, the consumed inbox and the output are already in the invocation's hands.
                No second pass over the neuron section, which in the <Code>file</Code> tier would
                mean reading it twice.
              </>,
            ],
            [
              <>Per block of neurons (for example 65 536)</>,
              <>
                A stopped replica can tell which blocks it already has right, and a differing vote
                can name the first wrong block. The host hashes the block digests into one root with
                BLAKE3.
              </>,
            ],
            [
              <>Signal batches are hashed on the CPU with BLAKE3</>,
              <>
                The outbox is read back anyway, and this hash is what other shards rely on, so it
                must be one nobody can forge a match for.
              </>,
            ],
            [
              <>Synapses are not part of the per-tick digest</>,
              <>
                They are read-only after creation in version 3. Their hash is taken once and stored
                in the header and the checkpoint hash.
              </>,
            ],
            [
              <>Extra GPU memory: 8 words per block</>,
              <>For 268 million neurons in blocks of 65 536: about 130 KiB.</>,
            ],
          ]}
        />
        <H3>What "stop" means</H3>
        <ul>
          <li>
            <b>A dispatch can't be interrupted.</b> The network thread sets a flag when it sees the
            commit; the tick loop reads it between chunks, exactly where it reads the Ctrl-C flag
            today. The delay is at most one chunk. In the <Code>gpu</Code> tier, where a phase is
            one dispatch, phases are cut into slices of bounded work so the flag is read often
            enough.
          </li>
          <li>
            <b>What is kept.</b> Neuron blocks whose digest already equals the committed one: the
            work wasn't wasted.
          </li>
          <li>
            <b>What is fetched.</b> The other neuron blocks (17 bytes per neuron) and the local
            inboxes as a sparse list. Never synapses: they don't change.
          </li>
          <li>
            <b>What is checked.</b> Every received block against the committed digests, before it is
            uploaded. With Q ≥ 2 a stopped replica can't be fed a false state.
          </li>
          <li>
            <b>What is thrown away.</b> The half-filled outbox and inboxes of the stopped tick.
          </li>
          <li>
            <b>
              In the <Code>file</Code> tier
            </b>{' '}
            the delta is written through the same overwrite path as a normal tick, status flag
            first.
          </li>
        </ul>
      </Section>
      <Section id="s9" title="9. What changes in the code">
        <ul>
          <li>
            <b>New modules.</b> <Code>manifest.rs</Code> (parse, hash, keys), <Code>vote.rs</Code>{' '}
            (digest, sign, count, commit rule: pure, no I/O, like <Code>plan.rs</Code>),{' '}
            <Code>replica.rs</Code> (the group protocol, stop, delta, sync), and the network layer
            of version 3 with <Code>VOTE</Code> in place of <Code>TICK_DONE</Code>.
          </li>
          <li>
            <b>Shaders.</b> <Code>digest.wesl</Code> with <Code>mix128</Code>; the{' '}
            <Code>neurons</Code> entry point adds the digest words; a new <Code>seal</Code> entry
            point. Models are untouched: no model function sees a replica, a vote or a digest.
          </li>
          <li>
            <b>
              <Code>interrupt.rs</Code>
            </b>{' '}
            gets a second flag next to Ctrl-C: "this tick was committed elsewhere".
          </li>
          <li>
            <b>File format.</b> The header gains the hash of the synapse section and the tick of the
            last committed checkpoint. <Code>VERSION</Code> is bumped.
          </li>
          <li>
            <b>New dependencies:</b> <Code>blake3</Code>, <Code>ed25519-dalek</Code>,{' '}
            <Code>rustls</Code>, a TOML parser.
          </li>
          <li>
            <b>Tests.</b> The commit rule as a pure function, including two conflicting quorums. On
            localhost: R replicas give the same bytes as one; a test hook makes a replica slow,
            silent or lying, in the style of the existing <Code>SPIKKE_TEST_…</Code> hooks; a
            stopped replica ends with the same file as the winner.
          </li>
        </ul>
      </Section>
      <Section id="s10" title="10. Build order">
        <ol className="steps">
          <li>
            <b>Deterministic results first</b>
            <span>
              Canonical batches, the digest words in the neuron phase, the <Code>seal</Code> entry
              point. Test: two runs of one shard on different chunk sizes and tiers give the same D
              every tick. Needs version 3's steps 1 to 5.
            </span>
          </li>
          <li>
            <b>Votes and first-wins</b>
            <span>
              Manifest, keys, <Code>VOTE</Code>, <Code>BATCH</Code>, <Code>HAVE</Code>, the commit
              rule with Q = 1. Replicas that lose simply finish on their own and compare.
            </span>
          </li>
          <li>
            <b>Stop and delta</b>
            <span>
              The cancel flag, block digests, <Code>DELTA</Code>. This is requirement R4.
            </span>
          </li>
          <li>
            <b>Quorum</b>
            <span>Q ≥ 2, out-of-step replicas, evidence, the no-quorum and two-quorum cases.</span>
          </li>
          <li>
            <b>Checkpoints, log and rejoin</b>
            <span>
              Committed checkpoints, <Code>spikke sync</Code>, lagging replicas.
            </span>
          </li>
          <li>
            <b>Relays and hard networks</b>
            <span>Passing on votes and batches for replicas that can't connect directly.</span>
          </li>
        </ol>
      </Section>
      <Section id="s11" title="11. Questions that change the design">
        <DataTable
          head={[<>#</>, <>Question</>, <>What depends on it</>]}
          rows={[
            [
              <>1</>,
              <>
                When a replica is stopped, must it always <b>drop its work and download</b>, or may
                it finish alone when that is faster than the download?
              </>,
              <>
                You asked for "stop". On a slow link to a fast machine, finishing the last chunks
                locally can be quicker than fetching them. Proposed: always stop being waited for
                and stop sending; choose the faster way to reach the state.
              </>,
            ],
            [
              <>2</>,
              <>
                Is one <b>Q per shard</b> enough, or do you need rules about <i>who</i> agrees (for
                example "at least one of my own replicas")?
              </>,
              <>
                A count is simple to reason about. Named rules need a small policy language in the
                manifest.
              </>,
            ],
            [
              <>3</>,
              <>
                Should partners be able to <b>read</b> the network they compute?
              </>,
              <>
                A replica holds its whole shard in the clear. Computing on data a partner can't read
                is a different, far larger problem.
              </>,
            ],
            [
              <>4</>,
              <>
                Will models use <b>floats</b>, and will replicas of one shard run on{' '}
                <b>different GPU vendors</b>?
              </>,
              <>
                If both, replicas can't agree. Either models are integer-only, or a group is limited
                to GPUs that give equal results, checked by a self-test at <Code>HELLO</Code>.
              </>,
            ],
            [
              <>5</>,
              <>
                How strong must the <b>state digest</b> be?
              </>,
              <>
                The GPU sum is fast but is not a cryptographic hash. Signals to other shards are
                protected by BLAKE3 either way. If a partner must not be able to feed a crafted
                block to a stopped replica, blocks need a real hash on the CPU, which costs a
                read-back of the neuron section per tick.
              </>,
            ],
            [
              <>6</>,
              <>
                Where does <b>external input</b> enter?
              </>,
              <>
                All replicas of a shard need exactly the same input at the same tick: a file named
                by hash in the manifest is easy; live input needs its own committed stream.
              </>,
            ],
            [
              <>7</>,
              <>
                May replicas <b>join and leave while it runs</b>?
              </>,
              <>
                Static membership is far simpler. Changing it live means voting on the manifest
                itself.
              </>,
            ],
          ]}
        />
      </Section>
    </>
  );
}
