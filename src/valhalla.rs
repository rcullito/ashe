//! The subset of Valhalla's `/route` and `/trace_attributes` API we use.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::Point;

/// Public demo server. Fine for prototyping, not for real traffic.
pub const SERVER: &str = "https://valhalla1.openstreetmap.de";

pub const DESTINATION: u8 = 4;
pub const DESTINATION_RIGHT: u8 = 5;
pub const DESTINATION_LEFT: u8 = 6;
pub const UTURN_RIGHT: u8 = 12;
pub const UTURN_LEFT: u8 = 13;

/// Body for `/route`. `heading` is the compass direction of travel at `from`;
/// without it the route may set off either way along the road.
pub fn route_request(from: Point, heading: Option<f64>, to: Point) -> Value {
    let mut origin = json!({ "lat": from.lat, "lon": from.lon });
    if let Some(heading) = heading {
        origin["heading"] = json!(heading.round());
        origin["heading_tolerance"] = json!(45);
    }
    json!({
        "locations": [origin, { "lat": to.lat, "lon": to.lon }],
        "costing": "auto",
        "units": "miles",
    })
}

/// Body for `/trace_attributes`, asking for the edges under a route's shape.
pub fn trace_request(shape: &str) -> Value {
    json!({
        "encoded_polyline": shape,
        "shape_match": "edge_walk",
        "costing": "auto",
        "units": "miles",
    })
}

#[derive(Debug, Deserialize)]
pub struct RouteResponse {
    pub trip: Trip,
}

#[derive(Debug, Deserialize)]
pub struct Trip {
    pub legs: Vec<Leg>,
}

#[derive(Debug, Deserialize)]
pub struct Leg {
    pub maneuvers: Vec<Maneuver>,
    /// Encoded polyline (precision 6) that the shape indices point into.
    pub shape: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Maneuver {
    #[serde(rename = "type")]
    pub kind: u8,
    pub instruction: String,
    #[serde(default)]
    pub street_names: Vec<String>,
    pub length: f64,
    pub begin_shape_index: usize,
    pub end_shape_index: usize,
}

impl Maneuver {
    pub fn is_uturn(&self) -> bool {
        matches!(self.kind, UTURN_LEFT | UTURN_RIGHT)
    }
}

#[derive(Debug, Deserialize)]
pub struct TraceAttributes {
    pub edges: Vec<Edge>,
    pub shape: String,
}

impl TraceAttributes {
    /// The edges, provided they can be matched to `leg`'s maneuvers. Matching
    /// is by shape index, which only holds when both describe the same polyline.
    pub fn edges_for(&self, leg: &Leg) -> &[Edge] {
        if self.shape == leg.shape {
            &self.edges
        } else {
            &[]
        }
    }
}

/// One road segment of the path, before Valhalla groups segments into maneuvers.
#[derive(Debug, Clone, Deserialize)]
pub struct Edge {
    #[serde(default)]
    pub names: Vec<String>,
    pub way_id: u64,
    /// True for the short connectors inside an intersection, e.g. the piece of
    /// cross street between the two carriageways of a divided road.
    #[serde(default)]
    pub internal_intersection: bool,
    pub begin_heading: f64,
    pub end_heading: f64,
    pub length: f64,
    pub begin_shape_index: usize,
    pub end_shape_index: usize,
    /// "forward" or "backward" on a one-way segment, "both" on a two-way one.
    pub traversability: String,
}

impl Edge {
    pub fn is_one_way(&self) -> bool {
        self.traversability != "both"
    }
}
