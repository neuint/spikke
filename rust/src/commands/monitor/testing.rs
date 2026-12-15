//! What the tests of this folder share.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::commands::monitor::http::{Method, Request, Response};
use crate::commands::monitor::service::Monitor;
use crate::domain::format::{Dimensions, Shape, Status};
use crate::domain::synapse_target::heads_bytes;
use crate::engine::graph_file::{GraphFile, Section};

pub(super) const TOKEN: &str = "secret";

pub(super) const PORT: u16 = 7700;

const HOST: &str = "127.0.0.1:7700";

/// A complete 3 × 2 graph with 2 edges per node: node byte `k` is `k`, edge byte `k` is
/// `200 - k`.
pub(super) fn graph(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    let dimensions = Dimensions::try_new(&[3, 2]).expect("a valid space");
    let shape = Shape::try_new(dimensions, 2).expect("a valid shape");
    let mut file = GraphFile::create_new(&path, shape, heads_bytes(shape.nodes)).expect("create");
    let nodes: Vec<u8> = (0..6 * 17).map(|k| k as u8).collect();
    let edges: Vec<u8> = (0..12 * 10).map(|k| (200 - k) as u8).collect();
    file.write_at(Section::Nodes, 0, &nodes).expect("nodes");
    file.write_at(Section::Edges, 0, &edges).expect("edges");
    file.set_status(Status::Complete).expect("status");
    path
}

pub(super) fn monitor(paths: &[PathBuf]) -> Monitor {
    Monitor::new(
        paths,
        TOKEN.to_string(),
        PORT,
        Some("http://localhost:3000".to_string()),
    )
}

pub(super) fn get(url: &str) -> Request<'_> {
    Request {
        method: Method::Get,
        url,
        host: Some(HOST),
        origin: None,
        authorization: Some("Bearer secret"),
    }
}

pub(super) fn body_json(response: &Response) -> Value {
    serde_json::from_slice(&response.body).expect("a JSON body")
}
