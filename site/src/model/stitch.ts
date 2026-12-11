// How the page cuts a range of a network's neurons into requests, one for each part that holds
// some of it: the same walk as `piecesOf` in web/src/domain/network.

export type Part = { machine: string; shard: number; first: number; count: number; name: string };

export type Piece = { part: Part | null; first: number; count: number };

/** `parts` in neuron order; a piece without a part is a gap nobody holds. */
export function pieces(parts: Part[], total: number, first: number, count: number): Piece[] {
  const end = Math.min(first + count, total);
  const out: Piece[] = [];
  let at = first;
  for (const part of parts) {
    if (at >= end) break;
    const partEnd = part.first + part.count;
    if (partEnd <= at) continue;
    if (part.first > at) {
      const gapEnd = Math.min(part.first, end);
      out.push({ part: null, first: 0, count: gapEnd - at });
      at = gapEnd;
      if (at >= end) break;
    }
    const pieceEnd = Math.min(partEnd, end);
    out.push({ part, first: at - part.first, count: pieceEnd - at });
    at = pieceEnd;
  }
  if (at < end) out.push({ part: null, first: 0, count: end - at });
  return out;
}
