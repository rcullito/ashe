//! Turns a route plus a position into the one instruction worth showing.

use crate::rewrite;
use crate::valhalla::{Edge, Leg, DESTINATION, DESTINATION_LEFT, DESTINATION_RIGHT};
use crate::Point;

const EARTH_RADIUS_M: f64 = 6_371_000.0;
const METERS_PER_MILE: f64 = 1609.344;
const FEET_PER_METER: f64 = 3.28084;

/// Further than this from the route, the driver has left it.
pub const OFF_ROUTE_M: f64 = 50.0;

/// Within this distance of a maneuver, say it with no distance in front.
const NOW_M: f64 = 30.0;
/// Keep saying a maneuver this far past its start, while the driver is still making it.
const HOLD_M: f64 = 20.0;
/// How far the opening "Drive north on ..." instruction stays up.
const START_M: f64 = 40.0;
/// Beyond this, talk about the road being followed rather than the next maneuver.
const FAR_M: f64 = 1.25 * METERS_PER_MILE;
/// Stretch of route around the last known position that `locate` tries first.
const SEARCH_BEHIND_M: f64 = 50.0;
const SEARCH_AHEAD_M: f64 = 300.0;
/// Within that stretch, each meter of jump along the route counts as this many
/// meters of extra distance from it.
const JUMP_WEIGHT: f64 = 0.25;

#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    points: Vec<Point>,
    /// Distance from the start of the route to each point, in meters.
    along: Vec<f64>,
    steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq)]
struct Step {
    kind: u8,
    instruction: String,
    street: Option<String>,
    begin_m: f64,
}

/// A position snapped onto the route.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Located {
    pub along_m: f64,
    /// How far the real position is from the snapped one.
    pub off_m: f64,
}

impl Route {
    /// `None` when the leg has no usable shape or no maneuvers.
    pub fn new(leg: &Leg, edges: &[Edge]) -> Option<Route> {
        let points = decode_polyline(&leg.shape);
        if points.len() < 2 || leg.maneuvers.is_empty() {
            return None;
        }
        let mut along = vec![0.0];
        for pair in points.windows(2) {
            along.push(along[along.len() - 1] + distance_m(pair[0], pair[1]));
        }
        let steps = leg
            .maneuvers
            .iter()
            .map(|maneuver| Step {
                kind: maneuver.kind,
                instruction: rewrite::instruction(maneuver, edges),
                street: maneuver.street_names.first().cloned(),
                begin_m: along[maneuver.begin_shape_index.min(along.len() - 1)],
            })
            .collect();
        Some(Route { points, along, steps })
    }

    pub fn length_m(&self) -> f64 {
        self.along[self.along.len() - 1]
    }

    /// Snaps `point` onto the route. `last_along_m` is where the driver was a
    /// moment ago; the stretch around it is preferred, and small jumps within
    /// it, so that where the route doubles back on itself (as after a U-turn)
    /// the position doesn't jump to the other carriageway.
    pub fn locate(&self, point: Point, last_along_m: Option<f64>) -> Located {
        if let Some(last) = last_along_m {
            let nearby = self.nearest(
                point,
                last - SEARCH_BEHIND_M,
                last + SEARCH_AHEAD_M,
                |l| l.off_m + JUMP_WEIGHT * (l.along_m - last).abs(),
            );
            if let Some(located) = nearby.filter(|l| l.off_m <= OFF_ROUTE_M) {
                return located;
            }
        }
        self.nearest(point, 0.0, f64::INFINITY, |l| l.off_m)
            .expect("a route has at least one segment")
    }

    /// The lowest-`cost` snap of `point` onto the segments between `from_m` and `to_m`.
    fn nearest(
        &self,
        point: Point,
        from_m: f64,
        to_m: f64,
        cost: impl Fn(&Located) -> f64,
    ) -> Option<Located> {
        (0..self.points.len() - 1)
            .filter(|&i| self.along[i + 1] >= from_m && self.along[i] <= to_m)
            .map(|i| {
                let (fraction, off_m) = project(point, self.points[i], self.points[i + 1]);
                Located {
                    along_m: self.along[i] + fraction * (self.along[i + 1] - self.along[i]),
                    off_m,
                }
            })
            .min_by(|a, b| cost(a).total_cmp(&cost(b)))
    }

    /// The point `along_m` meters into the route.
    pub fn point_at(&self, along_m: f64) -> Point {
        let along_m = along_m.clamp(0.0, self.length_m());
        let i = self
            .along
            .partition_point(|&d| d <= along_m)
            .clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        let span = self.along[i] - self.along[i - 1];
        let t = if span > 0.0 { (along_m - self.along[i - 1]) / span } else { 0.0 };
        Point {
            lat: a.lat + t * (b.lat - a.lat),
            lon: a.lon + t * (b.lon - a.lon),
        }
    }

