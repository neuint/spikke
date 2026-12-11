import type { ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import '../site.css';
import { Link, Text } from '../ds';
import { type NavGroup, Page } from './index';

/** Puts one of the architecture pages on the screen: its sections on the left, its text beside. */
export function mountArticle({
  title,
  lede,
  nav,
  children,
}: {
  title: string;
  lede: ReactNode;
  nav: NavGroup[];
  children: ReactNode;
}) {
  const root = document.getElementById('root');
  if (!root) return;
  createRoot(root).render(
    <Page nav={nav}>
      <Link href="../">← spikke documentation</Link>
      <Text as="h1" variant="title" id="top">
        {title}
      </Text>
      <p className="lede">{lede}</p>
      {children}
    </Page>,
  );
}
