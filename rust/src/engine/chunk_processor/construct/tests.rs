use super::*;

use crate::domain::synapse_target::SynapseTargets;
use crate::engine::chunk_processor::testing::{self, EDGE, NODE};

#[test]
fn rejects_chunks_that_dont_fit() {
    let gpu = Gpu::try_new(None).expect("GPU adapter");
    let empty = SynapseTargets::new(testing::shape());
    let mut processor = ChunkProcessor::try_new(
        &gpu,
        testing::shape(),
        8,
        testing::views(8),
        &testing::model(),
        0,
    )
    .expect("processor");
    let mut edges = vec![0u8; 9 * 3 * EDGE];
    let err = processor
        .create(0, &mut [0u8; 9 * NODE], &mut edges)
        .unwrap_err()
        .to_string();
    assert!(err.contains("at most 8 per chunk"), "{err}");
    let mut edges = vec![0u8; 2 * 3 * EDGE];
    assert!(
        processor
            .tick_chunk(1000, &mut [0u8; 2 * NODE], &mut edges, &empty)
            .is_err(),
        "chunk runs past the last node"
    );
    assert!(processor.run_tick(&mut []).is_err(), "nothing was uploaded");
}
