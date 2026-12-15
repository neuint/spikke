//! The frames of `--record` and `--record-outputs`.

use crate::commands::replica::main_thread::replica_run::ReplicaRun;
use crate::domain::events;
use crate::engine::graph_file::Section;
use crate::engine::sections::ChunkBytes;
use crate::platform::error;
use crate::platform::size;

impl ReplicaRun<'_> {
    /// Adds the frame of tick `tick`, whose result is in place, to the recordings. A recording
    /// has a frame for every tick from its first on, so one ends where this replica took a
    /// later tick's result in place of computing every tick, and the outputs' with the first
    /// tick it didn't compute itself.
    pub(super) fn record(&mut self, tick: u64) -> error::Result<()> {
        if self.feeds.nodes.is_none() && self.feeds.outputs.is_none() {
            return Ok(());
        }
        let shape = self.client.shared.shape;
        let gap = self.feeds.recorded.is_some_and(|last| tick != last + 1);
        let first = self.feeds.recorded.is_none();
        self.feeds.recorded = Some(tick);
        if (gap || self.outputs_of != Some(tick))
            && let Some(recorder) = self.feeds.outputs.take()
        {
            self.shared().tell(
                events::Kind::Warning,
                &format!(
                    "WARNING: this replica took the result of tick {tick} from its group, which \
                 comes without outputs: their recording ends with {} tick(s)",
                    recorder.finish()?
                ),
            );
        }
        if gap && let Some(recorder) = self.feeds.nodes.take() {
            self.shared().tell(
                events::Kind::Warning,
                &format!(
                    "WARNING: this replica went on to tick {tick} with a result of its group: the \
                 recording ends with {} tick(s)",
                    recorder.finish()?
                ),
            );
        }
        if let Some(recorder) = &mut self.feeds.nodes {
            if self.resident {
                self.processor.read_nodes(&mut self.nodes)?;
            }
            if first {
                recorder.set_first_tick(tick)?;
            }
            if self.in_file {
                let mut nodes: Vec<u8> = Vec::new();
                for chunk in self.plan.chunks(shape) {
                    let bytes = ChunkBytes::new(shape, &chunk);
                    nodes.resize(size::to_usize_range(&bytes.nodes).len(), 0);
                    self.file
                        .read_at(Section::Nodes, bytes.nodes.start, &mut nodes)?;
                    recorder.records(shape.first_node + chunk.start, &nodes)?;
                }
            } else {
                recorder.records(shape.first_node, &self.nodes)?;
            }
            recorder.end_tick()?;
        }
        if let Some(recorder) = &mut self.feeds.outputs {
            if self.resident {
                self.processor.read_outputs(&mut self.outputs)?;
            }
            if first {
                recorder.set_first_tick(tick)?;
            }
            recorder.records(shape.first_node, &self.outputs)?;
            recorder.end_tick()?;
        }
        Ok(())
    }
}
