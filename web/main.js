// finchart web player: loads the WASM chart, streams a recorded MarketEvent file
// through it, and paints ANSI frames into an xterm.js terminal.
//
// The WASM module (WasmChart) does all the charting; this file only owns the
// transport (fetch a scenario file) and the animation/interaction loop.

// Every asset carries this page's version. The Pages build loads this file as
// `main.js?v=<commit>`, and GitHub Pages lets browsers keep each file for 10
// minutes, so without it a returning visitor could mix files from two deploys
// (new script, old wasm) and get a broken page. Locally the query is empty.
const VERSION = new URL(import.meta.url).search;
const asset = (path) => new URL(path + VERSION, import.meta.url).href;

const wasm = await import(asset('./pkg/finchart_web.js'));
const { WasmChart } = wasm;

// Each scenario is a recorded MarketEvent file, the ChartState params it was
// recorded with (interval/tick must match for candles to bucket correctly), and
// how it plays: from `start` to `end` (seconds into the recording; the chart
// opens with everything before `start` already on screen, like
// `finchart replay --start`), at `speed` recorded seconds per second, with the
// heatmap on or off to begin with. `cmd` is the terminal command that shows the
// same thing, for the title bar.
//
// To add a matching-engine session, record it (see web/record-client.sh) and add
// an entry here. Entries whose file is missing are skipped automatically.
const SCENARIOS = [
  // The page opens on the first one.
  { id: 'large-buy-sweep', label: 'Large buy sweep (engine)', file: 'scenarios/large_buy_sweep.txt',
    desc: 'A 10,000-share buy sweeps a deep book',
    cmd: 'finchart replay large_buy_sweep.txt --start 0:50',
    interval: 1, tick: 0.01, heatmapCap: 160, tradeCap: 64,
    start: 50, end: 105, speed: 4, heatmap: true },
  { id: 'liquidity-crisis', label: 'Liquidity crisis (engine)', file: 'scenarios/liquidity_crisis.txt',
    desc: 'Liquidity withdraws, then buying runs through the gap',
    cmd: 'finchart replay liquidity_crisis.txt --start 2:05',
    interval: 1, tick: 0.01, heatmapCap: 160, tradeCap: 64,
    start: 125, speed: 4, heatmap: true },
  // `finchart record synthetic.txt --trades 2400 --drift 0`: 80 one-minute candles
  // of the seeded feed `finchart live` uses, without its upward trend.
  { id: 'synthetic', label: 'Synthetic market', file: 'scenarios/synthetic.txt',
    desc: 'The seeded synthetic feed: one-minute candles, order flow and depth',
    cmd: 'finchart replay synthetic.txt --start 36:00',
    interval: 60, tick: 0.05, heatmapCap: 160, tradeCap: 64,
    start: 36 * 60, speed: 32, heatmap: false },
];

// The speeds the slider steps through: the same as `finchart replay`'s.
const SPEEDS = [0.25, 0.5, 1, 2, 4, 8, 16, 32, 64];
// How long the last frame stays up before the recording loops.
const LOOP_HOLD_MS = 3000;
// The most recorded time one animation frame may cover, so a tab that was in the
// background resumes where it was instead of jumping ahead.
const MAX_FRAME_SECS = 0.25;
const PAN_STEP = 4;
const ZOOM_IN = 0.8;
const ZOOM_OUT = 1.25;

const els = {
  term: document.getElementById('term'),
  scenario: document.getElementById('scenario'),
  playpause: document.getElementById('playpause'),
  speed: document.getElementById('speed'),
  speedLabel: document.getElementById('speedLabel'),
  progress: document.getElementById('progress'),
  zoomin: document.getElementById('zoomin'),
  zoomout: document.getElementById('zoomout'),
  panl: document.getElementById('panl'),
  panr: document.getElementById('panr'),
  follow: document.getElementById('follow'),
  heatmap: document.getElementById('heatmap'),
  desc: document.getElementById('desc'),
  cmd: document.getElementById('cmd'),
};

