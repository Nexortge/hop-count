//! The strongest routes: of all equally short routes between two artists,
//! the strongest few, without walking all of them. Networks built with the
//! public builder, asked through the public interface.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use common::evidence;
use graph::{Kind, Network, NetworkBuilder, Path, STRONGEST_ROUTES};

mod common;

/// Builds a network from connections `(a, b, weight)`: artist ids, and the
/// number of tracks the two made together.
fn network(connections: &[(u32, u32, u32)]) -> Network {
    let mut builder = NetworkBuilder::new();
    let mut track = 0;
    for &(a, b, weight) in connections {
        let (a_name, b_name) = (format!("A{a}"), format!("A{b}"));
        for _ in 0..weight {
            track += 1;
            builder.connect((a, &a_name), (b, &b_name), Kind::Feature, evidence(), track);
        }
    }
    builder.build().0
}

fn routes(network: &Network, from: u32, to: u32) -> Vec<Path<'_>> {
    network
        .strongest_routes(from, to)
        .expect("both artists exist")
}

fn ids(path: &Path<'_>) -> Vec<u32> {
    path.artists.iter().map(|artist| artist.id).collect()
}

/// The artists of each route, and its strength.
fn summary(routes: &[Path<'_>]) -> Vec<(Vec<u32>, u64)> {
    routes
        .iter()
        .map(|route| (ids(route), route.strength()))
        .collect()
}

/// Every route is a real chain of connections from `from` to `to`, as long as
/// the path, and with hops and a strength that belong to it; no route twice.
fn assert_valid(network: &Network, routes: &[Path<'_>], from: u32, to: u32) {
    let hops = routes[0].hops.len();
    let mut seen = HashSet::new();
    for route in routes {
        let ids = ids(route);
        assert_eq!((ids[0], *ids.last().unwrap()), (from, to), "{ids:?}");
        assert_eq!(route.hops.len(), hops, "{ids:?}");
        let mut strength = 0;
        for (pair, hop) in ids.windows(2).zip(&route.hops) {
            let connection = network.connection(pair[0], pair[1]).expect("connected");
            assert_eq!(connection.weight, hop.weight, "{ids:?}");
            strength += u64::from(hop.weight);
        }
        assert_eq!(route.strength(), strength, "{ids:?}");
        assert!(seen.insert(ids.clone()), "twice: {ids:?}");
    }
}

#[test]
fn three_equally_short_routes_come_strongest_first() {
    // 1 to 5 through 2 (1 + 1 tracks), 3 (3 + 1) or 4 (2 + 1).
    let network = network(&[
        (1, 2, 1),
        (2, 5, 1),
        (1, 3, 3),
        (3, 5, 1),
        (1, 4, 2),
        (4, 5, 1),
    ]);

    assert_eq!(
        summary(&routes(&network, 1, 5)),
        [(vec![1, 3, 5], 4), (vec![1, 4, 5], 3), (vec![1, 2, 5], 2)]
    );
    assert_eq!(
        summary(&routes(&network, 5, 1)),
        [(vec![5, 3, 1], 4), (vec![5, 4, 1], 3), (vec![5, 2, 1], 2)]
    );
}

#[test]
fn the_first_route_is_the_path_of_the_search() {
    // Four routes of three hops, all equally strong: the order among them is
    // fixed, and the path the search gives comes first.
    let network = network(&[
        (1, 2, 1),
        (1, 3, 1),
        (2, 4, 1),
        (3, 4, 1),
        (2, 5, 1),
        (3, 5, 1),
        (4, 6, 1),
        (5, 6, 1),
    ]);

    for (from, to) in [(1, 6), (6, 1)] {
        let path = network.search(from, to).unwrap().path.unwrap();
        let routes = routes(&network, from, to);
        assert_eq!(ids(&routes[0]), ids(&path));
        assert_eq!(routes.len(), 4);
        assert_valid(&network, &routes, from, to);
        assert_eq!(summary(&routes), summary(&self::routes(&network, from, to)));
    }
}

#[test]
fn fewer_routes_than_the_limit_are_all_there() {
    // 1 - {2, 3} - 4 - {5, 6, 7} - 8: six routes.
    let network = network(&[
        (1, 2, 1),
        (1, 3, 2),
        (2, 4, 1),
        (3, 4, 1),
        (4, 5, 1),
        (4, 6, 3),
        (4, 7, 2),
        (5, 8, 1),
        (6, 8, 1),
        (7, 8, 1),
    ]);

    let routes = routes(&network, 1, 8);

    assert_valid(&network, &routes, 1, 8);
    let strengths: Vec<_> = routes.iter().map(Path::strength).collect();
    assert_eq!(strengths, [7, 6, 6, 5, 5, 4]);
    assert_eq!(ids(&routes[0]), [1, 3, 4, 6, 8]);
}

#[test]
fn routes_through_different_meeting_artists_are_all_found() {
    // 1 - 2 - 3 - 4 - 9, 1 - 5 - 6 - 7 - 9 and 1 - 2 - 8 - 7 - 9.
    let network = network(&[
        (1, 2, 1),
        (2, 3, 1),
        (3, 4, 1),
        (4, 9, 1),
        (1, 5, 1),
        (5, 6, 1),
        (6, 7, 1),
        (7, 9, 1),
        (2, 8, 5),
        (8, 7, 1),
    ]);

    for (from, to) in [(1, 9), (9, 1)] {
        let routes = routes(&network, from, to);
        assert_valid(&network, &routes, from, to);
        assert_eq!(routes.len(), 3);
        assert_eq!(routes[0].strength(), 8);
    }
}

#[test]
fn of_many_routes_exactly_the_strongest_come_back_sorted() {
    // From 1 to 2 through three layers of seven artists, every artist
    // connected to every artist of the next layer, with made-up weights:
    // 343 routes.
    let layers: Vec<Vec<u32>> = (0..3)
        .map(|layer| (0..7).map(|n| 100 + layer * 10 + n).collect())
        .collect();
    let weight = |a: u32, b: u32| (a * 7 + b * 13) % 9 + 1;
    let mut connections = Vec::new();
    connections.extend(layers[0].iter().map(|&n| (1, n, weight(1, n))));
    for pair in layers.windows(2) {
        for &a in &pair[0] {
            connections.extend(pair[1].iter().map(|&b| (a, b, weight(a, b))));
        }
    }
    connections.extend(layers[2].iter().map(|&n| (n, 2, weight(n, 2))));
    let network = network(&connections);

    // Every route, by hand.
    let mut all = Vec::new();
    for &a in &layers[0] {
        for &b in &layers[1] {
            for &c in &layers[2] {
                all.push(u64::from(
                    weight(1, a) + weight(a, b) + weight(b, c) + weight(c, 2),
                ));
            }
        }
    }
    all.sort_unstable_by(|x, y| y.cmp(x));

    for (from, to) in [(1, 2), (2, 1)] {
        let routes = routes(&network, from, to);
        assert_valid(&network, &routes, from, to);
        let strengths: Vec<_> = routes.iter().map(Path::strength).collect();
        assert_eq!(strengths, all[..STRONGEST_ROUTES]);
    }
}

#[test]
fn more_routes_than_can_be_walked_still_give_the_strongest() {
    // From 1 to 2 through twenty layers of ten artists, each artist
    // connected to every artist of the next layer: 10^20 routes. One way
    // through is stronger than the rest.
    let layers: Vec<Vec<u32>> = (0..20)
        .map(|layer| (0..10).map(|n| 100 + layer * 10 + n).collect())
        .collect();
    let strong = |a: u32, b: u32| if a % 10 == 7 && b % 10 == 7 { 3 } else { 1 };
    let mut connections = Vec::new();
    connections.extend(layers[0].iter().map(|&n| (1, n, 1)));
    for pair in layers.windows(2) {
        for &a in &pair[0] {
            connections.extend(pair[1].iter().map(|&b| (a, b, strong(a, b))));
        }
    }
    connections.extend(layers[19].iter().map(|&n| (n, 2, 1)));
    let network = network(&connections);

    let start = Instant::now();
    let routes = routes(&network, 1, 2);

    assert!(
        start.elapsed() < Duration::from_secs(1),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(routes.len(), STRONGEST_ROUTES);
    assert_valid(&network, &routes, 1, 2);
    // All through the 7s: 2 + 19 × 3.
    assert_eq!(routes[0].strength(), 59);
    assert!(
        routes
            .windows(2)
            .all(|w| w[0].strength() >= w[1].strength())
    );
}

#[test]
fn a_connection_only_on_large_tracks_is_no_route() {
    let mut builder = NetworkBuilder::new();
    let connections = [(1, 2, false), (2, 3, false), (1, 4, true), (4, 3, false)];
    for (track, (a, b, large)) in connections.into_iter().enumerate() {
        let (a, b) = ((a, "A"), (b, "B"));
        if large {
            builder.connect_on_large_track(a, b, Kind::Feature, evidence(), track as u64);
        } else {
            builder.connect(a, b, Kind::Feature, evidence(), track as u64);
        }
    }
    let network = builder.build().0;

    assert_eq!(summary(&routes(&network, 1, 3)), [(vec![1, 2, 3], 2)]);
}

#[test]
fn no_path_gives_no_routes_and_an_artist_to_themselves_one() {
    let network = network(&[(1, 2, 1), (3, 4, 1)]);

    assert!(routes(&network, 1, 4).is_empty());
    assert_eq!(summary(&routes(&network, 1, 1)), [(vec![1], 0)]);
    assert!(network.strongest_routes(1, 99).is_none());
}
