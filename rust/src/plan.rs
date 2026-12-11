//! Storage tier and chunk planning.
//!
//! Pure arithmetic, no I/O: given the graph shape, the GPU limits and the
//! memory budgets, decide where the data lives (GPU, RAM or file) and how many
//! nodes go in each GPU chunk.

use std::fmt;
use std::ops::Range;

use crate::format::{NODE_BYTES, Shape, Shard};
use crate::gpu;

/// Largest storage binding the shaders can index with `u32` words: 4 GiB - 4.
const MAX_BINDING_BYTES: u64 = 4_294_967_292;

/// Chunks hold a multiple of this many nodes (except a single chunk, or chunks that can't hold
/// even this many).
const CHUNK_ALIGNMENT: u64 = 4;

/// GPU limits that matter for planning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpuLimits {
    /// Largest single storage binding, in bytes.
    pub binding_cap: u64,
    /// Largest single buffer, in bytes.
    pub max_buffer_size: u64,
    /// Whether the GPU shares memory with the CPU (GPU buffers count against RAM).
    pub shared_memory: bool,
}

impl GpuLimits {
    /// Builds limits; `binding_cap` is the smaller of both device limits and 4 GiB - 4.
    pub fn new(
        max_storage_buffer_binding_size: u64,
        max_buffer_size: u64,
        shared_memory: bool,
    ) -> GpuLimits {
        GpuLimits {
            binding_cap: max_storage_buffer_binding_size
                .min(max_buffer_size)
                .min(MAX_BINDING_BYTES),
            max_buffer_size,
            shared_memory,
        }
    }
}

/// Memory budgets in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budgets {
    /// Bytes the GPU may hold.
    pub gpu_bytes: u64,
    /// Bytes the host may hold.
    pub ram_bytes: u64,
}

impl Budgets {
    /// Resolves budgets from overrides or defaults.
    ///
    /// RAM defaults to half of `total_ram`. The GPU defaults to
    /// `max_buffer_size`, or on shared memory to the smaller of that and a
    /// quarter of the RAM budget.
    pub fn resolve(
        limits: &GpuLimits,
        total_ram: u64,
        ram_override: Option<u64>,
        gpu_override: Option<u64>,
    ) -> Budgets {
        let ram_bytes = ram_override.unwrap_or(total_ram / 2);
        let gpu_default = if limits.shared_memory {
            limits.max_buffer_size.min(ram_bytes / 4)
        } else {
            limits.max_buffer_size
        };
        Budgets {
            gpu_bytes: gpu_override.unwrap_or(gpu_default),
            ram_bytes,
        }
    }
}

/// Where the graph data lives while it is processed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// Everything fits in one GPU chunk.
    Gpu,
    /// The whole graph is held in RAM and streamed to the GPU in chunks.
    Ram,
    /// The graph stays in the file and is streamed through RAM in chunks.
    File,
}

impl fmt::Display for Tier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Tier::Gpu => "gpu",
            Tier::Ram => "ram",
            Tier::File => "file",
        })
    }
}

/// The chosen tier and chunking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Storage tier.
    pub tier: Tier,
    /// Nodes per chunk (the last chunk may be shorter).
    pub chunk_nodes: u64,
    /// Number of chunks.
    pub chunk_count: u64,
}

impl Plan {
    /// Node ranges of every chunk, in order; the last one may be shorter.
    pub fn chunks(&self, shape: Shape) -> impl Iterator<Item = Range<u64>> + use<> {
        let size = self.chunk_nodes;
        (0..self.chunk_count).map(move |i| i * size..((i + 1) * size).min(shape.nodes))
    }
}

/// GPU bytes of the outbox for one edge: a signal to another shard is 5 words (see
/// `OUTBOX_RECORD_SIZE` in `shaders/constants.wesl`). A whole network has no outbox.
const OUTBOX_BYTES_PER_EDGE: u64 = 20;

/// Bytes of the outbox per node of a chunk: room for a signal from every edge, if the file is
/// one shard of several.
fn outbox_bytes_per_node(shape: Shape) -> u64 {
    if shape.shard == Shard::WHOLE {
        0
    } else {
        OUTBOX_BYTES_PER_EDGE.saturating_mul(shape.edges_per_node)
    }
}

