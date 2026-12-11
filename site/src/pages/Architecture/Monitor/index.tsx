import { mountArticle } from '../../../components/article';
import { Content } from './Content';
import { NAV, TITLE } from './nav';

mountArticle({
  title: TITLE,
  lede: (
    <>
      A proposal for a web application that runs on your machine. It builds on "spikke as a
      framework" (version 3) and on "replicas, first result wins, and quorum". Nothing here is built
      yet. The three screens below are prototypes with made-up data, so you can judge them before
      any code exists.
    </>
  ),
  nav: NAV,
  children: <Content />,
});
