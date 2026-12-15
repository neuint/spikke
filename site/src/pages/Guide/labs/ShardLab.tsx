import { useState } from 'react';
import { Controls, Field, Lab, Out } from '../../../components';
import { Slider } from '../../../ds';
import { num, whole } from '../../../model/sizes';
import { shardRange, shardRanges } from '../../../model/space';

type Cut = { ranges: [bigint, bigint][]; refusal: string | null };

/** The sizes written in the field: a number for a shard, `-` for one that takes what is left. */
function sizesOf(text: string): (bigint | null)[] | null {
  const words = text.split(/[\s,]+/).filter(word => word !== '');
  if (words.length === 0) return null;
  return words.map(word => (/^\d+$/.test(word) ? BigInt(word) : null));
}

/** The cut the controls ask for: the sizes of a network file, or the equal split of a count. */
function cut(total: bigint, count: number, sizes: (bigint | null)[] | null): Cut {
  const equal = (n: number): [bigint, bigint][] =>
    Array.from({ length: n }, (_, k) => shardRange(total, k, n));
  if (sizes === null) return { ranges: equal(count), refusal: null };
  try {
    return { ranges: shardRanges(total, sizes), refusal: null };
  } catch (refused) {
    return { ranges: [], refusal: refused instanceof Error ? refused.message : String(refused) };
  }
}

/**
 * A network cut into shards, runs of consecutive neurons: the equal split of a count, or the
 * sizes a network file gives.
 */
export function ShardLab() {
  const [totalText, setTotalText] = useState('1001');
  const [count, setCount] = useState(3);
  const [sizesText, setSizesText] = useState('');
  const total = BigInt(whole(totalText, 1, Number.MAX_SAFE_INTEGER, 1));
  const sizes = sizesOf(sizesText);
  const { ranges, refusal } = cut(total, count, sizes);
  const shards = ranges.map(([first, end], k) => ({ k, first, end, size: end - first }));
  const n = shards.length;
  const held = shards.map(shard => shard.size);
  const spread =
    n === 0 ? 0n : held.reduce((a, b) => (b > a ? b : a)) - held.reduce((a, b) => (b < a ? b : a));
  const yaml =
    sizes === null
      ? `shards: ${count}`
      : `shards:\n${sizes.map(size => (size === null ? '  - {}' : `  - neurons: ${size}`)).join('\n')}`;
  return (
    <Lab title="Try it: cut a network">
      <Controls>
        <Field label="Neurons in the space" value={totalText} onChange={setTotalText} />
        <Slider
          size="small"
          className="w-l"
          label={`Shards (N): ${sizes === null ? count : sizes.length}`}
          min={1}
          max={12}
          value={sizes === null ? count : Math.min(12, sizes.length)}
          onChange={setCount}
          disabled={sizes !== null}
        />
        <Field
          label="Neurons of each shard, - for what is left (empty: equal)"
          value={sizesText}
          onChange={setSizesText}
          width="l"
          placeholder="600 300 -"
        />
      </Controls>
      <div className="bar">
        {shards.map(shard => (
          <div
            key={shard.k}
            className={`t${(shard.k % 4) + 1}`}
            style={{ flexGrow: Number(shard.size) || 0.0001 }}
            title={`shard ${shard.k}/${n}: neurons ${shard.first}..${shard.end}`}>
            {shard.size === 0n ? '∅' : shard.k}
          </div>
        ))}
      </div>
      <Out>
        {refusal !== null
          ? `refused: ${refusal}`
          : shards
              .map(
                shard =>
                  `shard ${shard.k}/${n}: neurons ${num(shard.first)} .. ${num(shard.end)}   (${num(shard.size)})${shard.size === 0n ? '   ← empty: refused' : ''}`,
              )
              .join('\n')}
        {refusal === null ? `\n\nsizes differ by ${spread}` : ''}
        {`\n\nin a network file:\n${yaml}`}
      </Out>
    </Lab>
  );
}
