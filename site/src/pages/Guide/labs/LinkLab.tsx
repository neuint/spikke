import { useEffect, useState } from 'react';
import { Controls, Lab, Out, prefersStill } from '../../../components';
import { Button, Checkbox } from '../../../ds';

type Who = 'browser' | 'fra' | 'iad';
type Message = { from: Who; to: Who; text: string; note: string; fail?: boolean; tls?: boolean };
type Switches = { token: boolean; up: boolean; real: boolean; listed: boolean };

const X: Record<Who, number> = { browser: 90, fra: 360, iad: 760 };
const ACTORS: { who: Who; title: string; about: string }[] = [
  { who: 'browser', title: 'browser', about: 'your page' },
  { who: 'fra', title: 'monitor fra', about: '127.0.0.1 + token' },
  { who: 'iad', title: 'monitor iad', about: '--listen 0.0.0.0:7701' },
];
const TOP = 64;
const GAP = 30;

/** The messages of one request for the file list, up to the first thing that stops it. */
function scenario({ token, up, real, listed }: Switches): Message[] {
  const list: Message[] = [
    {
      from: 'browser',
      to: 'fra',
      text: `GET /api/replicas${token ? '  + Bearer token' : '  (no token)'}`,
      note: 'The browser asks the monitor on its own machine, over the loopback address.',
    },
  ];
  if (!token) {
    list.push({
      from: 'fra',
      to: 'browser',
      text: '401 missing or wrong token',
      fail: true,
      note: 'Host, Origin and token are checked before anything else happens. Nothing is asked of iad.',
    });
    return list;
  }
  list.push({
    from: 'fra',
    to: 'fra',
    text: 'Host ✓  Origin ✓  token ✓ · list own files',
    note: 'fra lists its own files first: each is opened read-only under a shared lock and closed again.',
  });
  const partial = (reason: string) =>
    list.push({
      from: 'fra',
      to: 'browser',
      text: "only fra's files",
      note: `The page still works with what can be reached. /api/machines reports iad as not answering: "${reason}".`,
    });
  if (!up) {
    list.push({
      from: 'fra',
      to: 'iad',
      text: 'TCP connect → refused',
      fail: true,
      note: 'Nothing listens there. Peers are asked at the same time, so one that is gone costs one short timeout at most.',
    });
    partial('connection refused');
    return list;
  }
  list.push({
    from: 'fra',
    to: 'iad',
    text: 'TLS 1.3 hello',
    tls: true,
    note: 'fra connects to the address in its peers file. From here on everything is encrypted.',
  });
  if (!real) {
    list.push({
      from: 'iad',
      to: 'fra',
      text: 'certificate with another key',
      fail: true,
      tls: true,
      note: 'fra accepts exactly one key from this address: the one its peers file lists for iad. Anything else is not believed.',
    });
    partial('the machine there did not prove the key listed for it');
    return list;
  }
  list.push({
    from: 'iad',
    to: 'fra',
    text: "iad's key + proof it holds it ✓",
    tls: true,
    note: 'iad signs the handshake with its private key. fra checks the signature against the key listed for iad.',
  });
  if (!listed) {
    list.push({
      from: 'fra',
      to: 'iad',
      text: "fra's key + proof → not in iad's peers file",
      fail: true,
      tls: true,
      note: 'iad answers only callers whose key it lists. fra never gets to send its question.',
    });
    partial("refused: that machine does not list this machine's key");
    return list;
  }
  list.push({
    from: 'fra',
    to: 'iad',
    text: "fra's key + proof it holds it ✓",
    tls: true,
    note: 'Now both sides know who the other is, without any authority in between.',
  });
  list.push({
    from: 'fra',
    to: 'iad',
    text: 'GET /peer/replicas',
    tls: true,
    note: 'One question at a time; the connection is kept for the next. Under /peer/ a monitor speaks about its own files only.',
  });
  list.push({
    from: 'iad',
    to: 'fra',
    text: "201 · iad's own files (JSON)",
    tls: true,
    note: 'iad does not ask its own peers in turn: a request never travels further than one machine.',
  });
  list.push({
    from: 'fra',
    to: 'browser',
    text: '201 · files of fra and iad, one list',
    note: 'fra marks each of iad\'s files with "machine": "iad" (its own name for that peer) and joins the lists. The page groups them by network id.',
  });
  return list;
}

