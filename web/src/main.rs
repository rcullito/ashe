mod api;

use api::Place;
use ashe::guidance::{Route, OFF_ROUTE_M};
use ashe::Point;
use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;
use serde::Deserialize;

const CSS: &str = include_str!("style.css");

/// Streams the browser's position to Rust for as long as the page is open.
const WATCH_LOCATION: &str = r#"
    if (!navigator.geolocation) {
        dioxus.send({ error: "This browser can't share its location." });
    } else {
        navigator.geolocation.watchPosition(
            (p) => dioxus.send({
                lat: p.coords.latitude,
                lon: p.coords.longitude,
                heading: p.coords.heading,
                speed: p.coords.speed,
                accuracy: p.coords.accuracy,
            }),
            (e) => dioxus.send({ error: e.message }),
            { enableHighAccuracy: true, maximumAge: 1000 },
        );
    }
    await new Promise(() => {});
"#;

/// Stops the screen from locking, which would also stop location updates. The
/// browser drops the lock whenever the page is hidden, so it is taken again
/// each time the page comes back.
const KEEP_AWAKE: &str = r#"
    const keepAwake = async () => {
        try {
            await navigator.wakeLock?.request("screen");
        } catch (_) {}
    };
    document.addEventListener("visibilitychange", () => {
        if (document.visibilityState === "visible") keepAwake();
    });
    keepAwake();
"#;

const METERS_PER_MILE: f64 = 1609.344;
/// A simulated drive covers `SIM_STEP_M` every `SIM_TICK_MS`: about 110 mph.
const SIM_TICK_MS: u32 = 400;
const SIM_STEP_M: f64 = 20.0;
/// How long to wait after a failed reroute before trying again.
const REROUTE_RETRY_MS: u32 = 10_000;
/// Below this speed the browser's reported heading is not trustworthy.
const MOVING_MPS: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
struct Fix {
    lat: f64,
    lon: f64,
    heading: Option<f64>,
    speed: Option<f64>,
    accuracy: f64,
}

impl Fix {
    fn point(&self) -> Point {
        Point { lat: self.lat, lon: self.lon }
    }

