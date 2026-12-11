import { useState } from 'react';
import { Controls, Field, Lab, Out } from '../../../components';
import { Slider } from '../../../ds';
import { num, whole } from '../../../model/sizes';
import { shardRange } from '../../../model/space';

/** A network cut into N shards: runs of consecutive neurons that differ by one at most. */
export function ShardLab() {
  const [totalText, setTotalText] = useState('1001');
  const [count, setCount] = useState(3);
  const total = BigInt(whole(totalText, 1, Number.MAX_SAFE_INTEGER, 1));
  const shards = Array.from({ length: count }, (_, k) => {
    const [first, end] = shardRange(total, k, count);
    return { k, first, end, size: end - first };
  });
  const sizes = shards.map(shard => shard.size);
  const spread = sizes.reduce((a, b) => (b > a ? b : a)) - sizes.reduce((a, b) => (b < a ? b : a));
  return (
    <Lab title="Try it: cut a network">
      <Controls>
        <Field label="Neurons in the space" value={totalText} onChange={setTotalText} />
        <Slider
          size="small"
          className="w-l"
          label={`Shards (N): ${count}`}
          min={1}
          max={12}
          value={count}
          onChange={setCount}
        />
      </Controls>
      <div className="bar">
        {shards.map(shard => (
          <div
            key={shard.k}
            className={`t${(shard.k % 4) + 1}`}
            style={{ flexGrow: Number(shard.size) || 0.0001 }}
            title={`shard ${shard.k}/${count}: neurons ${shard.first}..${shard.end}`}>
            {shard.size === 0n ? '∅' : shard.k}
          </div>
        ))}
      </div>
      <Out>
        {shards
          .map(
            shard =>
              `shard ${shard.k}/${count}: neurons ${num(shard.first)} .. ${num(shard.end)}   (${num(shard.size)})${shard.size === 0n ? '   ← empty: refused' : ''}`,
          )
          .join('\n')}
        {`\n\nsizes differ by ${spread}`}
      </Out>
    </Lab>
  );
}
