// Code as coloured pieces, for the guide's code blocks: the site's own, since the design system
// has no highlighter. It only finds what a reader's eye looks for (comments, keywords, types,
// names, numbers), it never changes the text: the pieces put together are the code.

/** What a piece of code is; each has a colour of the palette in `site.css` (`.tok-…`). */
export type Kind =
  | 'comment'
  | 'keyword'
  | 'type'
  | 'function'
  | 'constant'
  | 'number'
  | 'string'
  | 'command'
  | 'option'
  | 'key';

/** A piece of code, and what it is when it is something to colour. */
export interface Token {
  text: string;
  kind?: Kind;
}

/**
 * The languages of the guide's code blocks: a model or the shader (WESL, WGSL), commands typed in
 * a terminal, a network file (YAML), the socket's example client (Python), and a file of numbers
 * with `#` comments (`--input`). What a program printed has no language and is left as it is.
 */
export type Language = 'wesl' | 'shell' | 'yaml' | 'python' | 'data';

/** `kind` for what `pattern` (sticky) matches; a function decides by the text and what follows. */
type Rule = [pattern: RegExp, kind: Kind | ((text: string, rest: string) => Kind | undefined)];

/** Adds `text` to `tokens`, joined to the piece before it when both are plain. */
function push(tokens: Token[], text: string, kind?: Kind) {
  const last = tokens[tokens.length - 1];
  if (!text) return;
  if (!kind && last && !last.kind) last.text += text;
  else tokens.push(kind ? { text, kind } : { text });
}

/** Cuts `code` by `rules`, the first that matches at each place; the rest is plain. */
function scan(code: string, rules: Rule[]): Token[] {
  const tokens: Token[] = [];
  let at = 0;
  while (at < code.length) {
    let text = code[at];
    let kind: Kind | undefined;
    for (const [pattern, of] of rules) {
      pattern.lastIndex = at;
      const match = pattern.exec(code);
      if (!match) continue;
      text = match[0];
      kind = typeof of === 'function' ? of(text, code.slice(at + text.length)) : of;
      break;
    }
    push(tokens, text, kind);
    at += text.length;
  }
  return tokens;
}

