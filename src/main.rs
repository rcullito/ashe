use std::process::ExitCode;

use ashe::rewrite;
use ashe::valhalla::{self, RouteResponse, TraceAttributes};
use ashe::Point;
use serde::de::DeserializeOwned;
use serde_json::Value;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const USAGE: &str = "usage: ashe <from lat,lon> <to lat,lon> [--heading <degrees>]";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut points = Vec::new();
    let mut heading = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--heading" {
            heading = Some(iter.next().ok_or(USAGE)?.parse::<f64>()?);
        } else {
            points.push(parse_point(arg)?);
        }
    }
    let [from, to] = points[..] else {
        return Err(USAGE.into());
    };

    let agent = agent();
    let route: RouteResponse = post(&agent, "route", valhalla::route_request(from, heading, to))?;

    for leg in &route.trip.legs {
        let trace: TraceAttributes =
            post(&agent, "trace_attributes", valhalla::trace_request(&leg.shape))?;
        let edges = trace.edges_for(leg);

        for (n, maneuver) in leg.maneuvers.iter().enumerate() {
            let ours = rewrite::instruction(maneuver, edges);
            if ours == maneuver.instruction {
                println!("{}. {} ({:.2} mi)", n + 1, ours, maneuver.length);
            } else {
                println!("{}. Valhalla: {}", n + 1, maneuver.instruction);
                println!("   Ashe:     {} ({:.2} mi)", ours, maneuver.length);
            }
        }
    }
    Ok(())
}

fn parse_point(arg: &str) -> Result<Point, Box<dyn std::error::Error>> {
    let (lat, lon) = arg.split_once(',').ok_or(USAGE)?;
    Ok(Point {
        lat: lat.trim().parse()?,
        lon: lon.trim().parse()?,
    })
}

fn agent() -> ureq::Agent {
    // The OS trust store, so this works behind proxies that install their own CA.
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder().tls_config(tls).build().into()
}

fn post<T: DeserializeOwned>(agent: &ureq::Agent, endpoint: &str, body: Value) -> Result<T, ureq::Error> {
    agent
        .post(&format!("{}/{endpoint}", valhalla::SERVER))
        .send_json(&body)?
        .body_mut()
        .read_json()
}