// --- terminal ---------------------------------------------------------------
const term = new Terminal({
  fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Consolas, monospace',
  fontSize: 13,
  // GitHub Dark, the theme the README recordings were made in (docs/media/*.tape),
  // so the page's colors match theirs.
  theme: {
    background: '#101216', foreground: '#8b949e', cursor: '#101216',
    black: '#000000', red: '#f78166', green: '#56d364', yellow: '#e3b341',
    blue: '#6ca4f8', magenta: '#db61a2', cyan: '#2b7489', white: '#ffffff',
    brightBlack: '#4d4d4d', brightRed: '#f78166', brightGreen: '#56d364',
    brightYellow: '#e3b341', brightBlue: '#6ca4f8', brightMagenta: '#db61a2',
    brightCyan: '#2b7489', brightWhite: '#ffffff',
  },
  // render_chart joins rows with '\n'; xterm needs CRLF to return to column 0,
  // else every row cascades off the right edge (blank screen). convertEol maps
  // '\n' -> '\r\n' on write.
  convertEol: true,
  cursorBlink: false,
  disableStdin: true,
});
const fit = new FitAddon.FitAddon();
term.loadAddon(fit);
term.open(els.term);
// Fit after layout settles so cols/rows aren't computed against a zero-size box.
requestAnimationFrame(() => fit.fit());

// --- player state -----------------------------------------------------------
let chart = null;      // WasmChart, holding the loaded recording and its clock
let current = null;    // the scenario playing
let playing = true;
let lastFrame = null;  // timestamp of the previous animation frame
let endedAt = null;    // when playback reached the end, for the loop hold
let following = true;
let available = SCENARIOS;   // narrowed to scenarios with a present file at boot

function newChart(sc) {
  // interval_secs is an i64 on the Rust side, which wasm-bindgen maps to BigInt.
  // window 0: `fit_width` sizes it to the terminal before every frame.
  return new WasmChart(BigInt(sc.interval), sc.tick, sc.heatmapCap, sc.tradeCap, 0, sc.id.toUpperCase());
}