const called = (rest: string) => /^\s*\(/.test(rest);

const WESL_KEYWORDS = new Set(
  'fn var let const override struct import package super return if else for while loop break continue switch case default true false function'.split(
    ' ',
  ),
);
const WESL_TYPES = new Set('u32 i32 f32 bool array ptr atomic vec2 vec3 vec4'.split(' '));

const WESL: Rule[] = [
  [/\/\/[^\n]*/y, 'comment'],
  [/@[A-Za-z_]\w*/y, 'keyword'],
  [/(?:0x[0-9a-fA-F]+|\d+(?:\.\d+)?)[uif]?/y, 'number'],
  [
    /[A-Za-z_]\w*/y,
    (text, rest) => {
      if (WESL_KEYWORDS.has(text)) return 'keyword';
      if (WESL_TYPES.has(text)) return 'type';
      // CHANNELS, WORKGROUP_SIZE: a constant; NeuronInfo, Signal: a type or its constructor.
      if (/^[A-Z][A-Z0-9_]+$/.test(text)) return 'constant';
      if (/^[A-Z]/.test(text)) return 'type';
      return called(rest) ? 'function' : undefined;
    },
  ],
];

const PYTHON_KEYWORDS = new Set(
  'import from as with while for in if elif else def return class try except finally raise not and or is None True False async await lambda pass break continue'.split(
    ' ',
  ),
);

const PYTHON: Rule[] = [
  [/#[^\n]*/y, 'comment'],
  [/"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'/y, 'string'],
  [/\d+(?:\.\d+)?/y, 'number'],
  [
    /[A-Za-z_]\w*/y,
    (text, rest) => {
      if (PYTHON_KEYWORDS.has(text)) return 'keyword';
      return called(rest) ? 'function' : undefined;
    },
  ],
];

const DATA: Rule[] = [
  [/#[^\n]*/y, 'comment'],
  [/-?\d+/y, 'number'],
  [/\S+/y, () => undefined],
];

/** A number as a command or a network file writes one: 100, 64x64x16, 0/2, 0..64, 127.0.0.1:9100. */
const NUMBER = /^-?\d+(?:(?:[x/:]|\.{1,2})\d+)*$/;

/** The pieces of one line of commands: spaces, a `#` comment, quoted text, `&&` and the like, words. */
const SHELL_PIECES = /(\s+)|(#.*)|('[^']*'|"[^"]*")|(&&|\|\||[|;()])|([^\s'"|;()]+)/y;

/** One line typed in a terminal: the program, its options, numbers, quoted text and the comment. */
function shellLine(line: string, tokens: Token[]) {
  let command = true;
  let at = 0;
  while (at < line.length) {
    SHELL_PIECES.lastIndex = at;
    const match = SHELL_PIECES.exec(line);
    if (!match) {
      push(tokens, line[at]);
      at += 1;
      continue;
    }
    const [text, space, comment, quoted, joint, word] = match;
    at += text.length;
    if (space) push(tokens, text);
    else if (comment) push(tokens, text, 'comment');
    else if (quoted) push(tokens, text, 'string');
    else if (joint) {
      push(tokens, text);
      command = text !== ')';
    } else if (word === '$' || (command && /^\w+=/.test(word))) {
      // The prompt, or a variable set for the command that follows.
      push(tokens, text);
    } else if (command) {
      push(tokens, text, 'command');
      command = false;
    } else if (/^--?[A-Za-z]/.test(word)) push(tokens, text, 'option');
    else push(tokens, text, NUMBER.test(word) ? 'number' : undefined);
  }
}

/**
 * Commands. In a block that marks its commands with a `$ ` prompt, the other lines are what the
 * commands printed, and stay plain.
 */
function shell(code: string): Token[] {
  const tokens: Token[] = [];
  const lines = code.split('\n');
  const prompted = lines.some(line => line.startsWith('$ '));
  lines.forEach((line, index) => {
    if (index > 0) push(tokens, '\n');
    if (prompted && !line.startsWith('$ ')) push(tokens, line);
    else shellLine(line, tokens);
  });
  return tokens;
}

/** The pieces of a YAML value: spaces, a `#` comment, brackets and commas, words. */
const YAML_PIECES = /(\s+)|(#.*)|([[\]{},])|([^\s[\]{},]+)/y;

/** A network file: the keys, the numbers among the values, and the comments. */
function yaml(code: string): Token[] {
  const tokens: Token[] = [];
  code.split('\n').forEach((line, index) => {
    if (index > 0) push(tokens, '\n');
    const key = /^(\s*(?:- )?)([A-Za-z_][\w-]*)(:)(?=\s|$)/.exec(line);
    let at = 0;
    if (key) {
      push(tokens, key[1]);
      push(tokens, key[2], 'key');
      push(tokens, key[3]);
      at = key[0].length;
    }
    while (at < line.length) {
      YAML_PIECES.lastIndex = at;
      const match = YAML_PIECES.exec(line);
      if (!match) {
        push(tokens, line[at]);
        at += 1;
        continue;
      }
      const [text, , comment, , word] = match;
      at += text.length;
      if (comment) push(tokens, text, 'comment');
      else push(tokens, text, word && NUMBER.test(word) ? 'number' : undefined);
    }
  });
  return tokens;
}

/** `code` cut into pieces, each with what it is in `language`. Their texts, joined, are `code`. */
export function highlight(code: string, language: Language): Token[] {
  switch (language) {
    case 'wesl':
      return scan(code, WESL);
    case 'python':
      return scan(code, PYTHON);
    case 'data':
      return scan(code, DATA);
    case 'shell':
      return shell(code);
    case 'yaml':
      return yaml(code);
  }
}
