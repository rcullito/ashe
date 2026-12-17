//! Rewrites maneuvers whose stock instruction hides what the driver has to do.
//!
//! Valhalla folds "left onto the crossover, left onto the opposite carriageway"
//! into a single U-turn maneuver. The edges underneath still show the two
//! turns, so we read them back out.

use crate::valhalla::{Edge, Maneuver, UTURN_LEFT};

/// How far an edge's heading may be from the exact reverse of the inbound
/// heading and still count as "now travelling back the way we came".
const REVERSED_TOLERANCE_DEG: f64 = 45.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Uturn {
    /// Divided road: the driver crosses the median, then joins the opposite carriageway.
    AcrossMedian {
        /// Cross street the crossover belongs to, when it has a name of its own.
        crossover: Option<String>,
        onto: Option<String>,
        onto_heading: f64,
    },
    /// Undivided two-way road: the driver turns around on the road itself.
    InPlace { road: Option<String> },
}

/// Works out what a U-turn maneuver physically is. `None` when the maneuver is
/// not a U-turn or the edges don't fit a shape we recognise.
pub fn classify_uturn(maneuver: &Maneuver, edges: &[Edge]) -> Option<Uturn> {
    if !maneuver.is_uturn() {
        return None;
    }
    let inbound_idx = edges
        .iter()
        .rposition(|e| e.end_shape_index <= maneuver.begin_shape_index)?;
    let inbound = &edges[inbound_idx];
    let reversed = (inbound.end_heading + 180.0) % 360.0;

    let mut crossover = Vec::new();
    let mut outbound = None;
    for edge in &edges[inbound_idx + 1..] {
        if edge.begin_shape_index >= maneuver.end_shape_index {
            break;
        }
        if angle_between(edge.begin_heading, reversed) <= REVERSED_TOLERANCE_DEG {
            outbound = Some(edge);
            break;
        }
        crossover.push(edge);
    }
    let outbound = outbound?;

    if crossover.is_empty() {
        return (!inbound.is_one_way()).then(|| Uturn::InPlace {
            road: inbound.names.first().cloned(),
        });
    }
    if !(inbound.is_one_way() && outbound.is_one_way()) {
        return None;
    }
    let crossover_name = crossover
        .iter()
        .flat_map(|e| &e.names)
        .find(|name| !inbound.names.contains(name) && !outbound.names.contains(name))
        .cloned();
    Some(Uturn::AcrossMedian {
        crossover: crossover_name,
        onto: outbound
            .names
            .first()
            .or(maneuver.street_names.first())
            .cloned(),
        onto_heading: outbound.begin_heading,
    })
}

/// The instruction to show for `maneuver`: ours when we can say something more
/// precise than Valhalla, otherwise Valhalla's unchanged.
pub fn instruction(maneuver: &Maneuver, edges: &[Edge]) -> String {
    let side = if maneuver.kind == UTURN_LEFT { "left" } else { "right" };
    match classify_uturn(maneuver, edges) {
        Some(Uturn::AcrossMedian { crossover, onto, onto_heading }) => {
            let first = match crossover {
                Some(street) => format!("Turn {side} at {street} and cross the median"),
                None => format!("Turn {side} through the gap in the median"),
            };
            let onto = onto.map(|road| format!(" onto {road}")).unwrap_or_default();
            format!(
                "{first}, then turn {side} again{onto} heading {}.",
                compass(onto_heading)
            )
        }
        Some(Uturn::InPlace { road }) => {
            let on = road.map(|road| format!(" on {road}")).unwrap_or_default();
            format!("Make a U-turn{on}. There is no median here, so you turn around on the road itself.")
        }
        None => maneuver.instruction.clone(),
    }
}

fn angle_between(a: f64, b: f64) -> f64 {
    let diff = (a - b).abs() % 360.0;
    diff.min(360.0 - diff)
}

fn compass(heading: f64) -> &'static str {
    const POINTS: [&str; 8] = [
        "north", "northeast", "east", "southeast", "south", "southwest", "west", "northwest",
    ];
    POINTS[((heading.rem_euclid(360.0) + 22.5) / 45.0) as usize % 8]
}
