import { useEffect, useState } from 'react';
import { Controls, Field, Lab, Out, prefersStill, Soft } from '../../../components';
import { Button } from '../../../ds';
import { whole } from '../../../model/sizes';

/** One dispatch over a small chunk: invocations finish in any order, the bytes come out the same. */
export function ShaderLab() {
  const [neuronsText, setNeuronsText] = useState('10');
  const [edgesText, setEdgesText] = useState('2');
  const [countText, setCountText] = useState('255');
  const [order, setOrder] = useState<number[] | null>(null);
  const [done, setDone] = useState(0);

  const neurons = whole(neuronsText, 1, 24, 1);
  const edges = whole(edgesText, 1, 4, 1);
  // An info byte of a model that counts its ticks there, like the tests' still.wesl.
  const count = whole(countText, 0, 255);
  const next = (count + 1) % 256;
  const invocations = Math.ceil(neurons / 4);
  const reset = () => {
    setOrder(null);
    setDone(0);
  };
  const change = (set: (value: string) => void) => (value: string) => {
    set(value);
    reset();
  };
  const run = () => {
    // The GPU promises no order: shuffle, to show that none is needed.
    const shuffled = Array.from({ length: invocations }, (_, index) => index);
    for (let i = shuffled.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [shuffled[i], shuffled[j]] = [shuffled[j], shuffled[i]];
    }
    setOrder(shuffled);
    setDone(prefersStill() ? shuffled.length : 0);
  };
  useEffect(() => {
    if (!order || done >= order.length) return;
    const timer = setTimeout(() => setDone(done + 1), 260);
    return () => clearTimeout(timer);
  }, [order, done]);

  const finished = new Set(order?.slice(0, done));
  const complete = order !== null && done >= order.length;
  return (
    <Lab title="Watch it: one dispatch over a small chunk">
      <Controls>
        <Field
          label="Neurons (1 to 24)"
          width="s"
          value={neuronsText}
          onChange={change(setNeuronsText)}
        />
        <Field
          label="Synapses each (1 to 4)"
          width="s"
          value={edgesText}
          onChange={change(setEdgesText)}
        />
        <Field
          label="Info byte before"
          width="s"
          value={countText}
          onChange={change(setCountText)}
        />
        <Button size="small" onClick={run}>
          ▶ Dispatch
        </Button>
        <Button size="small" variant="bordered" onClick={reset}>
          Reset
        </Button>
      </Controls>
      <Soft>
        One box per neuron, grouped by the invocation that owns it: an info byte in which this model
        counts the neuron's ticks. Below each: its synapses, which this model only reads. A model
        whose synapses change writes those that changed, each invocation its own neurons' and never
        another's: edits of other synapses wait in the edit outbox for the end of the tick.
      </Soft>
      <div className="invocations">
        {Array.from({ length: invocations }, (_, index) => index).map(invocation => {
          const shown = finished.has(invocation) ? next : count;
          const first = 4 * invocation;
          const owned = Array.from(
            { length: Math.min(neurons, first + 4) - first },
            (_, k) => first + k,
          );
          return (
            <div
              key={invocation}
              className={`invocation${finished.has(invocation) ? ' done' : ''}`}>
              <small>invocation {invocation}</small>
              <div className="row">
                {owned.map(neuron => (
                  <div key={neuron} className="neuron">
                    <b title={`neuron ${neuron}: info byte 0, at byte ${neuron * 17 + 1} of nodes`}>
                      {shown}
                    </b>
                    <div className="synapses">
                      {Array.from({ length: edges }, (_, index) => index).map(j => (
                        <i
                          key={j}
                          title={`synapse ${neuron * edges + j} = ${neuron}·${edges} + ${j}: read; written, when it changes, by this invocation only`}>
                          ·
                        </i>
                      ))}
                    </div>
                    <small>n{neuron}</small>
                  </div>
                ))}
              </div>
            </div>
          );
        })}
      </div>
      <Out>
        {complete ? (
          <>
            <b>Host check passed.</b> Invocations ran in the order {order.join(', ')}; any order
            gives the same bytes, because each owns its words and what synapses send is added
            atomically. The shader counted {neurons} neurons, the chunk's count, and every neuron's
            byte is {count} + 1 = {next}
            {next === 0 ? ' (255 wraps to 0)' : ''}.
          </>
        ) : (
          <span className="soft">
            {neurons} neurons → {invocations} invocation{invocations > 1 ? 's' : ''} with work (a
            workgroup of 256 would have {256 - invocations} that return at the guard).
          </span>
        )}
      </Out>
    </Lab>
  );
}
