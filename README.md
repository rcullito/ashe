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

Right now this is a command-line program that prints the instructions for a
route. There is no live location, UI or rerouting yet.

## Running it

You need a [Rust toolchain](https://rustup.rs) and an internet connection.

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

## Limits

- Only U-turns are reworded.
- It depends on OpenStreetMap drawing a divided road as two one-way roads.
  Where a divided road is mapped as a single line, ashe cannot know about the
  median.
- It describes the manoeuvre; it does not know whether the turn is legal or safe.
- Requests go to the public demo server at `valhalla1.openstreetmap.de`, which
  is for light testing only.

Map data © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors.
