use super::*;

use std::fs;

use crate::commands::replica::batch;
use crate::domain::format::{Dimensions, Shape, Shard};
use crate::platform::size;

#[test]
fn a_sync_that_cant_take_a_batch_says_the_file_is_being_written() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("part0.bin");
    // The first half of 8 neurons, 1 synapse each.
    let dimensions = Dimensions::try_new(&[8]).unwrap();
    let shape =
        Shape::try_new_shard(dimensions, 1, Shard::try_new(0, 2).unwrap(), 9).expect("shape");
    let mut file = GraphFile::create_new(
        &path,
        shape,
        crate::domain::synapse_target::heads_bytes(shape.nodes),
    )
    .expect("create");
    let before = fs::read(&path).expect("read");
    // A batch for the other half: its edit is of a synapse this file doesn't hold.
    let away = Edit {
        source: 6,
        index: 0,
        requester: 1,
        k: 0,
        info: Some([7; 5]),
        destination: None,
    };
    let batches =
        batch::batches_of_changes(&[], vec![away], &[], &[], &[0..4, 4..8]).expect("batches");
    let mut inboxes = vec![0u8; size::to_usize(shape.inbox_section_bytes())];
    let batch = Arc::new(batches[1].clone());
    let mut targets = SynapseTargets::new(shape);
    let err = take_batches_in_file(
        &mut file,
        "part0.bin",
        &[(0, batch)],
        &[0..4, 4..8],
        &mut inboxes,
        &mut targets,
    )
    .expect_err("an edit of another shard's synapse");
    let err = err.to_string();
    assert!(err.contains("isn't one of this shard's"), "{err}");
    assert!(
        err.contains(
            "part0.bin holds a part of a result and is marked \"being written\": \
                      run spikke sync again"
        ),
        "{err}"
    );
    assert_eq!(fs::read(&path).expect("read"), before, "the file changed");
}
