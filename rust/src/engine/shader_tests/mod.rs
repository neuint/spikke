//! GPU tests of the shader helpers in `shaders/core/navigate.wesl` and of the info helpers a model is
//! written with (`shaders/core/api.wesl`). Each test runs one entry point of
//! `shaders/core/navigate_test.wesl` (compiled by build.rs) and compares what it wrote with the host's
//! own computation, from `domain/format`. They need a GPU adapter.
//!
//! Its modules:
//!
//! - `harness`: runs one entry point over the buffers a test gives.

mod harness;
mod incoming_tests;
mod layout_tests;
mod record_tests;
mod write_tests;
