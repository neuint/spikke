import { useState } from 'react';
import { attempt, Code, Controls, Field, Lab, Out } from '../../../components';
import { Badge } from '../../../ds';
import { hex2, whole } from '../../../model/sizes';

/** A synapse record, byte by byte: its size follows from how many coordinates "to" has. */
export function RecordLab() {
  const [version, setVersion] = useState('1');
  const [to, setTo] = useState('6, 10, 12');
  const [info, setInfo] = useState('de ad be ef 01');

  const built = attempt(() => {
    const coordinates = to
      .split(/[,\s]+/)
      .filter(Boolean)
      .map(Number);
    const bad = coordinates.some(c => !Number.isInteger(c) || c < 0 || c > 65535);
    if (coordinates.length < 1 || coordinates.length > 64 || bad) {
      throw new Error('"to" is whole numbers from 0 to 65535, one for each dimension of the space');
    }
    const bytes = info
      .trim()
      .split(/\s+/)
      .filter(Boolean)
      .map(text => Number.parseInt(text, 16));
    if (bytes.length > 5 || bytes.some(b => Number.isNaN(b) || b < 0 || b > 255)) {
      throw new Error('info is up to 5 hex bytes');
    }
    while (bytes.length < 5) bytes.push(0);
    const first = whole(version, 0, 255);
    return {
      version: first,
      coordinates,
      record: [first, ...coordinates.flatMap(c => [c & 255, c >> 8]), ...bytes],
    };
  });
  const value = built.value;
  const toEnd = value ? 1 + 2 * value.coordinates.length : 0;
  const size = value?.record.length ?? 0;
  const last = value ? value.coordinates[value.coordinates.length - 1] : 0;
  return (
    <Lab title="Try it: build a synapse record">
      <Controls>
        <Field label="version" width="s" value={version} onChange={setVersion} />
        <Field
          label="to (one number for each dimension of the space)"
          width="l"
          value={to}
          onChange={setTo}
        />
        <Field label="info (5 hex bytes)" value={info} onChange={setInfo} />
      </Controls>
      {value && (
        <div className="bytes">
          {value.record.map((byte, at) => {
            const tone = at === 0 ? 't1' : at < toEnd ? 't3' : 't2';
            const gap = at === 0 || (at < toEnd && at % 2 === 0) ? ' gap' : '';
            const title =
              at === 0
                ? 'version'
                : at < toEnd
                  ? `to: coordinate ${Math.floor((at - 1) / 2)}, ${at % 2 ? 'low' : 'high'} byte`
                  : `info byte ${at - toEnd}`;
            return (
              <span key={at} className={tone + gap} title={title}>
                {hex2(byte)}
              </span>
            );
          })}
        </div>
      )}
      <div className="legend">
        <Badge type="primary">version</Badge>
        <Badge type="warning">to: a u16 for each dimension, low byte first</Badge>
        <Badge type="highlight">info</Badge>
      </div>
      <Out error={built.error}>
        {value && (
          <>
            {value.coordinates.length} dimension{value.coordinates.length === 1 ? '' : 's'}: 1 + 2·
            {value.coordinates.length} + 5 = {size} bytes
            {size % 4 === 0 ? ` = ${size / 4} whole words` : ', not a whole number of words'}. The
            coordinate <Code>{last}</Code> is stored as{' '}
            <Code>{`${hex2(last & 255)} ${hex2(last >> 8)}`}</Code>: low byte first. After one more
            processing run the version is <Code>{(value.version + 1) % 256}</Code>
            {value.version === 255 ? ' (it wraps).' : '.'}
          </>
        )}
      </Out>
    </Lab>
  );
}
