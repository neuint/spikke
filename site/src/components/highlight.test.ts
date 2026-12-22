import { describe, expect, it } from 'vitest';
import { STEPS } from '../pages/Guide/sections/example/steps';
import { PULSE } from '../pages/Guide/sections/quick/pulse';
import { highlight, type Language } from './highlight';

/** The pieces of `code` that are something, as `text:kind`. */
const coloured = (code: string, language: Language) =>
  highlight(code, language)
    .filter(token => token.kind)
    .map(token => `${token.text}:${token.kind}`);

const text = (code: string, language: Language) =>
  highlight(code, language)
    .map(token => token.text)
    .join('');

const SHELL = `# with flags
FOO=1 ./target/release/spikke 64x64x16 3 net.0of2.bin --shard 0/2 | tee "a b.log"   # prints
(cd ../web && npm install)
hexdump -s 48 -v -e '8/4 "%u " "\\n"' fired.rec`;

const YAML = `network: 5f3a9c0e11d2b7a4    # optional
space: 64x64x16
shards:
  - neurons: 40000           # this shard's size
  - {}
inputs: [0..64, 100]
socket: 127.0.0.1:9100
    key: ed25519:…`;

const PYTHON = `# a client
import json
with connect("ws://127.0.0.1:9100") as socket:
    if frame["type"] == 'outputs':
        print(frame["tick"], -20)`;

describe('highlight', () => {
  it('never changes the code: the pieces, joined, are what was given', () => {
    expect(text(PULSE, 'wesl')).toBe(PULSE);
    for (const step of STEPS) expect(text(step.code, 'wesl')).toBe(step.code);
    expect(text(SHELL, 'shell')).toBe(SHELL);
    expect(text(YAML, 'yaml')).toBe(YAML);
    expect(text(PYTHON, 'python')).toBe(PYTHON);
    expect(text('0 5 0 100   # node 5\n\n2 700 0 -9', 'data')).toBe(
      '0 5 0 100   # node 5\n\n2 700 0 -9',
    );
    for (const language of ['wesl', 'shell', 'yaml', 'python', 'data'] as const) {
      expect(highlight('', language)).toEqual([]);
    }
  });

  it('finds the keywords, types, constants, functions and numbers of a model', () => {
    const line =
      'fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult {';
    expect(coloured(line, 'wesl')).toEqual([
      'fn:keyword',
      'neuron:function',
      'NeuronInfo:type',
      'array:type',
      'i32:type',
      'CHANNELS:constant',
      'NeuronContext:type',
      'NeuronResult:type',
    ]);
    // A digit in a name is no number, `if (` is no call, and a constructor is its type.
    expect(
      coloured('if (getNeuronI32(info, 0u) + inbox[0] > 0) { return Signal(0u, 1); }', 'wesl'),
    ).toEqual([
      'if:keyword',
      'getNeuronI32:function',
      '0u:number',
      '0:number',
      '0:number',
      'return:keyword',
      'Signal:type',
      '0u:number',
      '1:number',
    ]);
    expect(coloured('import package::core::api::{random};  // why', 'wesl')).toEqual([
      'import:keyword',
      'package:keyword',
      '// why:comment',
    ]);
    expect(
      coloured('@compute @workgroup_size(WORKGROUP_SIZE)\nvar a: ptr<function, u32>;', 'wesl'),
    ).toEqual([
      '@compute:keyword',
      '@workgroup_size:keyword',
      'WORKGROUP_SIZE:constant',
      'var:keyword',
      'ptr:type',
      'function:keyword',
      'u32:type',
    ]);
  });

  it('finds the program, its options, numbers, quoted text and comments of a command', () => {
    expect(coloured(SHELL, 'shell')).toEqual([
      '# with flags:comment',
      './target/release/spikke:command',
      '64x64x16:number',
      '3:number',
      '--shard:option',
      '0/2:number',
      'tee:command',
      '"a b.log":string',
      '# prints:comment',
      'cd:command',
      'npm:command',
      'hexdump:command',
      '-s:option',
      '48:number',
      '-v:option',
      '-e:option',
      '\'8/4 "%u " "\\n"\':string',
    ]);
  });

  it('leaves what a command printed as it is, in a block with prompts', () => {
    const block = '$ spikke digest a.bin b.bin\nnetwork 0abc at tick 200: 5d0c…e1';
    expect(coloured(block, 'shell')).toEqual(['spikke:command']);
    // Without a prompt every line is a command.
    expect(coloured('cat peers.txt\nspikke info', 'shell')).toEqual([
      'cat:command',
      'spikke:command',
    ]);
  });

  it('finds the keys, numbers and comments of a network file', () => {
    expect(coloured(YAML, 'yaml')).toEqual([
      'network:key',
      '# optional:comment',
      'space:key',
      '64x64x16:number',
      'shards:key',
      'neurons:key',
      '40000:number',
      "# this shard's size:comment",
      'inputs:key',
      '0..64:number',
      '100:number',
      'socket:key',
      '127.0.0.1:9100:number',
      'key:key',
    ]);
  });

  it('finds the comments, text, keywords and calls of the Python client', () => {
    expect(coloured(PYTHON, 'python')).toEqual([
      '# a client:comment',
      'import:keyword',
      'with:keyword',
      'connect:function',
      '"ws://127.0.0.1:9100":string',
      'as:keyword',
      'if:keyword',
      '"type":string',
      "'outputs':string",
      'print:function',
      '"tick":string',
      '20:number',
    ]);
  });

  it('finds the numbers and comments of a file of signals', () => {
    expect(coloured('# TICK NODE\n0 5 0 100   # node 5\n2 700 0 -9', 'data')).toEqual([
      '# TICK NODE:comment',
      '0:number',
      '5:number',
      '0:number',
      '100:number',
      '# node 5:comment',
      '2:number',
      '700:number',
      '0:number',
      '-9:number',
    ]);
  });
});
