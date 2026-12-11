import { useState } from 'react';
import { attempt, Controls, Field, Lab, Out } from '../../../components';
import { hex2, whole } from '../../../model/sizes';

const hex8 = (value: number) => `0x${(value >>> 0).toString(16).padStart(8, '0')}`;
const inMemory = (word: number) =>
  [0, 1, 2, 3].map(at => hex2((word >>> (8 * at)) & 255)).join(' ');

/** One byte read from and written into a 32-bit word, as the shader's helpers do it. */
export function ByteLab() {
  const [wordText, setWordText] = useState('a1b2c3d4');
  const [indexText, setIndexText] = useState('6');
  const [valueText, setValueText] = useState('255');
  const result = attempt(() => {
    const text = wordText.trim();
    if (!/^[0-9a-f]{1,8}$/i.test(text)) throw new Error('a word is up to 8 hex digits');
    const word = Number.parseInt(text, 16) >>> 0;
    const index = whole(indexText, 0, Number.MAX_SAFE_INTEGER);
    const value = whole(valueText, 0, 255);
    const shift = 8 * (index % 4);
    const mask = (0xff << shift) >>> 0;
    const got = (word >>> shift) & 0xff;
    const next = ((word & ~mask) | (value << shift)) >>> 0;
    return [
      `byte ${index} is in word ${index} / 4 = ${Math.floor(index / 4)}, at bit 8·(${index} % 4) = ${shift}`,
      '',
      `read    (word >> ${shift}) & 0xff          = (${hex8(word)} >> ${shift}) & 0xff = 0x${hex2(got)} = ${got}`,
      `write   (word & ~(0xff << ${shift})) | (${value} << ${shift})`,
      `      = (${hex8(word)} & ${hex8(~mask)}) | ${hex8(value << shift)} = ${hex8(next)}`,
      '',
      `in memory, low byte first:  ${inMemory(word)}   →   ${inMemory(next)}`,
    ].join('\n');
  });
  return (
    <Lab title="Try it: read and write one byte">
      <Controls>
        <Field label="The word (hex)" value={wordText} onChange={setWordText} />
        <Field label="Byte index in the buffer" value={indexText} onChange={setIndexText} />
        <Field label="New value" width="s" value={valueText} onChange={setValueText} />
      </Controls>
      <Out error={result.error}>{result.value}</Out>
    </Lab>
  );
}
