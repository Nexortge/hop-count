//! Searching the network: the strongest shortest path, from both sides.
//! Networks built with the public builder, searched with the public
//! interface.

use common::evidence;
use graph::{Kind, Network, NetworkBuilder};

mod common;

/// Builds a network from connections `(a, b, weight)`: artist ids, and the
/// number of tracks the two made together. Artist `n` is named "A{n}".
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

/// The ids of the artists on the path from `from` to `to`; empty if there is
/// no path.
fn path_ids(network: &Network, from: u32, to: u32) -> Vec<u32> {
    let search = network.search(from, to).expect("both artists exist");
    search
        .path
        .map(|path| path.artists.iter().map(|artist| artist.id).collect())
        .unwrap_or_default()
}

#[test]
fn neighbors_are_one_hop_apart() {
    let network = network(&[(1, 2, 1)]);

    assert_eq!(path_ids(&network, 1, 2), [1, 2]);
    assert_eq!(path_ids(&network, 2, 1), [2, 1]);
}

#[test]
fn a_shorter_path_wins_from_a_stronger_longer_one() {
    // 1 - 2 - 3 - 4 with many tracks, or 1 - 5 - 4 with one each.
    let network = network(&[(1, 2, 9), (2, 3, 9), (3, 4, 9), (1, 5, 1), (5, 4, 1)]);

    assert_eq!(path_ids(&network, 1, 4), [1, 5, 4]);
}

#[test]
fn of_two_equally_short_paths_the_strongest_wins() {
    // 1 - 2 - 3 (1 + 1 tracks) or 1 - 4 - 3 (1 + 5 tracks).
    let network = network(&[(1, 2, 1), (2, 3, 1), (1, 4, 1), (4, 3, 5)]);

    assert_eq!(path_ids(&network, 1, 3), [1, 4, 3]);
    assert_eq!(path_ids(&network, 3, 1), [3, 4, 1]);
}

#[test]
fn the_strongest_path_counts_every_hop_on_both_sides_of_the_middle() {
    // Four hops from 1 to 9, two ways: 1 - 2 - 6 - 4 - 9 is strong at the
    // start (5 + 1 + 1 + 1 = 8), 1 - 3 - 7 - 8 - 9 at the end (1 + 1 + 1 +
    // 7 = 10). Whichever side the search starts from, the second wins.
    let network = network(&[
        (1, 2, 5),
        (2, 6, 1),
        (6, 4, 1),
        (4, 9, 1),
        (1, 3, 1),
        (3, 7, 1),
        (7, 8, 1),
        (8, 9, 7),
    ]);

    assert_eq!(path_ids(&network, 1, 9), [1, 3, 7, 8, 9]);
    assert_eq!(path_ids(&network, 9, 1), [9, 8, 7, 3, 1]);
}

#[test]
fn where_the_two_searches_meet_does_not_decide_the_path() {
    // Three hops: 1 - 2 - 3 - 4 (1 + 1 + 1) or 1 - 5 - 6 - 4 (1 + 4 + 1).
    // Both searches reach the middle at the same depth; the strong middle
    // hop must win wherever they meet.
    let network = network(&[
        (1, 2, 1),
        (2, 3, 1),
        (3, 4, 1),
        (1, 5, 1),
        (5, 6, 4),
        (6, 4, 1),
    ]);

    assert_eq!(path_ids(&network, 1, 4), [1, 5, 6, 4]);
    assert_eq!(path_ids(&network, 4, 1), [4, 6, 5, 1]);
}

#[test]
fn two_ways_that_merge_before_the_searches_meet_keep_the_strongest() {
    // 1 - 2 - 4 (1 + 1) and 1 - 3 - 4 (5 + 1) merge at 4, then 4 - 5 - 6.
    // Artists 5 and 6 have many dead ends, so the search from 1 goes
    // furthest and the two ways merge on its side.
    let mut connections = vec![
        (1, 2, 1),
        (1, 3, 5),
        (2, 4, 1),
        (3, 4, 1),
        (4, 5, 1),
        (5, 6, 1),
    ];
    connections.extend((100..110).map(|n| (5, n, 1)));
    connections.extend((200..210).map(|n| (6, n, 1)));
    let network = network(&connections);

    assert_eq!(path_ids(&network, 1, 6), [1, 3, 4, 5, 6]);
    assert_eq!(path_ids(&network, 6, 1), [6, 5, 4, 3, 1]);
}

#[test]
fn the_hops_of_the_path_belong_to_its_artists() {
    let network = network(&[(1, 2, 2), (2, 3, 3)]);

    let path = network.search(1, 3).unwrap().path.unwrap();

    let weights: Vec<_> = path.hops.iter().map(|hop| hop.weight).collect();
    assert_eq!(weights, [2, 3]);
}

