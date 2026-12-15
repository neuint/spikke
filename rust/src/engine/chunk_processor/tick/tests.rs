//! Tests of `tick`.

use super::*;

use crate::domain::digest;
use crate::domain::format::{Dimensions, Shape};
use crate::domain::model::Model;
use crate::engine::chunk_processor::testing::{self, EDGE, NODE, NODES};
use crate::platform::gpu::Gpu;

#[test]
fn every_node_reads_what_its_incoming_edges_sent_one_tick_later() {
    let gpu = Gpu::try_new(None).expect("GPU adapter");
    for ticks in 1..=3u64 {
        let (nodes, _, inboxes) = testing::run(&gpu, NODES, ticks);
        // Edges 0 and 2 send 1 and 3 on channel 0, edge 1 sends 2 on channel 1; nothing had
        // been sent before the first tick.
        let (zero, one) = if ticks == 1 { (0, 0) } else { (4, 2) };
        for (n, record) in nodes.chunks_exact(NODE).enumerate() {
            assert_eq!(record[0], 0, "a tick leaves the version of node {n}");
            let info = &record[1..];
            assert_eq!(testing::i32_at(info, 0), zero, "channel 0 of node {n}");
            assert_eq!(testing::i32_at(info, 4), one, "channel 1 of node {n}");
            assert_eq!(
                testing::i32_at(info, 8),
                4 * (ticks as i32 - 1),
                "sum of node {n}"
            );
            assert_eq!(
                testing::i32_at(info, 12),
                ticks as i32 - 1,
                "tick of node {n}"
            );
        }
        // What was sent in the last tick waits in the inboxes.
        for (n, inbox) in inboxes.chunks_exact(8).enumerate() {
            assert_eq!(
                (testing::i32_at(inbox, 0), testing::i32_at(inbox, 4)),
                (4, 2),
                "inbox {n}"
            );
        }
    }
}

#[test]
fn chunks_of_any_size_give_the_same_bytes() {
    let gpu = Gpu::try_new(None).expect("GPU adapter");
    let whole = testing::run(&gpu, NODES, 3);
    for chunk in [96, 500, 4] {
        assert!(
            testing::run(&gpu, chunk, 3) == whole,
            "chunks of {chunk} differ"
        );
    }
}

#[test]
fn the_gpu_digest_of_every_tick_is_the_hosts_in_any_chunks() {
    digests_match(&Model::load(None).expect("built-in model"));
}

#[test]
fn the_gpu_digest_covers_the_synapses_of_every_model() {
    digests_match(&Model::load(None).expect("built-in model"));
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/models/hebb.wesl"
    ));
    digests_match(&Model::from_source(source, "hebb").expect("hebb model"));
}

fn digests_match(model: &Model) {
    let gpu = Gpu::try_new(None).expect("GPU adapter");
    let dimensions = Dimensions::try_new(&[16, 16, 9]).unwrap();
    let shape = Shape::try_new(dimensions, 3).expect("shape");
    let count = shape.nodes as usize;
    let mut results: Vec<Vec<Vec<u32>>> = Vec::new();
    for chunk in [count, 1000, 96] {
        let empty = SynapseTargets::new(shape);
        let mut processor = ChunkProcessor::try_new(
            &gpu,
            shape,
            chunk as u64,
            testing::views(chunk as u64),
            model,
            0,
        )
        .expect("processor");
        let mut nodes = vec![0u8; count * NODE];
        let mut edges = vec![0u8; count * 3 * EDGE];
        let starts: Vec<usize> = (0..count).step_by(chunk).collect();
        for &start in &starts {
            let end = (start + chunk).min(count);
            processor
                .create(
                    start as u64,
                    &mut nodes[start * NODE..end * NODE],
                    &mut edges[start * 3 * EDGE..end * 3 * EDGE],
                )
                .expect("create");
        }
        let mut ticks: Vec<Vec<u32>> = Vec::new();
        for tick in 0..6 {
            for &start in &starts {
                let end = (start + chunk).min(count);
                processor
                    .tick_chunk(
                        start as u64,
                        &mut nodes[start * NODE..end * NODE],
                        &mut edges[start * 3 * EDGE..end * 3 * EDGE],
                        &empty,
                    )
                    .expect("tick");
            }
            let words = processor.seal().expect("seal");
            let mut sent = vec![0u8; count * 4];
            processor.read_next_inboxes(&mut sent).expect("inboxes");
            let mut expected = digest::node_words(&nodes);
            expected.extend(digest::inbox_words(&sent, 1));
            expected.extend(digest::edge_words(&edges, 3, EDGE as u64));
            assert_eq!(words, expected, "tick {tick} in chunks of {chunk}");
            ticks.push(words);
            processor.end_tick().expect("end of tick");
        }
        assert_ne!(ticks[4], ticks[5], "two ticks with the same digest");
        results.push(ticks);
    }
    assert!(results.windows(2).all(|pair| pair[0] == pair[1]));
}

