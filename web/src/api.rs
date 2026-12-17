//! Requests the browser app makes: place search and routing.

use ashe::guidance::Route;
use ashe::valhalla::{self, RouteResponse, TraceAttributes};
use ashe::Point;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value;

const PHOTON: &str = "https://photon.komoot.io/api/";

#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub label: String,
    pub point: Point,
}

#[derive(Deserialize)]
struct PhotonResponse {
    features: Vec<Feature>,
}

#[derive(Deserialize)]
struct Feature {
    geometry: Geometry,
    properties: Properties,
}

#[derive(Deserialize)]
struct Geometry {
    /// Longitude first, as in GeoJSON.
    coordinates: (f64, f64),
}

#[derive(Deserialize)]
struct Properties {
    name: Option<String>,
    housenumber: Option<String>,
    street: Option<String>,
    city: Option<String>,
    state: Option<String>,
}

impl Properties {
    fn label(self) -> String {
        let address = match (self.housenumber, self.street) {
            (Some(number), Some(street)) => Some(format!("{number} {street}")),
            (None, street) => street,
            (Some(_), None) => None,
        };
        [self.name, address, self.city, self.state]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Places matching `text`, best first, preferring ones close to `near`.
pub async fn search(text: &str, near: Option<Point>) -> Result<Vec<Place>, String> {
    let mut query = vec![("q", text.to_string()), ("limit", "5".to_string())];
    if let Some(near) = near {
        query.push(("lat", near.lat.to_string()));
        query.push(("lon", near.lon.to_string()));
    }
    let response: PhotonResponse = reqwest::Client::new()
        .get(PHOTON)
        .query(&query)
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(|err| format!("Place search failed: {err}"))?
        .json()
        .await
        .map_err(|err| format!("Place search failed: {err}"))?;
    Ok(response
        .features
        .into_iter()
        .map(|feature| Place {
            point: Point {
                lat: feature.geometry.coordinates.1,
                lon: feature.geometry.coordinates.0,
            },
            label: feature.properties.label(),
        })
        .collect())
}

/// A route from `from` to `to` with its instructions already reworded.
/// `heading` is the compass direction of travel at `from`, when known.
pub async fn route(from: Point, heading: Option<f64>, to: Point) -> Result<Route, String> {
    let response: RouteResponse = post("route", valhalla::route_request(from, heading, to)).await?;
    let leg = response.trip.legs.first().ok_or("No route found.")?;
    let trace: TraceAttributes = post("trace_attributes", valhalla::trace_request(&leg.shape)).await?;
    Route::new(leg, trace.edges_for(leg)).ok_or_else(|| "No route found.".to_string())
}

async fn post<T: DeserializeOwned>(endpoint: &str, body: Value) -> Result<T, String> {
    let failed = |err: reqwest::Error| format!("Couldn't get a route: {err}");
    reqwest::Client::new()
        .post(format!("{}/{endpoint}", valhalla::SERVER))
        .json(&body)
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(failed)?
        .json()
        .await
        .map_err(failed)
}
