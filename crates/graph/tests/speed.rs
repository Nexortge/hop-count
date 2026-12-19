//! How fast a search is on a big made-up network. Slow to build, so it only
//! runs by hand:
//!
//! ```sh
//! cargo test --release -p graph --test speed -- --ignored --nocapture
//! ```

use std::time::{Duration, Instant};

use common::evidence;
use graph::{Kind, NetworkBuilder};

mod common;

const ARTISTS: u32 = 2_000_000;
const CONNECTIONS: u32 = 8_000_000;
const SEARCHES: usize = 200;

#[test]
#[ignore = "builds a big network; run by hand in release mode"]
fn a_search_on_a_big_network_stays_well_under_a_second() {
    let mut random = Random(0x5eed);
    let mut builder = NetworkBuilder::new();
    let start = Instant::now();
    for track in 0..CONNECTIONS {
        // Every artist works with some others; a few artists, the low ids,
        // with very many (like the real network's hubs).
        let a = random.below(ARTISTS);
        let b = (f64::from(ARTISTS) * random.unit().powi(3)) as u32;
        builder.connect(
            (a, ""),
            (b, ""),
            Kind::Feature,
            evidence(),
            u64::from(track),
        );
    }
    let (network, _) = builder.build();
    println!(
        "built {} artists, {} connections in {:.1?}",
        network.artist_count(),
        network.connection_count(),
        start.elapsed()
    );

    let mut times = Vec::with_capacity(SEARCHES);
    let mut route_times = Vec::with_capacity(SEARCHES);
    let mut hops = Vec::new();
    let mut most_routes = 0;
    for _ in 0..SEARCHES {
        let (from, to) = (random.below(ARTISTS), random.below(ARTISTS));
        let start = Instant::now();
        let Some(search) = network.search(from, to) else {
            continue;
        };
        times.push(start.elapsed());
        hops.extend(search.path.map(|path| path.hops.len()));
        most_routes = most_routes.max(search.other_routes);

        let start = Instant::now();
        network.strongest_routes(from, to);
        route_times.push(start.elapsed());
    }
    println!(
        "{} searches, {} with a path (up to {} hops, up to {most_routes} other routes)",
        times.len(),
        hops.len(),
        hops.iter().max().unwrap_or(&0),
    );
    for (what, times) in [("path", &mut times), ("strongest routes", &mut route_times)] {
        times.sort();
        let mean = times.iter().sum::<Duration>() / times.len() as u32;
        let slowest = *times.last().unwrap();
        println!(
            "{what}: mean {mean:.1?}, median {:.1?}, slowest {slowest:.1?}",
            times[times.len() / 2],
        );
        assert!(mean < Duration::from_millis(250), "{what}: mean {mean:?}");
        assert!(
            slowest < Duration::from_secs(1),
            "{what}: slowest {slowest:?}"
        );
    }
}

/// A small, fixed random number generator (xorshift), so every run builds
/// the same network.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u32) -> u32 {
        (self.next() % u64::from(n)) as u32
    }

    /// A number from 0 up to 1.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}
