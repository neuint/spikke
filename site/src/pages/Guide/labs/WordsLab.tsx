import { useState } from 'react';
import { Choice, Controls, Lab, Out } from '../../../components';
import { Badge, Button } from '../../../ds';

const NEURONS = 8;
const NODE = 17;
const WORDS = (NEURONS * NODE) / 4;
const TONES = ['t1', 't2', 't3', 't5'];

/** Which invocation writes which word of the neuron buffer, and what is lost when two share one. */
export function WordsLab() {
  const [perInvocation, setPerInvocation] = useState(4);
  const [lost, setLost] = useState<Set<number> | null>(null);
  const owner = (byte: number) => Math.floor(Math.floor(byte / NODE) / perInvocation);
  const ownersOf = (word: number) => [...new Set([0, 1, 2, 3].map(at => owner(4 * word + at)))];
  const words = Array.from({ length: WORDS }, (_, word) => word);
  const races = words.filter(word => ownersOf(word).length > 1).length;
  const run = () => {
    // In a shared word both invocations read the old word; the one that writes second undoes the other.
    const gone = new Set<number>();
    for (const word of words) {
      const owners = ownersOf(word);
      if (owners.length < 2) continue;
      const loser = owners[Math.floor(Math.random() * 2)];
      for (let at = 0; at < 4; at++) if (owner(4 * word + at) === loser) gone.add(4 * word + at);
    }
    setLost(gone);
  };
  const bytes = perInvocation * NODE;
  return (
    <Lab title="Try it: who owns which word">
      <Controls>
        <Choice
          label="Neurons per invocation"
          value={perInvocation}
          onChange={next => {
            setPerInvocation(next);
            setLost(null);
          }}
          options={[1, 2, 3, 4, 8].map(value => ({ value, label: String(value) }))}
        />
        <Button size="small" onClick={run}>
          ▶ Run the invocations
        </Button>
      </Controls>
      <div className="words">
        {words.map(word => (
          <div key={word} className={`word${ownersOf(word).length > 1 ? ' race' : ''}`}>
            <small>word {word}</small>
            <div>
              {[0, 1, 2, 3].map(at => {
                const byte = 4 * word + at;
                const neuron = Math.floor(byte / NODE);
                const field = byte % NODE === 0 ? 'version' : `info byte ${(byte % NODE) - 1}`;
                const gone = lost?.has(byte);
                return (
                  <span
                    key={at}
                    className={`${TONES[owner(byte) % 4]}${byte % NODE === 0 ? ' version' : ''}${gone ? ' lost' : ''}`}
                    title={`byte ${byte}: neuron ${neuron}, ${field}; invocation ${owner(byte)}`}>
                    {lost ? (gone ? '✗' : '✓') : neuron}
                  </span>
                );
              })}
            </div>
          </div>
        ))}
      </div>
      <div className="legend">
        <Badge type="primary">invocation 0</Badge>
        <Badge type="highlight">invocation 1</Badge>
        <Badge type="warning">invocation 2</Badge>
        <Badge type="secondary">invocation 3</Badge>
        <Badge type="secondary" variant="bordered">
          outlined: a version byte
        </Badge>
        <Badge type="danger" variant="bordered">
          red frame: a word two invocations write
        </Badge>
      </div>
      <Out>
        {lost ? (
          <>
            <b>{lost.size ? `${lost.size} bytes lost. ` : 'Nothing lost. '}</b>
            {lost.size
              ? "Every invocation wrote all 17 bytes of its neurons, as a real model will. In each red word two invocations read the old word, each changed its own bytes, and the one that wrote second put the other's old bytes back. Which one loses changes from run to run."
              : 'Every invocation owns whole words, so no write can undo another. This is the layout spikke uses.'}
          </>
        ) : (
          <>
            <b>
              {races} of {WORDS} words are written by two invocations.{' '}
            </b>
            {races
              ? `With ${perInvocation} neuron${perInvocation > 1 ? 's' : ''} per invocation (${bytes} bytes) an invocation's bytes don't end on a word boundary.`
              : `${perInvocation} neurons are ${bytes} bytes = ${bytes / 4} whole words: every word has one owner.`}{' '}
            <span className="soft">
              Each box is a byte, labelled with its neuron. A tick writes every byte of a neuron:
              its version and the info the model returns. The ownership rule is what makes that
              safe.
            </span>
          </>
        )}
      </Out>
    </Lab>
  );
}