    /// Compass direction of travel, when moving fast enough to have one.
    fn course(&self) -> Option<f64> {
        match (self.heading, self.speed) {
            (Some(heading), Some(speed)) if speed >= MOVING_MPS => Some(heading),
            _ => None,
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum LocationMessage {
    Fix(Fix),
    Error { error: String },
}

struct Trip {
    route: Route,
    destination: Place,
    simulated: bool,
}

#[derive(Clone, Copy)]
struct Nav {
    fix: Signal<Option<Fix>>,
    location_error: Signal<Option<String>>,
    destination_text: Signal<String>,
    start_text: Signal<String>,
    simulate: Signal<bool>,
    results: Signal<Vec<Place>>,
    trip: Signal<Option<Trip>>,
    /// Meters travelled along the current route.
    along: Signal<f64>,
    status: Signal<Option<String>>,
    busy: Signal<bool>,
    rerouting: Signal<bool>,
    /// Bumped whenever a trip starts or ends, so stale tasks can tell and stop.
    session: Signal<u32>,
}

fn use_nav() -> Nav {
    Nav {
        fix: use_signal(|| None),
        location_error: use_signal(|| None),
        destination_text: use_signal(String::new),
        start_text: use_signal(String::new),
        simulate: use_signal(|| false),
        results: use_signal(Vec::new),
        trip: use_signal(|| None),
        along: use_signal(|| 0.0),
        status: use_signal(|| None),
        busy: use_signal(|| false),
        rerouting: use_signal(|| false),
        session: use_signal(|| 0),
    }
}

impl Nav {
    async fn watch_location(mut self) {
        let mut watch = document::eval(WATCH_LOCATION);
        while let Ok(message) = watch.recv::<LocationMessage>().await {
            match message {
                LocationMessage::Fix(fix) => {
                    self.location_error.set(None);
                    self.fix.set(Some(fix));
                }
                LocationMessage::Error { error } => self.location_error.set(Some(error)),
            }
        }
    }

    fn search(mut self) {
        let text = self.destination_text.peek().trim().to_string();
        if text.is_empty() || *self.busy.peek() {
            return;
        }
        spawn(async move {
            self.busy.set(true);
            self.status.set(None);
            self.results.set(Vec::new());
            let near = (*self.fix.peek()).map(|fix| fix.point());
            match api::search(&text, near).await {
                Ok(places) if places.is_empty() => self.status.set(Some("No places found.".into())),
                Ok(places) => self.results.set(places),
                Err(err) => self.status.set(Some(err)),
            }
            self.busy.set(false);
        });
    }

    fn start_trip(mut self, destination: Place) {
        if *self.busy.peek() {
            return;
        }
        spawn(async move {
            self.busy.set(true);
            self.status.set(None);
            let simulated = *self.simulate.peek();
            let planned = async {
                let (from, heading) = self.origin(simulated).await?;
                api::route(from, heading, destination.point).await
            };
            let id = match planned.await {
                Ok(route) => {
                    let id = *self.session.peek() + 1;
                    self.session.set(id);
                    self.along.set(0.0);
                    self.results.set(Vec::new());
                    self.trip.set(Some(Trip { route, destination, simulated }));
                    Some(id)
                }
                Err(err) => {
                    self.status.set(Some(err));
                    None
                }
            };
            self.busy.set(false);
            if let (Some(id), true) = (id, simulated) {
                self.simulate_drive(id).await;
            }
        });
    }

    /// Where the trip starts: the typed start address on a simulated drive
    /// that has one, otherwise the browser's location.
    async fn origin(self, simulated: bool) -> Result<(Point, Option<f64>), String> {
        let start = self.start_text.peek().trim().to_string();
        if simulated && !start.is_empty() {
            let place = api::search(&start, None)
                .await?
                .into_iter()
                .next()
                .ok_or_else(|| format!("Couldn't find \"{start}\"."))?;
            return Ok((place.point, None));
        }
        let fix = (*self.fix.peek()).ok_or_else(|| match &*self.location_error.peek() {
            Some(error) => format!("Can't get your location: {error}"),
            None => "Still waiting for your location.".to_string(),
        })?;
        Ok((fix.point(), fix.course()))
    }

    /// Feeds positions along the route through the same path real ones take.
    async fn simulate_drive(mut self, id: u32) {
        let mut travelled = 0.0;
        loop {
            TimeoutFuture::new(SIM_TICK_MS).await;
            if *self.session.peek() != id {
                break;
            }
            let trip = self.trip.peek();
            let Some(route) = trip.as_ref().map(|trip| &trip.route) else {
                break;
            };
            travelled += SIM_STEP_M;
            let last = *self.along.peek();
            self.along.set(route.locate(route.point_at(travelled), Some(last)).along_m);
            if travelled >= route.length_m() {
                break;
            }
        }
    }

    /// Moves the trip to a real position, rerouting when it has left the route.
    fn follow(mut self, fix: Fix) {
        let destination = {
            let trip = self.trip.peek();
            let Some(trip) = trip.as_ref().filter(|trip| !trip.simulated) else {
                return;
            };
            let last = *self.along.peek();
            let located = trip.route.locate(fix.point(), Some(last));
            if located.off_m <= OFF_ROUTE_M.max(1.5 * fix.accuracy) {
                self.along.set(located.along_m);
                return;
            }
            trip.destination.point
        };
        if *self.rerouting.peek() {
            return;
        }
        self.rerouting.set(true);
        let id = *self.session.peek();
        spawn(async move {
            match api::route(fix.point(), fix.course(), destination).await {
                Ok(route) if *self.session.peek() == id => {
                    if let Some(trip) = self.trip.write().as_mut() {
                        trip.route = route;
                    }
                    self.along.set(0.0);
                    self.status.set(None);
                }
                Ok(_) => {}
                Err(err) => {
                    self.status.set(Some(err));
                    TimeoutFuture::new(REROUTE_RETRY_MS).await;
                }
            }
            self.rerouting.set(false);
        });
    }

    fn end_trip(mut self) {
        let id = *self.session.peek() + 1;
        self.session.set(id);
        self.trip.set(None);
        self.status.set(None);
    }
}

fn main() {
    dioxus::launch(App);
}

/// Its own component so it renders once; `document::Style` warns when re-rendered.
#[component]
fn Head() -> Element {
    rsx! {
        document::Title { "ashe" }
        document::Style { {CSS} }
        // What lets a phone add the page to its home screen as a full-screen
        // app. The files are in `public/`; the paths are relative so they work
        // under any base path.
        document::Link { rel: "manifest", href: "manifest.json" }
        document::Link { rel: "icon", href: "icon-192.png" }
        document::Link { rel: "apple-touch-icon", href: "apple-touch-icon.png" }
        document::Meta { name: "mobile-web-app-capable", content: "yes" }
        document::Meta { name: "apple-mobile-web-app-capable", content: "yes" }
        document::Meta { name: "apple-mobile-web-app-title", content: "ashe" }
    }
}

#[component]
fn App() -> Element {
    let mut nav = use_nav();
    use_future(move || nav.watch_location());
    use_effect(|| {
        document::eval(KEEP_AWAKE);
    });
    use_effect(move || {
        if let Some(fix) = (nav.fix)() {
            nav.follow(fix);
        }
    });

    let driving = nav.trip.read().as_ref().map(|trip| {
        let along = (nav.along)();
        let miles_left = (trip.route.length_m() - along).max(0.0) / METERS_PER_MILE;
        (
            trip.route.say(along),
            format!("{miles_left:.1} mi to {}", trip.destination.label),
            trip.simulated,
        )
    });
    let status = (nav.status)();
    let busy = (nav.busy)();

    rsx! {
        Head {}
        if let Some((instruction, remaining, simulated)) = driving {
            main { class: "driving",
                p { class: "instruction", "{instruction}" }
                p { class: "detail",
                    "{remaining}"
                    if simulated {
                        " · simulated drive"
                    }
                }
                if let Some(status) = status {
                    p { class: "status", "{status}" }
                }
                button { class: "end", onclick: move |_| nav.end_trip(), "End" }
            }
        } else {
            main {
                h1 { "Where to?" }
                form {
                    onsubmit: move |event| {
                        event.prevent_default();
                        nav.search();
                    },
                    input {
                        r#type: "text",
                        placeholder: "Destination",
                        value: "{nav.destination_text}",
                        oninput: move |event| nav.destination_text.set(event.value()),
                    }
                    label { class: "check",
                        input {
                            r#type: "checkbox",
                            checked: (nav.simulate)(),
                            onchange: move |event| nav.simulate.set(event.checked()),
                        }
                        "Simulate the drive"
                    }
                    if (nav.simulate)() {
                        input {
                            r#type: "text",
                            placeholder: "Start address (blank uses your location)",
                            value: "{nav.start_text}",
                            oninput: move |event| nav.start_text.set(event.value()),
                        }
                    }
                    button { class: "primary", r#type: "submit", disabled: busy, "Search" }
                }
                if busy {
                    p { class: "status", "Working…" }
                }
                if let Some(status) = status {
                    p { class: "status", "{status}" }
                }
                for place in (nav.results)() {
                    button {
                        disabled: busy,
                        onclick: move |_| nav.start_trip(place.clone()),
                        "{place.label}"
                    }
                }
            }
        }
    }
}
