import { Badge, Tabs, Text } from '@ds';
import type { FC, ReactNode } from 'react';
import { useLocation, useNavigate } from 'react-router-dom';
import { ROUTES, USES_EXAMPLE_DATA } from '../../constants';
import * as styles from './PageLayout.css';

const PAGES = [
  { id: ROUTES.MACHINE, label: 'Machine' },
  { id: ROUTES.NETWORK, label: 'Network' },
  { id: ROUTES.BYTES, label: 'Bytes' },
];

export type PageLayoutProps = {
  children: ReactNode;
};

export const PageLayout: FC<PageLayoutProps> = ({ children }) => {
  const { pathname } = useLocation();
  const navigate = useNavigate();
  return (
    <div className={styles.layout}>
      <header className={styles.header}>
        <div className={styles.titleRow}>
          <Text variant="title" typing={false}>
            spikke monitor
          </Text>
          {USES_EXAMPLE_DATA && (
            <span className={styles.notice}>
              <Badge type="warning">example data: no monitor connected</Badge>
            </span>
          )}
        </div>
        <Tabs items={PAGES} value={pathname} onChange={navigate} aria-label="Pages" />
      </header>
      <main>{children}</main>
    </div>
  );
};
