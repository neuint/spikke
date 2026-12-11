import { useState } from 'react';
import { Controls, DataTable, Field, Lab, Out } from '../../../../components';

function verdictOf(replicas: number, quorum: number): string {
  const liars = quorum - 1;
  if (replicas === 1) return 'No replication: one machine, one result, as in version 3.';
  if (quorum === 1) {
    return `First result wins. Survives ${replicas - 1} outage(s). Every replica is trusted.`;
  }
  if (quorum === replicas) {
    return 'Every replica must agree. Catches any fault, but one replica down stops the shard.';
  }
  const split =
    2 * quorum > replicas
      ? " A network split can't commit on both sides."
      : ' A network split could commit on both sides: Q is not above R / 2.';
  return `Survives ${replicas - quorum} outage(s) and ${liars} lying replica(s).${split}`;
}

/** What a choice of replicas and quorum survives, and what it costs. */
export function QuorumCalc() {
  const [replicasText, setReplicasText] = useState('3');
  const [quorumText, setQuorumText] = useState('2');
  const replicas = Number(replicasText);
  const quorum = Number(quorumText);
  let error: string | undefined;
  if (!Number.isInteger(replicas) || replicas < 1 || replicas > 15) {
    error = 'R must be a whole number from 1 to 15.';
  } else if (!Number.isInteger(quorum) || quorum < 1) {
    error = 'Q must be a whole number, at least 1.';
  } else if (quorum > replicas) {
    error = "Q can't be larger than R: the tick could never commit.";
  }
  const liars = quorum - 1;
  return (
    <Lab title="Try it: choose R and Q">
      <Controls>
        <Field label="Replicas per shard, R" value={replicasText} onChange={setReplicasText} />
        <Field label="Quorum, Q" value={quorumText} onChange={setQuorumText} />
      </Controls>
      {error ? (
        <Out error={error} />
      ) : (
        <>
          <DataTable
            head={['What', 'Value']}
            numeric={[1]}
            rows={[
              [
                'Replicas that may be offline, unreachable or too slow while the run keeps going',
                replicas - quorum,
              ],
              ['Replicas that may lie together without getting a wrong result accepted', liars],
              [
                'Still runs with that many liars present',
                replicas - liars >= quorum ? 'yes' : 'no: liars can block it',
              ],
              ['GPU work for the shard, compared with no replicas', `${replicas} ×`],
              ['Votes per tick for the shard (about 200 bytes each)', replicas],
            ]}
          />
          <Out>{verdictOf(replicas, quorum)}</Out>
        </>
      )}
    </Lab>
  );
}
