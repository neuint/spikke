import { mountArticle } from '../../../components/article';
import { Content } from './Content';
import { NAV, TITLE } from './nav';

mountArticle({
  title: TITLE,
  lede: (
    <>
      A proposal, third version. spikke becomes a framework: it stores the network, runs it in
      parallel on the GPU, and spreads it over several instances. What a neuron does with its input
      and what a synapse sends is <b>not</b> part of the architecture: you write that as two small
      shader functions. Nothing here is built yet.
    </>
  ),
  nav: NAV,
  children: <Content />,
});
