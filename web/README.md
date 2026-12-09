# finchart web showcase (WASM terminal)

An interactive "terminal on a page": the finchart engine compiled to WebAssembly,
replaying a recorded market feed through the live candle / order-flow / depth /
heatmap pipeline and painting ANSI frames into an [xterm.js] terminal. Same
zero-dependency Rust core as the terminal binaries — just a different front-end.

## Layout

```
web/
  index.html        # the page: terminal window + controls
  main.js           # loads the WASM, streams a scenario file, animation + input loop
  build.sh          # wasm-pack build → web/pkg/
  scenarios/*.txt   # recorded MarketEvent files (static assets, deterministic)
  pkg/              # generated WASM bundle (gitignored; run build.sh)
```

The chart itself lives in the `finchart-web` crate (`../finchart-web`), a thin
`wasm-bindgen` wrapper over `market-core` + `render-core` + `backend-terminal`.

## Build & run

One-time:

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-pack
```

Then:

```bash
./build.sh                                   # → web/pkg/
python3 -m http.server --directory .         # serve (WASM won't load from file://)
# open http://localhost:8000
```

Controls: scenario switcher, play/pause, speed, heatmap on/off. Pan `← →`, zoom
`+ −` / mouse wheel, `f` to follow the live edge, `m` to toggle the heatmap.

The page is meant to look like the README recordings (`docs/media/*.tape`), and
the title bar shows the `finchart replay` command each view matches:

- **Playback runs on the recording's own timestamps**, like `finchart replay`.
  Speed is recorded seconds per second (0.25× to 64×), so the pace is the same on
  any display.
- **Each scenario plays one stretch of its recording.** It opens at `start` with
  everything before it already on screen (`--start`), plays to `end`, holds the
  last frame for three seconds and loops.
- **Every candle gets its own bar.** The window is sized to the terminal's
  width, `(cols − 26) / 3` candles, as in `finchart replay`.
- **The colors are the GitHub Dark theme** the recordings were made in.

## Scenarios

The page plays three of the files here:

| File | Source | Plays | What to watch |
|---|---|---|---|
| `large_buy_sweep.txt` | matching-engine recording, 3 min | 0:50–1:45 at 4×, heatmap on | a 10,000-share buy at 1:10; the book refills, the price does not return |
| `liquidity_crisis.txt` | matching-engine recording, 3 min | 2:05–end at 4×, heatmap on | resting depth withdraws, then buying runs through the gap and the ask side empties |
| `synthetic.txt` | `finchart record --trades 2400 --drift 0` | 36:00–end at 32×, heatmap off | the seeded feed `finchart live` uses, as 80 one-minute candles without its trend |

Two more stay in the repository for the golden tests and the README's examples,
but not on the page: `normal_market.txt`, a quiet engine session for comparison,
and `baseline.txt`, the 400-trade default of `finchart record`.

The engine sessions were recorded from a separate C++ price-time-priority
matching engine with simulated participants (symbol `AAPL`, 1 s candles, 0.01
tick) through `examples-matching-engine --record`. They are ordinary
`MarketEvent` files, so they replay identically on every visit.

To add your own session, run the engine with the client mix you want and capture
it with the helper (needs a reachable engine):

```bash
./web/record-client.sh my-session AAPL          # → web/scenarios/my-session.txt
```

Press `q` in the chart to stop; the file flushes on quit. Then add an entry to the
`SCENARIOS` array in `main.js` (entries whose file is missing are skipped). The
recorded prices/sizes are replay-parameter agnostic; an entry's `interval` /
`tick` set how the browser buckets candles, and `start` / `end` / `speed` /
`heatmap` how it plays. The
`finchart scenario` structures (walls/sweeps) are snapshot-only — their
candle line is decorative, not trade-driven — so they are not browser scenarios.

The synthetic files come from the seeded feed, so these reproduce them byte for
byte:

```bash
cargo run --release -p finchart -- record web/scenarios/synthetic.txt --trades 2400 --drift 0
cargo run --release -p finchart -- record web/scenarios/baseline.txt
```

## Embedding on a site

`web/` is self-contained static files (WASM + JS + CDN xterm.js). Host it on
GitHub Pages / Vercel / Netlify, or drop it into an existing site as a subdirectory
or an `<iframe>`. No backend — the demo replays recorded files entirely in-browser.

[xterm.js]: https://xtermjs.org/
