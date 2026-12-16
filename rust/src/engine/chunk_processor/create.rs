//! The steps that make a new file: `create` fills a chunk's records, `destinations` reads
//! where its synapses lead.

use bytemuck::Zeroable;

use crate::engine::chunk_processor::params::{PARAMS_BINDING, Params, WORKGROUP_SIZE};
use crate::engine::chunk_processor::processor::{ChunkProcessor, Loaded};
use crate::platform::error::Result;
use crate::platform::gpu;

impl<'gpu> ChunkProcessor<'gpu> {
    /// Fills `nodes` and `edges`, sized for the chunk `first_node..first_node + count`
    /// (`NODE_BYTES * count` and `edge_bytes * count * edges_per_node` bytes), with the records
    /// the model gives new nodes and edges. Adds the dispatch's GPU time to
    /// [`ChunkProcessor::gpu_time`].
    pub fn create(&mut self, first_node: u64, nodes: &mut [u8], edges: &mut [u8]) -> Result<()> {
        let count = self.check(first_node, nodes.len(), edges.len())?;
        let chunk = Loaded { first_node, count };
        // The shader writes every byte of the chunk's records, so nothing is uploaded.
        self.loaded = None;
        self.write_params(chunk)?;
        self.gpu_time += self.gpu.dispatch_bindings(
            &self.create,
            &[
                (0, &self.nodes),
                (1, &self.edges),
                (2, &self.params),
                (3, &self.dimensions),
                (4, &self.first_position),
            ],
            Self::group_count(chunk),
        )?;
        self.gpu.read_into(&self.nodes, nodes)?;
        self.gpu.read_into(&self.edges, edges)
    }

    /// Where the synapses of the nodes `first_node..first_node + count` of the space lead when
    /// `create` makes them: the index in the space of each one's destination, by node and then
    /// by synapse. `first_node` is an index in the space, not in the file: a new file lists the
    /// synapses of every shard that lead into it. `count` is at most a chunk; the GPU computes
    /// them in as many dispatches as its largest binding needs. Adds the dispatches' GPU time to
    /// [`ChunkProcessor::gpu_time`].
    pub fn destinations(&mut self, first_node: u64, count: u64) -> Result<Vec<u64>> {
        let space = self.shape.dimensions.node_count();
        if count == 0
            || count > self.chunk_nodes
            || first_node.checked_add(count).is_none_or(|end| end > space)
        {
            return Err(format!(
                "the destinations of {count} nodes from node {first_node} on: not a chunk of at \
                 most {} nodes of the {space} of the space",
                self.chunk_nodes
            )
            .into());
        }
        let used = self.shape.dimensions.count();
        let node_bytes = self.shape.edges_per_node * used * size_of::<u32>() as u64;
        let limits = self.gpu.device.limits();
        let binding = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        let batch = (binding / node_bytes).min(self.chunk_nodes);
        if batch == 0 {
            return Err(format!(
                "where the {} synapses of one node lead takes {node_bytes} bytes, past the {binding} \
                 one binding of this GPU holds",
                self.shape.edges_per_node
            )
            .into());
        }
        let words = match self.destination_words.take() {
            Some(words) => words,
            None => self.gpu.storage(batch * node_bytes)?,
        };
        let mut destinations: Vec<u64> =
            Vec::with_capacity((count * self.shape.edges_per_node) as usize);
        let mut bytes: Vec<u8> = Vec::new();
        let mut first = first_node;
        let end = first_node + count;
        while first < end {
            let nodes = batch.min(end - first);
            let position = self.shape.dimensions.position(first);
            self.gpu.upload(
                &self.first_position,
                bytemuck::cast_slice(&position[..used as usize]),
            )?;
            let params = Params {
                node_count: nodes as u32,
                edges_per_node: self.shape.edges_per_node as u32,
                dimension_count: used as u32,
                network_low: self.shape.network as u32,
                network_high: (self.shape.network >> 32) as u32,
                ..Params::zeroed()
            };
            self.gpu
                .queue
                .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
            self.gpu_time += self.gpu.dispatch_bindings(
                &self.destinations,
                &[
                    (PARAMS_BINDING, &self.params),
                    (3, &self.dimensions),
                    (4, &self.first_position),
                    (18, &words),
                ],
                gpu::group_count(nodes as u32, WORKGROUP_SIZE),
            )?;
            bytes.resize((nodes * node_bytes) as usize, 0);
            self.gpu.read_into(&words, &mut bytes)?;
            let coordinates: Vec<u32> = bytemuck::pod_collect_to_vec(&bytes);
            for to in coordinates.chunks_exact(used as usize) {
                let index = self.shape.dimensions.index_of(to).ok_or_else(|| {
                    format!("a new synapse leads to {to:?}, which is outside the space")
                })?;
                destinations.push(index);
            }
            first += nodes;
        }
        self.destination_words = Some(words);
        Ok(destinations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::format::{Dimensions, Shape, Shard};
    use crate::domain::model::Model;
    use crate::engine::chunk_processor::testing::{self, EDGE, NODE, NODES};
    use crate::platform::gpu::Gpu;

    #[test]
    fn create_writes_what_the_model_gives() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let (nodes, edges, inboxes) = testing::run(&gpu, NODES, 0);
        assert!(nodes.iter().all(|&b| b == 0), "new nodes aren't zero");
        assert!(inboxes.iter().all(|&b| b == 0), "new inboxes aren't zero");
        let dimensions = testing::shape().dimensions;
        for (s, record) in edges.chunks_exact(EDGE).enumerate() {
            let (node, index) = (s / 3, s % 3);
            let to = dimensions.position(((node + index + 1) % NODES) as u64);
            let mut expected = vec![0u8; EDGE];
            for d in 0..3 {
                expected[1 + 2 * d..3 + 2 * d].copy_from_slice(&(to[d] as u16).to_le_bytes());
            }
            expected[7] = index as u8 + 1;
            assert_eq!(record, expected, "edge {index} of node {node}");
        }
    }

    /// A model whose synapse `i` leads `i + 1 + 100 · v` neurons on, `v` being the version the
    /// set-up file gives its neuron: where a synapse leads depends on the set-up files too.
    const VERSIONED_MODEL: &str = "
        import package::core::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
        import package::core::navigate::positionAfter;
        const CHANNELS: u32 = 1u;
        fn initNeuron(context: NeuronContext) -> NeuronInfo {
            var info: NeuronInfo;
            return info;
        }
        fn initSynapse(context: SynapseContext) -> SynapseInit {
            var info: SynapseInfo;
            return SynapseInit(positionAfter(context.source, context.index + 1u + 100u * context.neuronVersion), info);
        }
        fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult {
            return NeuronResult(info, 0u);
        }
        fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
            return SynapseResult(Signal(0u, 0), info, context.destination);
        }
    ";

