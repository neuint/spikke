import { mountArticle } from '../../../components/article';
import { Content } from './Content';
import { NAV, TITLE } from './nav';

mountArticle({
  title: TITLE,
  lede: (
    <>
      One document for everything: from a run spread over continents down to one GPU invocation
      adding a number into an array. It joins the three proposals in this folder (framework version
      3, replicas and quorum, the monitor) with what the code does today.
    </>
  ),
  nav: NAV,
  children: <Content />,
});
