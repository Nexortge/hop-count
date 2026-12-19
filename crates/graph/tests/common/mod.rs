//! Helpers for the network core's tests.

use graph::Evidence;

/// Evidence with nothing in it: for tests that look at the network, not at
/// the proof tracks.
pub fn evidence() -> Evidence {
    Evidence {
        title: String::new(),
        credits: Default::default(),
        album: None,
        year: None,
        master: None,
        release: None,
        master_releases: 0,
        credited_as: Vec::new(),
    }
}