function clock(secs) {
  const s = Math.floor(secs);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

function paint() {
  const { cols, rows } = term;
  // One candle per bar, as `finchart replay` does: a wider window would make the
  // renderer merge candles into fewer bars.
  chart.fit_width(cols);
  const frame = chart.render(cols, rows);
  // Home + clear-below, then the fresh frame (full repaint each tick).
  term.write('\x1b[H\x1b[2J' + frame);
  els.progress.textContent = `${clock(chart.position())} / ${clock(chart.duration())}`;
}

function setSpeed(index) {
  const i = Math.max(0, Math.min(SPEEDS.length - 1, index));
  els.speed.value = String(i);
  els.speedLabel.textContent = `${SPEEDS[i]}×`;
  if (chart) chart.set_speed(SPEEDS[i]);
}

function setHeatmap(on) {
  if (chart) chart.set_heatmap(on);
  els.heatmap.classList.toggle('active', on);
  if (chart) paint();
}

// Where the loop restarts, and whether it has reached its end.
function rewind() {
  chart.seek(current.start ?? 0);
  setFollow(true);
  endedAt = null;
}
function atEnd() {
  return chart.finished() || chart.position() >= (current.end ?? Infinity);
}

async function loadScenario(sc) {
  current = sc;
  if (els.desc) els.desc.textContent = sc.desc || '';
  els.cmd.textContent = sc.cmd || 'finchart';
  let text;
  try {
    const res = await fetch(asset(sc.file));
    if (!res.ok) throw new Error(`${res.status}`);
    text = await res.text();
  } catch (e) {
    chart = newChart(sc);
    term.write(`\x1b[H\x1b[2J\r\n  could not load ${sc.file} (${e.message}).\r\n` +
      `  record it from the engine, e.g.:\r\n\r\n` +
      `    ./web/record-client.sh ${sc.id} <symbol>\r\n`);
    return;
  }
  chart = newChart(sc);
  chart.load(text);
  setSpeed(SPEEDS.indexOf(sc.speed ?? 4));
  rewind();
  setHeatmap(sc.heatmap ?? true);
}

// --- animation loop ---------------------------------------------------------
// Playback runs on the recording's own clock: each frame advances it by the real
// time since the last frame × speed, so the pace is the same on a 60 Hz or a
// 120 Hz display and does not depend on how many events a second holds.
function tick(now) {
  const dt = lastFrame === null ? 0 : Math.min((now - lastFrame) / 1000, MAX_FRAME_SECS);
  lastFrame = now;
  if (chart && playing) {
    if (!atEnd()) {
      chart.advance(dt);
      paint();
    } else if (endedAt === null) {
      endedAt = now;
    } else if (now - endedAt >= LOOP_HOLD_MS) {
      // Loop the demo: back to the scenario's start.
      rewind();
      paint();
    }
  }
  requestAnimationFrame(tick);
}

// --- interaction ------------------------------------------------------------
function setFollow(on) {
  following = on;
  if (on && chart) chart.follow();
  els.follow.classList.toggle('active', on);
}
function setPlaying(on) {
  playing = on;
  els.playpause.textContent = on ? '⏸ Pause' : '▶ Play';
}
function pan(delta) { if (!chart) return; chart.pan(delta); setFollow(false); paint(); }
function zoom(factor) { if (!chart) return; chart.zoom(factor); setFollow(false); paint(); }

els.playpause.onclick = () => setPlaying(!playing);
els.speed.oninput = () => setSpeed(parseInt(els.speed.value, 10));
els.zoomin.onclick = () => zoom(ZOOM_IN);
els.zoomout.onclick = () => zoom(ZOOM_OUT);
els.panl.onclick = () => pan(-PAN_STEP);
els.panr.onclick = () => pan(PAN_STEP);
els.follow.onclick = () => { setFollow(true); paint(); };
els.heatmap.onclick = () => setHeatmap(!chart.heatmap());
els.scenario.onchange = () => loadScenario(available[els.scenario.selectedIndex]);

// Keyboard (captured by the terminal element).
term.attachCustomKeyEventHandler((e) => {
  if (e.type !== 'keydown') return true;
  switch (e.key) {
    case 'ArrowLeft': pan(-PAN_STEP); return false;
    case 'ArrowRight': pan(PAN_STEP); return false;
    case '+': case '=': zoom(ZOOM_IN); return false;
    case '-': case '_': zoom(ZOOM_OUT); return false;
    case 'f': case 'F': setFollow(true); paint(); return false;
    case 'm': case 'M': setHeatmap(!chart.heatmap()); return false;
    default: return true;
  }
});
els.term.addEventListener('wheel', (e) => {
  e.preventDefault();
  zoom(e.deltaY < 0 ? ZOOM_IN : ZOOM_OUT);
}, { passive: false });

window.addEventListener('resize', () => { fit.fit(); if (chart) paint(); });

// --- boot -------------------------------------------------------------------
(async function boot() {
  await wasm.default({ module_or_path: asset('./pkg/finchart_web_bg.wasm') });
  // Keep only scenarios whose recording is actually present (HEAD 200), so
  // listed-but-not-yet-captured clients don't show up as dead options.
  const present = await Promise.all(
    SCENARIOS.map((sc) =>
      fetch(asset(sc.file), { method: 'HEAD' }).then((r) => r.ok).catch(() => false))
  );
  available = SCENARIOS.filter((_, i) => present[i]);
  if (available.length === 0) available = [SCENARIOS[0]]; // show the load error
  available.forEach((sc) => {
    const opt = document.createElement('option');
    opt.textContent = sc.label;
    els.scenario.appendChild(opt);
  });
  await loadScenario(available[0]);
  setPlaying(true);
  requestAnimationFrame(tick);
})();
