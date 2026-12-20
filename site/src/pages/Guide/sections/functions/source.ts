// Reads the functions a shader file declares, so that the test can hold the guide's function
// tables to the sources.

export type Declared = { name: string; params: { name: string; type: string }[]; returns?: string };

/** The parts of a list separated by the commas that aren't inside `<…>`. */
function splitList(list: string): string[] {
  const parts: string[] = [];
  let depth = 0;
  let part = '';
  for (const letter of list) {
    if (letter === '<') depth += 1;
    if (letter === '>') depth -= 1;
    if (letter === ',' && depth === 0) {
      parts.push(part.trim());
      part = '';
    } else {
      part += letter;
    }
  }
  if (part.trim() !== '') parts.push(part.trim());
  return parts;
}

/** Every `fn` a WESL source declares at the start of a line, in the file's order. */
export function declarationsOf(source: string): Declared[] {
  const found: Declared[] = [];
  for (const match of source.matchAll(/^fn (\w+)\((.*)\)(?: -> (.+?))? \{$/gm)) {
    const params = splitList(match[2]).map(param => {
      const colon = param.indexOf(':');
      return { name: param.slice(0, colon).trim(), type: param.slice(colon + 1).trim() };
    });
    found.push({ name: match[1], params, returns: match[3] });
  }
  return found;
}

/** A source without its comment lines and blank lines, each line without its indentation. */
export function codeLines(source: string): string[] {
  return source
    .split('\n')
    .map(line => line.trim())
    .filter(line => line !== '' && !line.startsWith('//'));
}