#[test]
fn two_islands_have_no_path() {
    let network = network(&[(1, 2, 1), (2, 3, 1), (4, 5, 1)]);

    let search = network.search(1, 5).unwrap();

    assert!(search.path.is_none());
    assert!(search.checked > 0, "the search looked at the island of 1");
}

#[test]
fn a_path_of_many_hops_is_found() {
    // A line 1 - 2 - … - 101, plus a dead end at every artist.
    let mut connections: Vec<_> = (1..=100).map(|n| (n, n + 1, 1)).collect();
    connections.extend((1..=101).map(|n| (n, 1000 + n, 1)));
    let network = network(&connections);

    let path = network.search(1, 101).unwrap().path.unwrap();

    assert_eq!(path.hops.len(), 100);
    assert_eq!(path.artists.first().unwrap().id, 1);
    assert_eq!(path.artists.last().unwrap().id, 101);
}

#[test]
fn an_artist_to_themselves_is_a_path_without_hops() {
    let network = network(&[(1, 2, 1)]);

    assert_eq!(path_ids(&network, 1, 1), [1]);
}

#[test]
fn an_unknown_artist_gives_no_search() {
    let network = network(&[(1, 2, 1)]);

    assert!(network.search(1, 99).is_none());
}

#[test]
fn a_search_that_looks_at_every_connection_counts_each_once() {
    // A line 1 - 2 - 3 - 4 - 5: from 1 to 5 the search looks at all four.
    let network = network(&[(1, 2, 1), (2, 3, 1), (3, 4, 1), (4, 5, 1)]);

    let search = network.search(1, 5).unwrap();

    assert_eq!(search.checked, 4);
}

#[test]
fn the_search_counts_the_connections_it_looked_at() {
    // A star: 1 in the middle with ten others. From 2 to 3 the search must
    // look at the connections of 2 and of 1 (or of 3).
    let connections: Vec<_> = (2..=11).map(|n| (1, n, 1)).collect();
    let network = network(&connections);

    let search = network.search(2, 3).unwrap();

    assert_eq!(path_ids(&network, 2, 3), [2, 1, 3]);
    assert!(search.checked >= 2, "{}", search.checked);
    assert!(search.checked <= 10, "{}", search.checked);
}

#[test]
fn the_search_names_a_handful_of_well_connected_artists_it_looked_at() {
    // From 1 to 3 via 2; 2 also knows 30 others, one of which (100) knows
    // twenty more.
    let mut connections = vec![(1, 2, 1), (2, 3, 1)];
    connections.extend((100..130).map(|n| (2, n, 1)));
    connections.extend((200..220).map(|n| (100, n, 1)));
    let network = network(&connections);

    let search = network.search(1, 3).unwrap();

    let visited: Vec<_> = search.visited.iter().map(|artist| artist.id).collect();
    assert!(!visited.is_empty());
    assert!(visited.len() <= graph::VISITED_NAMES, "{visited:?}");
    assert!(
        !visited.contains(&1) && !visited.contains(&3),
        "{visited:?}"
    );
    assert!(
        visited.contains(&2),
        "the best-connected artist: {visited:?}"
    );
}

#[test]
fn the_search_names_namesakes_once() {
    // From 1 to 3 via 2 or via 4, two artists with the same name.
    let mut builder = NetworkBuilder::new();
    for (track, (a, b)) in [(1, 2), (2, 3), (1, 4), (4, 3)].into_iter().enumerate() {
        let name = |id| if id == 2 || id == 4 { "Twin" } else { "Other" };
        builder.connect(
            (a, name(a)),
            (b, name(b)),
            Kind::Feature,
            evidence(),
            track as u64,
        );
    }
    let network = builder.build().0;

    let search = network.search(1, 3).unwrap();

    let names: Vec<_> = search.visited.iter().map(|artist| artist.name).collect();
    assert_eq!(names, ["Twin"]);
}

/// The number of other equally short routes from `from` to `to`.
fn other_routes(network: &Network, from: u32, to: u32) -> u64 {
    network
        .search(from, to)
        .expect("both artists exist")
        .other_routes
}

#[test]
fn a_single_shortest_path_has_no_other_routes() {
    // 1 - 2 - 3, and a longer way round 1 - 4 - 5 - 3.
    let network = network(&[(1, 2, 1), (2, 3, 1), (1, 4, 1), (4, 5, 1), (5, 3, 1)]);

    assert_eq!(other_routes(&network, 1, 3), 0);
    assert_eq!(other_routes(&network, 3, 1), 0);
}

