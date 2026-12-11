import { mountArticle } from '../../../components/article';
import { Content } from './Content';
import { NAV, TITLE } from './nav';

mountArticle({
  title: TITLE,
  lede: (
    <>
      A proposal that extends "spikke as a framework" (version 3). That document splits one network
      over several machines. This one makes each part survive slow or broken connections between
      continents, and lets partners compute parts of the network without everyone having to trust
      every result. Nothing here is built yet.
    </>
  ),
  nav: NAV,
  children: <Content />,
});
