import { Link } from '../../../ds';
import { numberOf, title } from './nav';

/**
 * A link to another section of the guide, by its id: "section 7", or with `named` the section's
 * whole title ("7 · Planning: tiers and chunks"). The number follows `nav.ts`.
 */
export function Ref({ to, named = false }: { to: string; named?: boolean }) {
  return <Link href={`#${to}`}>{named ? title(to) : <>section {numberOf(to)}</>}</Link>;
}