#[test]
fn two_equally_short_paths_give_one_other_route() {
    let network = network(&[(1, 2, 1), (2, 3, 1), (1, 4, 1), (4, 3, 5)]);

    assert_eq!(other_routes(&network, 1, 3), 1);
    assert_eq!(other_routes(&network, 3, 1), 1);
}

#[test]
fn more_tracks_by_the_same_two_artists_are_no_other_route() {
    let network = network(&[(1, 2, 7), (2, 3, 4)]);

    assert_eq!(other_routes(&network, 1, 3), 0);
}

#[test]
fn a_stronger_way_reached_later_keeps_the_routes_counted_before() {
    // 1 - 2 - 4 (1 + 1) is reached first, 1 - 3 - 4 (1 + 9) later and
    // stronger; then on 4 - 5 - 6. Artists 5 and 6 have many dead ends, so
    // the two ways merge on the side of 1.
    let mut connections = vec![
        (1, 2, 1),
        (1, 3, 1),
        (2, 4, 1),
        (3, 4, 9),
        (4, 5, 1),
        (5, 6, 1),
    ];
    connections.extend((100..110).map(|n| (5, n, 1)));
    connections.extend((200..210).map(|n| (6, n, 1)));
    let network = network(&connections);

    assert_eq!(path_ids(&network, 1, 6), [1, 3, 4, 5, 6]);
    assert_eq!(other_routes(&network, 1, 6), 1);
    assert_eq!(other_routes(&network, 6, 1), 1);
}

#[test]
fn routes_multiply_on_both_sides_of_where_the_searches_meet() {
    // 1 - {2, 3} - 4 - {5, 6, 7} - 8: two ways, then three, six routes.
    let network = network(&[
        (1, 2, 1),
        (1, 3, 1),
        (2, 4, 1),
        (3, 4, 1),
        (4, 5, 1),
        (4, 6, 1),
        (4, 7, 1),
        (5, 8, 1),
        (6, 8, 1),
        (7, 8, 1),
    ]);

    assert_eq!(other_routes(&network, 1, 8), 5);
    assert_eq!(other_routes(&network, 8, 1), 5);
}

#[test]
fn routes_through_different_meeting_artists_add_up() {
    // Four hops from 1 to 9: 1 - 2 - 3 - 4 - 9 and 1 - 5 - 6 - 7 - 9, and a
    // third that shares the start and the end: 1 - 2 - 8 - 7 - 9.
    let network = network(&[
        (1, 2, 1),
        (2, 3, 1),
        (3, 4, 1),
        (4, 9, 1),
        (1, 5, 1),
        (5, 6, 1),
        (6, 7, 1),
        (7, 9, 1),
        (2, 8, 1),
        (8, 7, 1),
    ]);

    assert_eq!(other_routes(&network, 1, 9), 2);
    assert_eq!(other_routes(&network, 9, 1), 2);
}

#[test]
fn a_connection_only_on_large_tracks_is_no_other_route() {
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

    assert_eq!(other_routes(&network, 1, 3), 0);
}

#[test]
fn no_path_and_an_artist_to_themselves_have_no_other_routes() {
    let network = network(&[(1, 2, 1), (1, 3, 1), (3, 2, 1), (4, 5, 1)]);

    assert_eq!(other_routes(&network, 1, 4), 0);
    assert_eq!(other_routes(&network, 1, 1), 0);
}

#[test]
fn more_than_a_million_routes_stop_at_the_limit_without_overflowing() {
    // From 1 to 2 through twenty layers of ten artists, each artist
    // connected to every artist of the next layer: 10^20 routes, more than
    // fits in a u64.
    let layers: Vec<Vec<u32>> = (0..20)
        .map(|layer| (0..10).map(|n| 100 + layer * 10 + n).collect())
        .collect();
    let mut connections = Vec::new();
    connections.extend(layers[0].iter().map(|&n| (1, n, 1)));
    for pair in layers.windows(2) {
        for &a in &pair[0] {
            connections.extend(pair[1].iter().map(|&b| (a, b, 1)));
        }
    }
    connections.extend(layers[19].iter().map(|&n| (n, 2, 1)));
    let network = network(&connections);

    assert_eq!(other_routes(&network, 1, 2), graph::ROUTE_LIMIT);
    assert_eq!(other_routes(&network, 2, 1), graph::ROUTE_LIMIT);
    // Just above and below the limit: 10^6 routes are a million minus one
    // other route.
    assert_eq!(other_routes(&network, 1, layers[5][0]), 99_999);
    assert_eq!(other_routes(&network, 1, layers[6][0]), 999_999);
    assert_eq!(other_routes(&network, 1, layers[7][0]), graph::ROUTE_LIMIT);
}
