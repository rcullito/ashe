//! The subset of Valhalla's `/route` and `/trace_attributes` responses we read.

use serde::Deserialize;

pub const UTURN_RIGHT: u8 = 12;
pub const UTURN_LEFT: u8 = 13;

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