/** A request from the browser through one monitor to another, and each way it can be refused. */
export function LinkLab() {
  const [switches, setSwitches] = useState<Switches>({
    token: true,
    up: true,
    real: true,
    listed: true,
  });
  const list = scenario(switches);
  const [shown, setShown] = useState(list.length - 1);
  const flip = (key: keyof Switches) => (value: boolean) => {
    setSwitches(old => ({ ...old, [key]: value }));
    setShown(prefersStill() ? 99 : 0);
  };
  const upTo = Math.min(shown, list.length - 1);
  useEffect(() => {
    if (upTo >= list.length - 1) return;
    const timer = setTimeout(() => setShown(upTo + 1), 850);
    return () => clearTimeout(timer);
  }, [upTo, list.length]);

  const firstTls = list.findIndex(message => message.tls);
  const lastTls = list.map(message => message.tls === true).lastIndexOf(true);
  const current = list[upTo];
  return (
    <Lab title="Watch it: one request, and what can stop it">
      <Controls>
        <Checkbox checked={switches.token} onChange={flip('token')}>
          the browser has the token
        </Checkbox>
        <Checkbox checked={switches.up} onChange={flip('up')}>
          machine iad is running
        </Checkbox>
        <Checkbox checked={switches.real} onChange={flip('real')}>
          it really is iad (it has iad's key)
        </Checkbox>
        <Checkbox checked={switches.listed} onChange={flip('listed')}>
          iad lists fra's key
        </Checkbox>
        <Button size="small" onClick={() => setShown(prefersStill() ? 99 : 0)}>
          ▶ Send
        </Button>
      </Controls>
      <div className="sequence">
        <svg
          viewBox="0 0 900 330"
          role="img"
          aria-label="Sequence of a request from the browser through monitor fra to monitor iad">
          <defs>
            <marker
              id="link-arrow"
              viewBox="0 0 10 10"
              refX="9"
              refY="5"
              markerWidth="7"
              markerHeight="7"
              orient="auto-start-reverse">
              <path d="M0 0 L10 5 L0 10 z" fill="context-stroke" />
            </marker>
          </defs>
          {firstTls >= 0 && (
            <>
              <rect
                className="tls"
                x={X.fra + 8}
                y={TOP + firstTls * GAP - 20}
                width={X.iad - X.fra - 16}
                height={(lastTls - firstTls) * GAP + 32}
              />
              <text x={X.iad - 8} y={TOP + lastTls * GAP + 26} textAnchor="end">
                encrypted link, TLS 1.3
              </text>
            </>
          )}
          {ACTORS.map(actor => (
            <g key={actor.who}>
              <line className="lifeline" x1={X[actor.who]} y1={44} x2={X[actor.who]} y2={320} />
              <rect className="box" x={X[actor.who] - 78} y={4} width={156} height={40} />
              <text className="title mid" x={X[actor.who]} y={21}>
                {actor.title}
              </text>
              <text className="mid" x={X[actor.who]} y={37}>
                {actor.about}
              </text>
            </g>
          ))}
          {list.map((message, index) => {
            const y = TOP + index * GAP;
            const state = index > upTo ? undefined : message.fail ? 'fail' : 'done';
            const from = X[message.from];
            const to = X[message.to];
            const direction = to > from ? 1 : -1;
            return (
              <g key={index} className={state}>
                {message.from === message.to ? (
                  <>
                    <circle className="message" cx={from} cy={y} r={5} />
                    <text x={from + 12} y={y + 4}>
                      {message.text}
                    </text>
                  </>
                ) : (
                  <>
                    <line
                      className="message"
                      x1={from + 6 * direction}
                      y1={y}
                      x2={to - 6 * direction}
                      y2={y}
                      markerEnd="url(#link-arrow)"
                    />
                    <text className="mid" x={(from + to) / 2} y={y - 6}>
                      {message.text}
                    </text>
                  </>
                )}
              </g>
            );
          })}
        </svg>
      </div>
      <Out>
        <b>
          {upTo + 1}. {current.text}
        </b>
        {'\n'}
        {current.note}
      </Out>
    </Lab>
  );
}
