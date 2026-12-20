/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import type { Declaration } from '../../../components';
import { STEPS } from '../sections/example/steps';
import { API } from '../sections/functions/api';
import { MODEL } from '../sections/functions/model';
import { NAVIGATE, POSITION_AFTER } from '../sections/functions/navigate';
import { codeLines, type Declared, declarationsOf } from '../sections/functions/source';

const shader = (file: string) =>
  readFileSync(resolve(__dirname, '../../../../../rust/shaders', file), 'utf8');

const api = declarationsOf(shader('core/api.wesl'));
const navigate = declarationsOf(shader('core/navigate.wesl'));
const model = shader('model.wesl');

/** A documented function as the source would declare it. */
const declared = (fn: Declaration): Declared => ({
  name: fn.name,
  params: fn.params.map(param => ({ name: param.name, type: param.type })),
  returns: fn.returns,
});

const SMALL = `
// A comment.
fn plain() {
    return;
}

fn two(info: ptr<function, NeuronInfo>, at: u32) -> array<i32, CHANNELS> {
}

    fn indented() {}
@compute @workgroup_size(WORKGROUP_SIZE)
fn tick(@builtin(global_invocation_id) gid: vec3<u32>) {
`;

describe('declarationsOf', () => {
  it('reads the name, the parameters and the return type of every fn', () => {
    expect(declarationsOf(SMALL).slice(0, 2)).toEqual([
      { name: 'plain', params: [], returns: undefined },
      {
        name: 'two',
        params: [
          { name: 'info', type: 'ptr<function, NeuronInfo>' },
          { name: 'at', type: 'u32' },
        ],
        returns: 'array<i32, CHANNELS>',
      },
    ]);
  });

  it('takes no fn that is indented', () => {
    expect(declarationsOf(SMALL).map(fn => fn.name)).not.toContain('indented');
  });

  it('gives the code of a source without comments, blank lines and indentation', () => {
    expect(codeLines(SMALL).slice(0, 3)).toEqual(['fn plain() {', 'return;', '}']);
    expect(codeLines(SMALL)).not.toContain('// A comment.');
  });
});

describe('the functions a model can call', () => {
  it('has a row for every function of api.wesl but mix', () => {
    const documented = API.map(fn => fn.name).filter(name => name !== POSITION_AFTER.name);
    expect(documented).toEqual(api.map(fn => fn.name).filter(name => name !== 'mix'));
  });

  it('declares each as api.wesl does', () => {
    for (const fn of API.filter(fn => fn !== POSITION_AFTER)) {
      expect(declared(fn)).toEqual(api.find(found => found.name === fn.name));
    }
  });
});

describe('the helpers of navigate.wesl', () => {
  it('has a row for every function of the file, once', () => {
    const documented = NAVIGATE.map(fn => fn.name);
    expect([...documented].sort()).toEqual(navigate.map(fn => fn.name).sort());
  });

  it('declares each as navigate.wesl does', () => {
    for (const fn of NAVIGATE) {
      expect(declared(fn)).toEqual(navigate.find(found => found.name === fn.name));
    }
  });
});

describe('the functions a model declares', () => {
  it('declares them as the shaders do', () => {
    const inModel = declarationsOf(model);
    for (const fn of [MODEL.initNeuron, MODEL.initSynapse, MODEL.neuron, MODEL.synapse]) {
      expect(declared(fn)).toEqual(inModel.find(found => found.name === fn.name));
    }
    expect([declared(MODEL.change)]).toEqual(declarationsOf(shader('core/changing.wesl')));
    expect([declared(MODEL.connect)]).toEqual(declarationsOf(shader('core/connecting.wesl')));
  });
});

describe('what the guide says of parameters', () => {
  const all: Declaration[] = [...API, ...NAVIGATE, ...Object.values(MODEL)];

  it('says what every parameter is', () => {
    for (const fn of all) {
      for (const param of fn.params) {
        expect(param.about.length, `${fn.name}(${param.name})`).toBeGreaterThan(10);
      }
    }
  });

  it('closes every code span it opens', () => {
    const texts = all.flatMap(fn => [
      ...fn.params.map(param => param.about),
      ...('does' in fn && typeof fn.does === 'string' ? [fn.does] : []),
    ]);
    for (const text of texts) expect(text.split('`').length % 2, text).toBe(1);
  });
});

describe('the built-in model, step by step', () => {
  it('is model.wesl, line for line', () => {
    expect(STEPS.flatMap(step => codeLines(step.code))).toEqual(codeLines(model));
  });

  it('explains every line of every step, in order', () => {
    for (const step of STEPS) {
      const explained = step.lines.flatMap(line => codeLines(line.code));
      const braces = (line: string) => line !== '}';
      expect(explained.filter(braces)).toEqual(codeLines(step.code).filter(braces));
    }
  });

  it('closes every code span it opens', () => {
    for (const line of STEPS.flatMap(step => step.lines)) {
      expect(line.does.split('`').length % 2, line.does).toBe(1);
      expect(line.why.split('`').length % 2, line.why).toBe(1);
    }
  });
});
