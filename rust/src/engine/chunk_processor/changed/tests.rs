//! Tests of `changed`.

use super::*;

use crate::domain::format::{Dimensions, Shape};
use crate::domain::model::Model;
use crate::engine::chunk_processor::testing::{self, NODE};
use crate::platform::gpu::Gpu;

#[test]
fn a_tick_copies_back_only_the_edges_it_changed() {
    // Records of 12 bytes, three words each: 3456 synapses change in every tick, 34 batches
    // of 100 and a last one that isn't full.
    copies_back_only_the_edges_it_changed(&[16, 16, 9]);
    // Records of 10 bytes share words with their neighbours, and are gathered from where they
    // start in a word: 576 change in every tick, 5 batches of 100 and one of 76.
    copies_back_only_the_edges_it_changed(&[16, 24]);
}

/// Runs three ticks of `hebb.wesl` in a space of `sizes`, 3 synapses per neuron, with a
/// staging buffer of 100 records: the host's copy of the edges gets exactly the records each
/// tick changed.
fn copies_back_only_the_edges_it_changed(sizes: &[u32]) {
    let gpu = Gpu::try_new(None).expect("GPU adapter");
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/models/hebb.wesl"
    ));
    let model = Model::from_source(source, "hebb").expect("hebb model");
    let dimensions = Dimensions::try_new(sizes).unwrap();
    let shape = Shape::try_new(dimensions, 3).expect("shape");
    let count = shape.nodes as usize;
    let record = shape.edge_bytes() as usize;
    let mut processor = ChunkProcessor::try_new(
        &gpu,
        shape,
        count as u64,
        testing::views(count as u64),
        &model,
        0,
    )
    .expect("processor");
    let mut nodes = vec![0u8; count * NODE];
    let mut edges = vec![0u8; count * 3 * record];
    processor.create(0, &mut nodes, &mut edges).expect("create");
    processor.upload(0, &nodes, &edges).expect("upload");
    processor.limit_staging(100);
    for tick in 0..3 {
        // A copy in which every byte is wrong: only what the tick changed is put right.
        let mut held = vec![0xEEu8; edges.len()];
        let changed = processor.run_tick(&mut held).expect("tick");
        let mut on_gpu = vec![0u8; edges.len()];
        processor.read_edges(&mut on_gpu).expect("edges");
        // Neurons of an even coordinate 0 fire in even ticks, the others in odd ones, and
        // the synapses of a neuron that fires change.
        let fired =
            |edge: usize| (dimensions.position((edge / 3) as u64)[0] + tick).is_multiple_of(2);
        let expected: Vec<u64> = (0..count * 3)
            .filter(|&edge| fired(edge))
            .map(|edge| edge as u64)
            .collect();
        assert_eq!(
            changed, expected,
            "{sizes:?}: the edges tick {tick} changed"
        );
        for (edge, (held, on_gpu)) in held
            .chunks_exact(record)
            .zip(on_gpu.chunks_exact(record))
            .enumerate()
        {
            if fired(edge) {
                assert_eq!(
                    held, on_gpu,
                    "{sizes:?} tick {tick}: edge {edge} was changed"
                );
                assert_ne!(on_gpu, &edges[edge * record..(edge + 1) * record]);
            } else {
                let untouched = held.iter().all(|&b| b == 0xEE);
                assert!(untouched, "{sizes:?} tick {tick}: edge {edge}");
            }
        }
        edges = on_gpu;
        processor.end_tick().expect("end of tick");
    }
}

#[test]
fn write_edges_puts_the_hosts_records_on_the_gpu() {
    let gpu = Gpu::try_new(None).expect("GPU adapter");
    let model = Model::load(None).expect("built-in model");
    // Records of 10 bytes share words with their neighbours.
    let shape = Shape::try_new(Dimensions::try_new(&[30, 30]).unwrap(), 2).expect("shape");
    let (count, record) = (shape.nodes as usize, 10);
    let mut processor = ChunkProcessor::try_new(
        &gpu,
        shape,
        count as u64,
        testing::views(count as u64),
        &model,
        0,
    )
    .expect("processor");
    let mut nodes = vec![0u8; count * NODE];
    let mut edges = vec![0u8; count * 2 * record];
    processor.create(0, &mut nodes, &mut edges).expect("create");
    processor.upload(0, &nodes, &edges).expect("upload");
    let changed: [u64; 6] = [1, 2, 7, 9, 500, 1799];
    for &edge in &changed {
        let at = edge as usize * record;
        edges[at + 1..at + record].fill(edge as u8 ^ 0x5A);
    }
    processor.write_edges(&edges, &changed).expect("write");
    let mut on_gpu = vec![0u8; edges.len()];
    processor.read_edges(&mut on_gpu).expect("read");
    assert!(on_gpu == edges, "the GPU's edges aren't the host's");
    assert!(
        processor.write_edges(&edges, &[1800]).is_err(),
        "no edge 1800"
    );
}

/// The words of neighbouring records are joined only when the records come in order: a
/// build with debug assertions stops on records that don't.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "write_edges takes records in order")]
fn write_edges_wants_records_in_order() {
    let gpu = Gpu::try_new(None).expect("GPU adapter");
    let model = Model::load(None).expect("built-in model");
    let shape = Shape::try_new(Dimensions::try_new(&[30, 30]).unwrap(), 2).expect("shape");
    let count = shape.nodes as usize;
    let mut processor = ChunkProcessor::try_new(
        &gpu,
        shape,
        count as u64,
        testing::views(count as u64),
        &model,
        0,
    )
    .expect("processor");
    let mut nodes = vec![0u8; count * NODE];
    let mut edges = vec![0u8; count * 2 * 10];
    processor.create(0, &mut nodes, &mut edges).expect("create");
    processor.upload(0, &nodes, &edges).expect("upload");
    processor.write_edges(&edges, &[9, 1]).expect("write");
}

#[test]
#[expect(clippy::single_range_in_vec_init, reason = "a list of one batch")]
fn changed_edges_are_gathered_in_batches_that_cover_the_list() {
    let all = |count, capacity| batches(count, capacity).collect::<Vec<_>>();
    assert_eq!(all(10, 4), [0..4, 4..8, 8..10]);
    assert_eq!(all(8, 4), [0..4, 4..8]);
    assert_eq!(all(3, 4), [0..3]);
    assert_eq!(all(5, 1).len(), 5);
    assert!(all(0, 4).is_empty());
}