#[test]
fn the_built_in_model_gives_the_same_bytes_in_any_chunks() {
    let gpu = Gpu::try_new(None).expect("GPU adapter");
    let model = Model::load(None).expect("built-in model");
    let shape = Shape::try_new(Dimensions::try_new(&[7, 11, 13]).unwrap(), 3).expect("shape");
    let mut results: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    for chunk in [NODES, 96] {
        let empty = SynapseTargets::new(shape);
        let mut processor = ChunkProcessor::try_new(
            &gpu,
            shape,
            chunk as u64,
            testing::views(chunk as u64),
            &model,
            0,
        )
        .expect("processor");
        let mut nodes = vec![0u8; NODES * NODE];
        let mut edges = vec![0u8; NODES * 3 * EDGE];
        for round in 0..=4 {
            for start in (0..NODES).step_by(chunk) {
                let end = (start + chunk).min(NODES);
                let node_bytes = &mut nodes[start * NODE..end * NODE];
                let edge_bytes = &mut edges[start * 3 * EDGE..end * 3 * EDGE];
                if round == 0 {
                    processor.create(start as u64, node_bytes, edge_bytes)
                } else {
                    processor
                        .tick_chunk(start as u64, node_bytes, edge_bytes, &empty)
                        .map(drop)
                }
                .expect("step");
            }
            if round > 0 {
                processor.end_tick().expect("end of tick");
            }
        }
        let mut inboxes = vec![0u8; NODES * 4];
        processor.read_inboxes(&mut inboxes).expect("inboxes");
        assert!(
            inboxes.iter().any(|&b| b != 0),
            "no neuron fired in 4 ticks"
        );
        nodes.extend_from_slice(&inboxes);
        results.push((nodes, edges));
    }
    assert!(results[0] == results[1], "chunking changed the result");
}

#[test]
fn a_tick_on_the_gpu_alone_needs_no_upload_between_ticks() {
    let gpu = Gpu::try_new(None).expect("GPU adapter");
    let (expected, edges, expected_inboxes) = testing::run(&gpu, NODES, 3);
    let mut processor = ChunkProcessor::try_new(
        &gpu,
        testing::shape(),
        NODES as u64,
        testing::views(NODES as u64),
        &testing::model(),
        0,
    )
    .expect("processor");
    let mut nodes = vec![0u8; NODES * NODE];
    let mut held = edges.clone();
    processor.upload(0, &nodes, &edges).expect("upload");
    for _ in 0..3 {
        processor.run_tick(&mut held).expect("tick");
        processor.end_tick().expect("end of tick");
    }
    assert!(held == edges, "the ring's edges don't change");
    processor.read_nodes(&mut nodes).expect("read");
    let mut inboxes = vec![0u8; NODES * 8];
    processor.read_inboxes(&mut inboxes).expect("inboxes");
    assert!(nodes == expected, "nodes differ");
    assert!(inboxes == expected_inboxes, "inboxes differ");
}
