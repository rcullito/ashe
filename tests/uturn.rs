use ashe::rewrite::{classify_uturn, instruction, Uturn};
use ashe::valhalla::{Edge, Maneuver, RouteResponse, TraceAttributes, UTURN_LEFT};

/// Real responses for a route on Preston Road in Plano, TX, a divided road:
/// start northbound, destination behind you on the southbound side.
const PRESTON_ROUTE: &str = include_str!("fixtures/preston_route.json");
const PRESTON_TRACE: &str = include_str!("fixtures/preston_trace.json");

fn edge(names: &[&str], heading: f64, shape: (usize, usize), traversability: &str) -> Edge {
    Edge {
        names: names.iter().map(|s| s.to_string()).collect(),
        way_id: 1,
        internal_intersection: false,
        begin_heading: heading,
        end_heading: heading,
        length: 0.1,
        begin_shape_index: shape.0,
        end_shape_index: shape.1,
        traversability: traversability.into(),
    }
}

fn uturn(begin: usize, end: usize) -> Maneuver {
    Maneuver {
        kind: UTURN_LEFT,
        instruction: "Make a left U-turn.".into(),
        street_names: vec![],
        length: 0.1,
        begin_shape_index: begin,
        end_shape_index: end,
    }
}

#[test]
fn divided_road_uturn_becomes_two_lefts_across_the_median() {
    let route: RouteResponse = serde_json::from_str(PRESTON_ROUTE).unwrap();
    let trace: TraceAttributes = serde_json::from_str(PRESTON_TRACE).unwrap();
    let leg = &route.trip.legs[0];
    assert_eq!(trace.shape, leg.shape);

    let maneuver = &leg.maneuvers[1];
    assert_eq!(
        maneuver.instruction,
        "Make a left U-turn to stay on Preston Road/TX 289."
    );
    assert_eq!(
        instruction(maneuver, &trace.edges),
        "Turn left at Highland Drive and cross the median, \
         then turn left again onto Preston Road heading south."
    );
}

#[test]
fn other_maneuvers_keep_valhallas_wording() {
    let route: RouteResponse = serde_json::from_str(PRESTON_ROUTE).unwrap();
    let trace: TraceAttributes = serde_json::from_str(PRESTON_TRACE).unwrap();
    let first = &route.trip.legs[0].maneuvers[0];
    assert_eq!(instruction(first, &trace.edges), first.instruction);
}

#[test]
fn unnamed_crossover_is_described_as_a_gap_in_the_median() {
    let edges = [
        edge(&["Main Street"], 0.0, (0, 1), "forward"),
        edge(&[], 270.0, (1, 2), "forward"),
        edge(&["Main Street"], 180.0, (2, 3), "forward"),
    ];
    assert_eq!(
        instruction(&uturn(1, 3), &edges),
        "Turn left through the gap in the median, \
         then turn left again onto Main Street heading south."
    );
}

#[test]
fn undivided_road_uturn_is_a_turn_in_place() {
    let edges = [
        edge(&["Elm Street"], 90.0, (0, 1), "both"),
        edge(&["Elm Street"], 270.0, (1, 2), "both"),
    ];
    assert_eq!(
        classify_uturn(&uturn(1, 2), &edges),
        Some(Uturn::InPlace { road: Some("Elm Street".into()) })
    );
}

#[test]
fn uturn_without_matching_edges_keeps_valhallas_wording() {
    let maneuver = uturn(1, 2);
    assert_eq!(instruction(&maneuver, &[]), maneuver.instruction);
}
