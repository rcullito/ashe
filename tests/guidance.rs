use ashe::guidance::{spoken_distance, Route, OFF_ROUTE_M};
use ashe::valhalla::{RouteResponse, TraceAttributes};
use ashe::Point;

/// Preston Road in Plano, TX: 0.10 mi north, across the median at Highland
/// Drive, then 0.46 mi south to a destination on the right.
fn preston() -> Route {
    let route: RouteResponse =
        serde_json::from_str(include_str!("fixtures/preston_route.json")).unwrap();
    let trace: TraceAttributes =
        serde_json::from_str(include_str!("fixtures/preston_trace.json")).unwrap();
    let leg = &route.trip.legs[0];
    Route::new(leg, trace.edges_for(leg)).unwrap()
}

const ACROSS_MEDIAN: &str = "Turn left at Highland Drive and cross the median, \
                             then turn left again onto Preston Road heading south.";
const MILE: f64 = 1609.344;

#[test]
fn route_length_matches_valhalla() {
    let miles = preston().length_m() / MILE;
    assert!((miles - 0.563).abs() < 0.01, "{miles}");
}

#[test]
fn says_one_instruction_for_each_stage_of_the_drive() {
    let route = preston();
    let turn = 0.102 * MILE;

    assert_eq!(route.say(0.0), "Drive north on Preston Road/TX 289.");
    assert_eq!(
        route.say(turn - 100.0),
        "In 300 feet, turn left at Highland Drive and cross the median, \
         then turn left again onto Preston Road heading south."
    );
    assert_eq!(route.say(turn - 10.0), ACROSS_MEDIAN);
    assert_eq!(route.say(turn + 10.0), ACROSS_MEDIAN);
    assert_eq!(
        route.say(turn + 0.21 * MILE),
        "In a quarter mile, your destination will be on the right."
    );
    assert_eq!(route.say(route.length_m()), "Your destination is on the right.");
}

#[test]
fn far_from_the_next_maneuver_it_talks_about_the_current_road() {
    let json = r#"{
        "shape": "_cd}}@~~jbvD_y|u@?",
        "maneuvers": [
            {"type": 1, "instruction": "Drive north on Long Road.", "street_names": ["Long Road"],
             "length": 62.0, "begin_shape_index": 0, "end_shape_index": 1},
            {"type": 4, "instruction": "You have arrived at your destination.",
             "length": 0.0, "begin_shape_index": 1, "end_shape_index": 1}
        ]
    }"#;
    let route = Route::new(&serde_json::from_str(json).unwrap(), &[]).unwrap();
    let length = route.length_m();
    assert_eq!(route.say(length - 5.0 * MILE), "Stay on Long Road for 5 miles.");
    assert_eq!(
        route.say(length - 0.5 * MILE),
        "In half a mile, you will arrive at your destination."
    );
}

#[test]
fn locating_a_point_on_the_route_round_trips() {
    let route = preston();
    for along in [0.0, 80.0, 400.0, route.length_m()] {
        let located = route.locate(route.point_at(along), None);
        assert!((located.along_m - along).abs() < 1.0, "{along} -> {located:?}");
        assert!(located.off_m < 1.0);
    }
}

#[test]
fn locate_stays_on_the_carriageway_the_driver_was_on() {
    let route = preston();
    // Northbound, 100 m in, with GPS drifting 15 m west toward the southbound side.
    let on_route = route.point_at(100.0);
    let drifted = Point { lon: on_route.lon - 0.00016, ..on_route };

    let anywhere = route.locate(drifted, None);
    assert!(anywhere.along_m > 200.0, "expected the southbound side: {anywhere:?}");

    let tracked = route.locate(drifted, Some(90.0));
    assert!((tracked.along_m - 100.0).abs() < 5.0, "{tracked:?}");
}

#[test]
fn a_point_far_from_the_route_is_off_it() {
    let route = preston();
    let start = route.point_at(0.0);
    let away = Point { lon: start.lon + 0.01, ..start };
    assert!(route.locate(away, Some(0.0)).off_m > OFF_ROUTE_M);
}

#[test]
fn distances_are_spoken_the_way_a_passenger_would() {
    let feet = |n: f64| n / 3.28084;
    assert_eq!(spoken_distance(feet(40.0)), "100 feet");
    assert_eq!(spoken_distance(feet(520.0)), "500 feet");
    assert_eq!(spoken_distance(0.25 * MILE), "a quarter mile");
    assert_eq!(spoken_distance(0.5 * MILE), "half a mile");
    assert_eq!(spoken_distance(0.8 * MILE), "three quarters of a mile");
    assert_eq!(spoken_distance(1.1 * MILE), "a mile");
    assert_eq!(spoken_distance(1.5 * MILE), "a mile and a half");
    assert_eq!(spoken_distance(7.4 * MILE), "7 miles");
}