    /// Where `create` leads each synapse of `shape`, made in one chunk: the index in the space
    /// of every synapse's "to", by node and then by synapse.
    fn created_destinations(gpu: &Gpu, shape: Shape, model: &Model) -> Vec<u64> {
        let nodes = shape.nodes as usize;
        let edge = shape.edge_bytes() as usize;
        let mut processor = ChunkProcessor::try_new(
            gpu,
            shape,
            shape.nodes,
            testing::views(shape.nodes),
            model,
            0,
        )
        .expect("processor");
        let mut node_bytes = vec![0u8; nodes * NODE];
        let mut edge_bytes = vec![0u8; nodes * 3 * edge];
        processor
            .create(0, &mut node_bytes, &mut edge_bytes)
            .expect("create");
        let to_bytes = shape.dimensions.edge_to_bytes() as usize;
        edge_bytes
            .chunks_exact(edge)
            .map(|record| {
                let to = crate::domain::format::decode_position(&record[1..1 + to_bytes]);
                shape.dimensions.index_of(&to).expect("in the space")
            })
            .collect()
    }

    #[test]
    fn destinations_are_where_create_leads_the_synapses_anywhere_in_the_space() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let setup = crate::domain::model::SetupSource {
            name: "kinds_setup".to_string(),
            source: include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/models/kinds_setup.wesl"
            ))
            .to_string(),
        };
        for model in [
            Model::load(None).expect("built-in model"),
            Model::from_sources(VERSIONED_MODEL, "versioned", &[setup]).expect("model"),
        ] {
            let dimensions = Dimensions::try_new(&[7, 11, 13]).unwrap();
            let shape_of = |shard: Shard| {
                Shape::try_new_shard(dimensions, 3, shard, 0x5e)
                    .and_then(|shape| shape.with_model(model.channels, 0))
                    .expect("shape")
            };
            let whole = created_destinations(&gpu, shape_of(Shard::WHOLE), &model);
            assert!(
                whole.iter().any(|&to| to != whole[0]),
                "the synapses lead to different neurons"
            );
            // The last of three parts, in chunks of 96 nodes, asks where the synapses of every
            // part lead: in chunks of 96 too, and of 1.
            let part = shape_of(Shard::try_new(2, 3).unwrap());
            let mut processor =
                ChunkProcessor::try_new(&gpu, part, 96, testing::views(96), &model, 0)
                    .expect("processor");
            for step in [96u64, 1] {
                let mut asked: Vec<u64> = Vec::new();
                let mut first = 0u64;
                while first < NODES as u64 {
                    let count = step.min(NODES as u64 - first);
                    asked.extend(processor.destinations(first, count).expect("destinations"));
                    first += count;
                }
                assert!(asked == whole, "in steps of {step}");
            }
            assert!(processor.destinations(1000, 2).is_err(), "past the space");
            assert!(processor.destinations(0, 97).is_err(), "past a chunk");
        }
    }
}
