import { createRoot } from 'react-dom/client';
import '../../site.css';
import { Page } from '../../components';
import { Link, Text } from '../../ds';
import { Data } from './sections/Data';
import { Gpu } from './sections/Gpu';
import { Looking } from './sections/Looking';
import { Model } from './sections/Model';
import { NAV } from './sections/nav';
import { Reference } from './sections/Reference';
import { Run } from './sections/Run';
import { Start } from './sections/Start';

function Guide() {
  return (
    <Page nav={NAV}>
      <Text as="h1" variant="title" id="top">
        spikke: the guide
      </Text>
      <p className="lede">
        From the command you type down to the 32-bit words a GPU thread writes. Every section has
        something you can change and watch. Read top to bottom for the whole picture, or jump with
        the list on the left.
      </p>
      <Start />
      <Data />
      <Model />
      <Run />
      <Gpu />
      <Looking />
      <Reference />
      <p className="guide-end">
        <Link href="coverage.html">End-to-end tests: what each one covers</Link>
      </p>
    </Page>
  );
}

const root = document.getElementById('root');
if (root) createRoot(root).render(<Guide />);
