//! What `spikke monitor` answers: the web application's files, and under `/api/` the graph files
//! it was started with. Pure request-to-response logic over the files (`Monitor`); the sockets
//! are in `serve`, `browser_socket` and `peer_socket`.
//!
//! The monitor only reads. It opens a file for each request under a shared lock, so it never
//! keeps a run from taking the file, and reports a file that a run holds as busy.
//!
//! A monitor can be given peers: other monitors, reached over the encrypted link. It then lists
//! their files next to its own and passes on requests for their bytes, so the page shows every
//! part of a network that any reachable machine holds. No monitor is special: each answers its
//! peers only about its own files (under `/peer/`), so a question never travels further than one
//! machine and can't go in circles.
//!
//! A file that a run on this machine holds (a replica, or a run of one process) is shown live:
//! the run answers for it over its local socket (`engine/live`) with its state, its traffic and its
//! records as they were after its latest tick. Any other file is listed as "not running" with the tick its last run left it
//! at and no traffic. The inboxes are what the nodes were sent in that tick. The outputs of a
//! tick are in no file: a replica answers with those of its latest tick, and for a file nobody
//! runs that section is "not found".
//!
//! In reading order:
//!
//! - `serve`: the command: binds the loopback address, prints the link, joins the link between
//!   machines, and answers until Ctrl-C.
//! - `browser_socket`: the HTTP loop on the loopback address.
//! - `peer_socket`: the socket peers connect to (`--listen`).
//! - `service`: `Monitor`, the state of one monitor.
//! - `http`: a request and its answer, whichever socket they came through.
//! - `browser`: the browser's side: the `Host`, `Origin` and token checks, the routes of `/api/`.
//! - `own_files`: this machine's own files: the list, and whole records of a section.
//! - `waiting`: requests for events that wait for one to happen.
//! - `peers`: the other monitors: their files, requests passed on, what a peer is answered.
//! - `web_assets`: the web application's build, embedded by `build.rs`.

mod browser;
mod browser_socket;
mod http;
mod own_files;
mod peer_socket;
mod peers;
mod serve;
mod service;
#[cfg(test)]
mod testing;
mod waiting;
mod web_assets;

pub use http::{Method, Request, Response};
pub use serve::{LinkOptions, serve};
pub use service::Monitor;
