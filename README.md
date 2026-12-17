# ashe

Driving directions that say what you physically have to do.

Routing engines describe crossing a divided road and coming back the other way
as "make a U-turn", which hides the median you have to get across. ashe takes a
route from [Valhalla](https://github.com/valhalla/valhalla), looks at the road
segments underneath each U-turn, and rewords it:

```
Valhalla: Make a left U-turn to stay on Preston Road/TX 289.
Ashe:     Turn left at Highland Drive and cross the median, then turn left again onto Preston Road heading south.
```

There are two ways to use it: a browser app that shows the single current
instruction as you drive, and a command-line program that prints every
instruction for a route.

## Browser app

You need a [Rust toolchain](https://rustup.rs), the WebAssembly target and the
Dioxus CLI:

```
rustup target add wasm32-unknown-unknown
cargo install dioxus-cli --version "^0.7" --locked
```

Then, from the `web` directory:

```
dx serve --platform web --port 8080
```

Open http://localhost:8080 and allow location access. Type a destination, press
Search and pick a result. The page then shows one instruction at a time, such
as "In a quarter mile, turn left at Highland Drive and cross the median, ...".
If you leave the route it requests a new one from where you are.

To try it without driving, tick "Simulate the drive". The position then moves
along the route by itself at about 110 mph. A start address is optional; left
blank, the simulated drive starts from your location.

Browsers only share location with pages on `localhost` or HTTPS, so opening the
dev server from a phone by IP address will not get a position.

Setup notes:

- `dx` runs the compiler through its own wrapper and fails if another one, such
  as a globally configured `sccache`, is in front of it. `.cargo/config.toml`
  in this repository switches the wrapper off for this project.
- If `dx` cannot download `wasm-bindgen`, it compiles it from source on the
  first run, which takes a minute or two.
- `dx` may print "dx and dioxus versions are incompatible" when the CLI is a
  few patch versions ahead of the library. The build still works.

## Deploying

Every push to `main` runs `.github/workflows/deploy.yml`, which runs the tests,
makes a release build and publishes it to GitHub Pages at
`https://<user>.github.io/<repository>/`. The repository needs Pages enabled
with "GitHub Actions" as the source (Settings → Pages).

To make the same build locally, from the `web` directory:

```
dx bundle --release --platform web --base-path ashe --out-dir ../dist
```

The site is the contents of `dist/public`. `--base-path` must match the path the
site is served under.

## Installing on a phone

Open the deployed site, then:

- iPhone (Safari): Share → "Add to Home Screen".
- Android (Chrome): menu → "Add to Home screen" or "Install app".

The icon opens the app full-screen, without the browser's bars. The manifest
and icons that make this work are in `web/public`, and the page links to them
from the `Head` component in `web/src/main.rs`.

## Command line

From the repository root:

```
cargo run -- <from lat,lon> <to lat,lon> [--heading <degrees>]
```

- `from` and `to` are coordinates written as `lat,lon` with no space.
- `--heading` is the compass direction you are facing at the start (0 is north,
  90 is east). Without it the route may simply set off in the other direction
  and never need a U-turn.

The example above, on Preston Road in Plano, TX:

```
$ cargo run -- 33.0300,-96.7948 33.0250,-96.7953 --heading 0
1. Drive north on Preston Road/TX 289. (0.10 mi)
2. Valhalla: Make a left U-turn to stay on Preston Road/TX 289.
   Ashe:     Turn left at Highland Drive and cross the median, then turn left again onto Preston Road heading south. (0.46 mi)
3. Your destination is on the right. (0.00 mi)
```

A step is printed once when ashe has nothing to add, and as a
`Valhalla:` / `Ashe:` pair when it has reworded it.

## Tests

```
cargo test
```

The tests run offline against saved Valhalla responses in `tests/fixtures`.

## How it works

1. Request the route from Valhalla's `/route` endpoint.
2. Send the route's shape to `/trace_attributes` to get the individual road
   segments, with their headings and whether each is one-way.
3. For each U-turn, find the segment you arrive on and the first later segment
   heading back the way you came. Segments in between are the crossover.
   - One-way roads with a crossover between them: a divided road, reworded as
     two turns across the median.
   - A two-way road with no crossover: a turn in place, and the instruction
     says there is no median.
   - Anything else keeps Valhalla's wording.

The rewording is in `src/rewrite.rs`.

The browser app then picks the one instruction to show (`src/guidance.rs`):

1. Snap the current position onto the route. The stretch just ahead of the last
   known position is preferred, so that after a U-turn the position does not
   jump to the opposite carriageway.
2. Choose the wording from the distance to the next maneuver:
   - More than 1.25 miles: "Stay on Preston Road for 3 miles."
   - Closer: "In a quarter mile, turn left at ...". Distances are rounded the
     way a passenger would say them, from "100 feet" up to "a mile and a half".
   - Within 100 feet, and until just past the turn: the instruction by itself.
3. More than about 50 meters from the route, request a new route from the
   current position.

Place search uses [Photon](https://photon.komoot.io).

## Layout

- `src/`: the library (`valhalla.rs`, `rewrite.rs`, `guidance.rs`) and the
  command-line program (`main.rs`).
- `web/`: the Dioxus browser app, which uses the library. `web/public` holds
  files copied to the site root as they are.
- `tests/`: tests and the saved Valhalla responses they run against.
- `docs/`: notes that are not part of the app, such as the self-hosting plan.

## Limits

- Following a real position and rerouting have not been tried on a real drive;
  only the simulated drive has been run in a browser.
- The app asks the browser to keep the screen awake, but this has not been
  checked on a phone.
- Installing to a home screen has not been checked on a phone.
- There is no voice.
- It needs a connection: nothing works offline.
- Only U-turns are reworded.
- It depends on OpenStreetMap drawing a divided road as two one-way roads.
  Where a divided road is mapped as a single line, ashe cannot know about the
  median.
- It describes the manoeuvre; it does not know whether the turn is legal or safe.
- Requests go to the public demo server at `valhalla1.openstreetmap.de`, which
  is for light testing only. [docs/self-hosting.md](docs/self-hosting.md) is an
  untested plan for running your own.

Map data © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors.
