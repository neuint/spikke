//! The view buffer: the lists of the chunk that runs, and growing it once when they outgrow it.

use crate::domain::synapse_target;
use crate::engine::chunk_processor::construct;
use crate::engine::chunk_processor::processor::ChunkProcessor;
use crate::platform::error::Result;

impl<'gpu> ChunkProcessor<'gpu> {
    /// Puts `view`, the view of the lists of the chunk the next ticks run
    /// (`SynapseTargets::view`), on the GPU. A file of one chunk that stays there gives it once,
    /// and again whenever a barrier changed a list; a streamed chunk gives its own with its records
    /// ([`ChunkProcessor::tick_chunk`]). Fails if it is past the room the plan made for a chunk's
    /// view (see [`ChunkProcessor::has_room_for`]).
    pub fn set_view(&mut self, view: &[u8]) -> Result<()> {
        let bytes = view.len() as u64;
        if !self.has_room_for(bytes) {
            return Err(format!(
                "the incoming lists of a chunk take {bytes} bytes, past the {} the GPU holds for a \
                 chunk's lists in this run",
                self.view_capacity
            )
            .into());
        }
        // Bytes past the view's end, left from a longer one, are never reached: no link leads
        // past its length.
        self.gpu.upload(&self.view, view)
    }

    /// Replaces the view buffer with one of `view_capacity` bytes, for lists that outgrew the room
    /// the plan made for them and that the ticks up to a common stop of replicas read
    /// (`barrier::fit_lists`): an error, not a panic, when one binding or the GPU can't hold it.
    pub fn grow_view(&mut self, view_capacity: u64) -> Result<()> {
        synapse_target::check_fits(view_capacity, construct::binding_cap(self.gpu))?;
        self.view = self.gpu.storage(view_capacity)?;
        self.view_capacity = view_capacity;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::synapse_target::SynapseTargets;
    use crate::engine::chunk_processor::testing;
    use crate::platform::gpu::Gpu;

    /// The GPU's view of the lists of `processor`, its first `bytes` bytes.
    fn gpu_view(processor: &ChunkProcessor, bytes: usize) -> Vec<u8> {
        let mut view = vec![0u8; bytes];
        processor
            .gpu
            .read_into(&processor.view, &mut view)
            .expect("read the view");
        view
    }

    /// `set_view` puts a chunk's view on the GPU, of any length within the room the plan made
    /// for it (an entry of 18 bytes in this space, so views that end inside a word), and refuses
    /// one past it, naming the room. `tick_chunk` puts the view of the chunk it runs there.
    #[test]
    fn set_view_puts_a_chunks_lists_on_the_gpu() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let shape = testing::shape();
        let capacity = 200;
        let mut processor = ChunkProcessor::try_new(&gpu, shape, 4, capacity, &testing::model(), 0)
            .expect("processor");
        assert_eq!(processor.view_capacity(), capacity);
        let mut targets = SynapseTargets::new(shape);
        let position = |index: u64| shape.dimensions.position(index);
        for (to, source, index) in [(0, 5, 0), (3, 7, 2), (1, 9, 1), (6, 2, 0)] {
            targets.append(to, &position(source), index);
        }
        let view = targets.view(0, 4);
        assert_eq!(view.len(), 8 + 32 + 3 * 18);
        processor.set_view(&view).expect("set");
        assert_eq!(gpu_view(&processor, view.len()), view);
        // A shorter view of another chunk over it.
        let other = targets.view(4, 4);
        assert_eq!(other.len(), 8 + 32 + 18);
        processor.set_view(&other).expect("set");
        assert_eq!(gpu_view(&processor, other.len()), other);
        // The view of the chunk `tick_chunk` runs.
        let (mut nodes, mut edges) = (vec![0u8; 4 * 17], vec![0u8; 4 * 3 * 12]);
        processor
            .tick_chunk(0, &mut nodes, &mut edges, &targets)
            .expect("tick");
        assert_eq!(gpu_view(&processor, view.len()), view);
        // A view past the room is refused.
        while targets.view(0, 4).len() as u64 <= capacity {
            targets.append(2, &position(1), 0);
        }
        let large = targets.view(0, 4);
        assert!(!processor.has_room_for(large.len() as u64));
        let err = processor.set_view(&large).expect_err("past the room");
        assert_eq!(
            err.to_string(),
            format!(
                "the incoming lists of a chunk take {} bytes, past the {capacity} the GPU holds \
                 for a chunk's lists in this run",
                large.len()
            )
        );
        assert!(processor.has_room_for(capacity));
    }
}
