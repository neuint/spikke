//! The view of a running replica for the monitor on the same machine: a Unix socket the replica
//! answers on while it holds its file, since the monitor can't read a file a run has locked.
//!
//! The socket is named after the file (a hash of its full path), in a directory only this user
//! can enter, so the monitor finds the replica that holds a file without a list of what runs.
//! Each connection carries one request, a line of text, and its answer: a line with the status
//! (as HTTP numbers them), the kind of the body and its length, then the body.
//!
//! Every request reads. There is none that changes a replica or its file, and a replica answers
//! from what its threads share: the monitor never makes a run wait.
//!
//! A run also keeps a small file (`keep`, `kept`, `take_up`) with what the monitor can't get
//! from the graph file once the run is over: its traffic by the minute and its events. The run
//! writes it, the monitor only reads it, and the next run of the file goes on from it. It is in
//! the user's state directory, so it is there after a reboot, and it is named after the part
//! of the network the file holds and the file's path, with what the file is on disk inside,
//! so it is found again for a file that was moved.
//!
//! Its modules:
//!
//! - `socket`: the Unix socket a run answers on, and the monitor's side of it.
//! - `reply`: what a run answers with.
//! - `range`: the bytes a request for whole records names.
//! - `kept`: the `.kept` file: the history a run leaves.
//! - `paths`: where the socket and the kept history are.

mod kept;
mod paths;
mod range;
mod reply;
mod socket;

pub use kept::{keep, kept, take_up};
pub use range::{MAX_BYTES_PER_REQUEST, byte_range};
pub use reply::{Kind, Reply};
pub use socket::{Listener, ask};