/// Which bound limits the chunk size.
#[derive(Clone, Copy)]
enum Bound {
    Binding,
    Gpu,
    Ram,
}

/// Largest chunk (in nodes) allowed by each bound, or the first bound that is zero.
fn chunk_capacity(
    shape: Shape,
    limits: &GpuLimits,
    budgets: &Budgets,
    host_bytes_per_node: u64,
) -> Result<u64, Bound> {
    let edge_bytes = shape.edge_bytes().saturating_mul(shape.edges_per_node);
    let outbox_bytes = outbox_bytes_per_node(shape);
    let per_node = NODE_BYTES.saturating_add(edge_bytes);
    let by_nodes = limits.binding_cap / NODE_BYTES;
    // The outbox is a buffer too, and the larger of the two per node when there is one.
    let by_edges = limits
        .binding_cap
        .checked_div(edge_bytes.max(outbox_bytes))
        .unwrap_or(u64::MAX);
    let by_gpu = budgets.gpu_bytes / per_node.saturating_add(outbox_bytes);
    let by_ram = budgets.ram_bytes / host_bytes_per_node;
    if by_nodes == 0 || by_edges == 0 {
        return Err(Bound::Binding);
    }
    if by_gpu == 0 {
        return Err(Bound::Gpu);
    }
    if by_ram == 0 {
        return Err(Bound::Ram);
    }
    // Chunks of a multiple of 4 nodes start on a word boundary of both sections (17-byte nodes,
    // edges of 8 to 16 bytes), so they never split a word. A single chunk has no inner boundaries, and a cap below
    // 4 can't be rounded down.
    let cap = by_nodes
        .min(by_edges)
        .min(by_gpu)
        .min(by_ram)
        .min(shape.nodes);
    Ok(if cap == shape.nodes || cap < CHUNK_ALIGNMENT {
        cap
    } else {
        cap / CHUNK_ALIGNMENT * CHUNK_ALIGNMENT
    })
}

