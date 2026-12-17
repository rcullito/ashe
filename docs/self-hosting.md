# Running your own Valhalla and Photon

> This is a plan, not a tested procedure. None of the commands below have been
> run for this project, and the deployed app still uses the public demo servers.

The app calls two services: Valhalla for routes and road segments, and Photon
for place search. Today both are public servers run by other people. If you
host both yourself, the phone talks only to your servers, and nobody else sees
your users' locations or destinations. The one outside dependency left is the
map data, which you download as a file every so often instead of calling per
request.

ashe's own code does not move. It still runs in the browser; only the two
addresses it calls change.

## The pieces

| Piece | What it does | Where it comes from |
|---|---|---|
| Map data | The raw roads, one `.osm.pbf` file per region | [Geofabrik](https://download.geofabrik.de/north-america/us.html) publishes free OpenStreetMap extracts per US state |
| Valhalla | Routes, and the road-segment data ashe reads to reword U-turns | Open source, runs as a Docker container |
| Photon | Address and place search | Open source, a Java program with its own search index |
| Reverse proxy | HTTPS in front of both | Any web server that can proxy requests, plus a domain name |

## Valhalla

The official `valhalla-scripted` image builds the routing graph from whatever
extract it finds in a mounted folder, then starts the service.

1. Download the extract for your region.

   ```
   mkdir -p valhalla/custom_files
   curl -L -o valhalla/custom_files/texas-latest.osm.pbf \
     https://download.geofabrik.de/north-america/us/texas-latest.osm.pbf
   ```

2. Start the container. On first start it converts the extract into Valhalla's
   tiles. For one state, expect minutes to tens of minutes and a few GB of
   memory.

   ```
   docker run -dt --name valhalla -p 8002:8002 \
     -v $PWD/valhalla/custom_files:/custom_files \
     ghcr.io/valhalla/valhalla-scripted:latest

   docker logs -f valhalla   # watch the tile build finish
   ```

3. Ask it for the Preston Road route, the one ashe's tests are built on. The
   second maneuver should read "Make a left U-turn to stay on Preston Road/TX
   289."

   ```
   curl http://localhost:8002/route --json '{
     "locations": [
       {"lat": 33.0300, "lon": -96.7948, "heading": 0, "heading_tolerance": 45},
       {"lat": 33.0250, "lon": -96.7953}
     ],
     "costing": "auto", "units": "miles"
   }'
   ```

To check: the image's options (environment variables for skipping rebuilds,
elevation and so on) are listed in the README of the
[docker folder in the Valhalla repository](https://github.com/valhalla/valhalla/tree/master/docker).

## Photon

Photon needs a prebuilt search index, which is the large part.

1. Get a search index. GraphHopper hosts indexes built by the Photon
   maintainers at <https://download1.graphhopper.com/public/>, updated weekly.
   The whole planet was about 75 GB compressed in late 2024. Per-country
   extracts are much smaller.

2. Run Photon against it. Download the latest jar from the
   [Photon releases page](https://github.com/komoot/photon/releases), unpack
   the index next to it, and start it with cross-origin requests allowed so a
   browser page can call it. It listens on port 2322.

   ```
   java -jar photon-*.jar -cors-any
   ```

3. Search for something.

   ```
   curl 'http://localhost:2322/api/?q=Legacy+West+Plano&limit=3'
   ```

To check: indexes appear to be published per country, not per US state.
Building a state-sized one means running a separate import (Nominatim) first,
which is the heaviest job in this whole setup. Confirm the exact flag names in
the [Photon README](https://github.com/komoot/photon).

## Pointing ashe at it

1. Put HTTPS in front. ashe is served over HTTPS, and browsers block an HTTPS
   page from calling a plain `http://` backend. A reverse proxy with a domain
   name handles the certificate. Whichever proxy you use, it needs to:

   - Serve `https://api.example.com` with a valid certificate.
   - Forward `/valhalla/*` to `localhost:8002` and `/photon/*` to
     `localhost:2322`, dropping the prefix.
   - Add `Access-Control-Allow-Origin: https://<user>.github.io` to every
     response, so only your site may call the servers.
   - Answer the `OPTIONS` "preflight" request browsers send before a JSON POST
     with status 204, allowing the methods `GET, POST, OPTIONS` and the header
     `Content-Type`.

2. Change two constants.

   ```rust
   // src/valhalla.rs
   pub const SERVER: &str = "https://api.example.com/valhalla";

   // web/src/api.rs
   const PHOTON: &str = "https://api.example.com/photon/api/";
   ```

3. Push. The GitHub Pages workflow rebuilds and publishes the app with the new
   addresses.

## Upkeep

- The map goes stale. Re-download the extract and rebuild the tiles
  periodically. Monthly is plenty for a hobby project.
- Coverage ends at the region's edge. A trip that leaves the area you loaded
  fails to route.
- Uptime is yours. If the machine or its connection goes down, navigation stops
  for everyone using it.

## Where to start

Run Valhalla alone on your laptop for one state, point a local build of ashe at
`http://localhost:8002`, and keep the public Photon for search until that
works. A page on `localhost` may call a plain-HTTP backend on `localhost`, so
the first round needs no domain, proxy or certificate.