    /// The single instruction for a driver `along_m` meters into the route.
    pub fn say(&self, along_m: f64) -> String {
        let current = self
            .steps
            .iter()
            .rposition(|step| step.begin_m <= along_m)
            .unwrap_or(0);
        let step = &self.steps[current];
        let Some(next) = self.steps.get(current + 1) else {
            return step.instruction.clone();
        };

        let to_next = next.begin_m - along_m;
        if to_next <= NOW_M {
            return next.instruction.clone();
        }
        let hold = if current == 0 { START_M } else { HOLD_M };
        if along_m - step.begin_m <= hold {
            return step.instruction.clone();
        }

        let distance = spoken_distance(to_next);
        if to_next > FAR_M {
            match &step.street {
                Some(street) => format!("Stay on {street} for {distance}."),
                None => format!("Keep going for {distance}."),
            }
        } else {
            format!("In {distance}, {}", next.approaching())
        }
    }
}

impl Step {
    /// The instruction as it reads after "In a quarter mile, ".
    fn approaching(&self) -> String {
        match self.kind {
            DESTINATION => "you will arrive at your destination.".into(),
            DESTINATION_RIGHT => "your destination will be on the right.".into(),
            DESTINATION_LEFT => "your destination will be on the left.".into(),
            _ => {
                let mut chars = self.instruction.chars();
                match chars.next() {
                    Some(first) => first.to_lowercase().chain(chars).collect(),
                    None => String::new(),
                }
            }
        }
    }
}

/// A distance the way a passenger would say it: "500 feet", "a quarter mile".
pub fn spoken_distance(meters: f64) -> String {
    let feet = meters * FEET_PER_METER;
    let miles = meters / METERS_PER_MILE;
    if feet < 1000.0 {
        let hundreds = ((feet / 100.0).round() as u32).max(1);
        format!("{} feet", hundreds * 100)
    } else if miles < 0.375 {
        "a quarter mile".into()
    } else if miles < 0.625 {
        "half a mile".into()
    } else if miles < 0.875 {
        "three quarters of a mile".into()
    } else if miles < 1.25 {
        "a mile".into()
    } else if miles < 1.75 {
        "a mile and a half".into()
    } else {
        format!("{} miles", miles.round() as u32)
    }
}

fn distance_m(a: Point, b: Point) -> f64 {
    let (lat_a, lat_b) = (a.lat.to_radians(), b.lat.to_radians());
    let d_lat = lat_b - lat_a;
    let d_lon = (b.lon - a.lon).to_radians();
    let h = (d_lat / 2.0).sin().powi(2) + lat_a.cos() * lat_b.cos() * (d_lon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * h.sqrt().asin()
}

/// Projects `point` onto the segment `a`–`b`, treating the ground as flat (fine
/// at the length of a road segment). Returns how far along the segment the
/// closest spot is, from 0 to 1, and its distance from `point` in meters.
fn project(point: Point, a: Point, b: Point) -> (f64, f64) {
    let scale_lon = a.lat.to_radians().cos();
    let flat = |q: Point| {
        (
            (q.lon - a.lon).to_radians() * scale_lon * EARTH_RADIUS_M,
            (q.lat - a.lat).to_radians() * EARTH_RADIUS_M,
        )
    };
    let (bx, by) = flat(b);
    let (px, py) = flat(point);
    let length_sq = bx * bx + by * by;
    let fraction = if length_sq > 0.0 {
        ((px * bx + py * by) / length_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (fraction, (px - fraction * bx).hypot(py - fraction * by))
}

/// Decodes Valhalla's encoded polyline, which uses six decimal places.
fn decode_polyline(encoded: &str) -> Vec<Point> {
    let mut points = Vec::new();
    let mut bytes = encoded.bytes();
    let (mut lat, mut lon) = (0i64, 0i64);
    while let Some(d_lat) = next_delta(&mut bytes) {
        let Some(d_lon) = next_delta(&mut bytes) else { break };
        lat += d_lat;
        lon += d_lon;
        points.push(Point {
            lat: lat as f64 / 1e6,
            lon: lon as f64 / 1e6,
        });
    }
    points
}

fn next_delta(bytes: &mut impl Iterator<Item = u8>) -> Option<i64> {
    let (mut value, mut shift) = (0i64, 0);
    loop {
        if shift > 60 {
            return None;
        }
        let chunk = bytes.next()? as i64 - 63;
        value |= (chunk & 0x1f) << shift;
        shift += 5;
        if chunk < 0x20 {
            break;
        }
    }
    Some(if value & 1 == 1 { !(value >> 1) } else { value >> 1 })
}