/// Chooses the tier and chunk size for `shape`.
pub fn plan(shape: Shape, limits: &GpuLimits, budgets: &Budgets) -> gpu::Result<Plan> {
    let edge_bytes = shape.edge_bytes().saturating_mul(shape.edges_per_node);
    let per_node = NODE_BYTES.saturating_add(edge_bytes);
    let host_bytes = |tier: Tier| {
        let copies = 2 + u64::from(tier == Tier::File) + u64::from(limits.shared_memory);
        copies.saturating_mul(per_node)
    };

    let ram_cap = chunk_capacity(shape, limits, budgets, host_bytes(Tier::Ram));
    if let Ok(cap) = ram_cap
        && shape.total_bytes() as u128 + cap as u128 * host_bytes(Tier::Ram) as u128
            <= budgets.ram_bytes as u128
    {
        let chunk_nodes = cap;
        return Ok(Plan {
            tier: if cap == shape.nodes {
                Tier::Gpu
            } else {
                Tier::Ram
            },
            chunk_nodes,
            chunk_count: shape.nodes.div_ceil(chunk_nodes),
        });
    }

    match chunk_capacity(shape, limits, budgets, host_bytes(Tier::File)) {
        Ok(cap) => {
            let chunk_nodes = cap;
            Ok(Plan {
                tier: Tier::File,
                chunk_nodes,
                chunk_count: shape.nodes.div_ceil(chunk_nodes),
            })
        }
        Err(bound) => {
            let need = per_node;
            Err(match bound {
                Bound::Binding => format!(
                    "one node's edges need {edge_bytes} bytes, more than the GPU's per-buffer limit of {}",
                    limits.binding_cap
                ),
                Bound::Gpu => format!(
                    "one node needs {} bytes, more than the GPU budget of {}",
                    need.saturating_add(outbox_bytes_per_node(shape)),
                    budgets.gpu_bytes
                ),
                Bound::Ram => format!(
                    "one node needs {} bytes of host memory, more than the RAM budget of {} \
                     (pass --ram-budget)",
                    host_bytes(Tier::File),
                    budgets.ram_bytes
                ),
            }
            .into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;
    const MIB: u64 = 1 << 20;

    fn radeon() -> GpuLimits {
        GpuLimits::new(3_221_225_472, 3_221_225_472, false)
    }

    use crate::format::Dimensions;

    /// Spaces of 5 dimensions have 16-byte edges, so with 3 edges a node takes 17 + 48 = 65
    /// bytes; a line has 8-byte edges.
    fn shape(sizes: &[u32], edges: u64) -> Shape {
        Shape::try_new(Dimensions::try_new(sizes).unwrap(), edges).unwrap()
    }

    fn budgets(gpu_bytes: u64, ram_bytes: u64) -> Budgets {
        Budgets {
            gpu_bytes,
            ram_bytes,
        }
    }

    #[test]
    fn a_shard_leaves_room_for_its_outbox() {
        use crate::format::Shard;
        // 1000 nodes × 3 edges of 8 bytes: 41 bytes per node; a shard's outbox adds 3 × 20.
        let dimensions = Dimensions::try_new(&[2000]).unwrap();
        let half = Shape::try_new_shard(dimensions, 3, Shard::try_new(0, 2).unwrap(), 1).unwrap();
        let whole = shape(&[1000], 3);
        let tight = budgets(41 * 400, 8 * GIB);
        assert_eq!(plan(whole, &radeon(), &tight).unwrap().chunk_nodes, 400);
        // 41 × 400 / 101 = 162, rounded down to a multiple of 4.
        assert_eq!(plan(half, &radeon(), &tight).unwrap().chunk_nodes, 160);
        let err = plan(half, &radeon(), &budgets(100, 8 * GIB)).unwrap_err();
        assert!(
            err.to_string().contains("one node needs 101 bytes"),
            "{err}"
        );
    }

    #[test]
    fn small_graph_fits_gpu() {
        let got = plan(shape(&[1000], 3), &radeon(), &budgets(3 * GIB, 8 * GIB)).unwrap();
        assert_eq!(
            got,
            Plan {
                tier: Tier::Gpu,
                chunk_nodes: 1000,
                chunk_count: 1
            }
        );
    }

    #[test]
    fn odd_node_count_in_one_chunk() {
        let got = plan(
            shape(&[7, 11, 13], 3),
            &radeon(),
            &budgets(3 * GIB, 8 * GIB),
        )
        .unwrap();
        assert_eq!(
            got,
            Plan {
                tier: Tier::Gpu,
                chunk_nodes: 1001,
                chunk_count: 1
            }
        );
    }

    #[test]
    fn odd_node_count_fits_exactly_in_gpu_budget() {
        let got = plan(
            shape(&[7, 11, 13], 3),
            &radeon(),
            &budgets(1001 * 65, 8 * GIB),
        )
        .unwrap();
        assert_eq!(
            got,
            Plan {
                tier: Tier::Gpu,
                chunk_nodes: 1001,
                chunk_count: 1
            }
        );
    }

    #[test]
    fn ram_tier_rounds_chunk_down_to_multiple_of_4() {
        // 500 MiB / 65 bytes per node = 8_065_969 nodes, rounded down to 8_065_968.
        let got = plan(
            shape(&[10_000, 5_000, 1, 1, 2], 3),
            &radeon(),
            &budgets(500 * MIB, 8 * GIB),
        )
        .unwrap();
        assert_eq!(
            got,
            Plan {
                tier: Tier::Ram,
                chunk_nodes: 8_065_968,
                chunk_count: 13
            }
        );
    }

    #[test]
    fn shared_memory_counts_gpu_buffers_against_ram() {
        let space = shape(&[10_000, 5_500, 1, 1, 2], 3);
        let got = plan(space, &radeon(), &budgets(512 * MIB, 8 * GIB)).unwrap();
        assert_eq!(got.tier, Tier::Ram);
        let limits = GpuLimits::new(3_221_225_472, 3_221_225_472, true);
        let got = plan(space, &limits, &budgets(512 * MIB, 8 * GIB)).unwrap();
        assert_eq!(
            got,
            Plan {
                tier: Tier::File,
                chunk_nodes: 8_259_552,
                chunk_count: 14
            }
        );
    }

    #[test]
    fn file_tier_when_data_exceeds_ram() {
        let got = plan(
            shape(&[1000, 1000, 500, 1, 2], 3),
            &radeon(),
            &budgets(512 * MIB, 8 * GIB),
        )
        .unwrap();
        assert_eq!(
            got,
            Plan {
                tier: Tier::File,
                chunk_nodes: 8_259_552,
                chunk_count: 122
            }
        );
    }

    #[test]
    fn exact_multiple_of_chunk() {
        let got = plan(
            shape(&[1000, 1000, 1, 1, 2], 3),
            &radeon(),
            &budgets(65_000_000, 8 * GIB),
        )
        .unwrap();
        assert_eq!(
            got,
            Plan {
                tier: Tier::Ram,
                chunk_nodes: 1_000_000,
                chunk_count: 2
            }
        );
    }

    #[test]
    fn single_node_chunks_when_only_one_fits() {
        let got = plan(
            shape(&[5], 300_000_000),
            &radeon(),
            &budgets(3 * GIB, 8 * GIB),
        )
        .unwrap();
        assert_eq!(
            got,
            Plan {
                tier: Tier::File,
                chunk_nodes: 1,
                chunk_count: 5
            }
        );
    }

    #[test]
    fn cap_below_alignment_is_kept() {
        let got = plan(shape(&[10], 3), &radeon(), &budgets(3 * 41, 8 * GIB)).unwrap();
        assert_eq!(
            got,
            Plan {
                tier: Tier::Ram,
                chunk_nodes: 3,
                chunk_count: 4
            }
        );
    }

    #[test]
    fn rejects_node_larger_than_per_buffer_limit() {
        let err = plan(
            shape(&[1], 500_000_000),
            &radeon(),
            &budgets(3 * GIB, 8 * GIB),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("per-buffer limit"), "{err}");
    }

    #[test]
    fn huge_edge_count_does_not_overflow() {
        let err = plan(
            shape(&[1], 1_000_000_000_000_000_000),
            &radeon(),
            &budgets(3 * GIB, 8 * GIB),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("per-buffer limit"), "{err}");
    }

    #[test]
    fn rejects_node_larger_than_gpu_budget() {
        let err = plan(shape(&[1], 3), &radeon(), &budgets(10, 8 * GIB))
            .unwrap_err()
            .to_string();
        assert!(err.contains("GPU budget"), "{err}");
    }

    #[test]
    fn rejects_node_larger_than_ram_budget() {
        let err = plan(shape(&[1], 3), &radeon(), &budgets(3 * GIB, 100))
            .unwrap_err()
            .to_string();
        assert!(err.contains("RAM budget"), "{err}");
        assert!(err.contains("(pass --ram-budget)"), "{err}");
    }

    #[test]
    fn chunks_cover_all_nodes() {
        let shape = shape(&[7, 11, 13], 3);
        let plan = Plan {
            tier: Tier::Ram,
            chunk_nodes: 60,
            chunk_count: 17,
        };
        let ranges: Vec<_> = plan.chunks(shape).collect();
        assert_eq!(ranges.len(), 17);
        assert_eq!(ranges[0], 0..60);
        assert_eq!(ranges[16], 960..1001);
        for pair in ranges.windows(2) {
            assert_eq!(pair[0].end, pair[1].start);
        }
    }

    #[test]
    fn default_budgets() {
        let got = Budgets::resolve(&radeon(), 16 * GIB, None, None);
        assert_eq!(got, budgets(3_221_225_472, 8 * GIB));

        let shared = GpuLimits::new(12 * GIB, 12 * GIB, true);
        let got = Budgets::resolve(&shared, 16 * GIB, None, None);
        assert_eq!(got, budgets(2 * GIB, 8 * GIB));

        let got = Budgets::resolve(&shared, 16 * GIB, Some(4 * GIB), None);
        assert_eq!(got.gpu_bytes, GIB);
        assert_eq!(got.ram_bytes, 4 * GIB);

        let got = Budgets::resolve(&shared, 16 * GIB, None, Some(100));
        assert_eq!(got.gpu_bytes, 100);
    }

    #[test]
    fn binding_cap_clamped_to_u32_words() {
        assert_eq!(
            GpuLimits::new(48 * GIB, 48 * GIB, true).binding_cap,
            4_294_967_292
        );
    }
}
