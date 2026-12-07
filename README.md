# digiplot

A figure digitiser: load a figure image (a plot from a paper), calibrate its axes, pick the
points of each curve, and export them as data.

It works on its own. It is also meant to become the digitisation tool of
[LiterArthur](../../AICODE/LiterArthur), the research knowledge base, whose `literarthur digitise`
command imports digitised curves as records. What LiterArthur expects is in
[docs/literarthur-interface.md](docs/literarthur-interface.md).

Status: skeleton only. The design is still to be settled (`/gps start`).

## Build

```
cargo build
cargo test
cargo run -p digiplot
```

## Layout

- `crates/digiplot-core`: the digitisation model (calibration, datasets, export), no UI.
- `crates/digiplot`: the standalone application.
