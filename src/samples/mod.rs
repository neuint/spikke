//! Runnable samples. Each one builds its kernel from `kernels/`, runs it on
//! the device, checks the result against a plain CPU implementation, and
//! reports the kernel time.

pub mod matmul;
pub mod reduction;
pub mod saxpy;
pub mod support;
pub mod vector_add;

use crate::gpu::{Gpu, Result};

/// A runnable sample: CLI name, one-line description and entry point.
pub struct Sample {
    pub name: &'static str,
    pub about: &'static str,
    pub run: fn(&Gpu) -> Result<()>,
}

pub const ALL: &[Sample] = &[
    Sample {
        name: "vector-add",
        about: "c = a + b, one work-item per element",
        run: vector_add::run,
    },
    Sample {
        name: "saxpy",
        about: "y = alpha * x + y, in place",
        run: saxpy::run,
    },
    Sample {
        name: "reduction",
        about: "sum of a large array with local memory",
        run: reduction::run,
    },
    Sample {
        name: "matmul",
        about: "tiled matrix multiply in 2D work-groups",
        run: matmul::run,
    },
];
