const $ = (id) => document.getElementById(id);
const SVG_NS = "http://www.w3.org/2000/svg";
const WINDOW_MS = 60_000;
const MAX_SAMPLES = 601; // One minute at the collector's fastest rate, plus both endpoints.
const GIB = 1024 ** 3;
const dash = "—";

const theme = $("theme");
try {
  const saved = localStorage.getItem("pumas.theme");
  if (saved === "light" || saved === "dark") theme.value = saved;
} catch {
  // The selector still works when browser storage is disabled.
}

function applyTheme() {
  if (theme.value === "system") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme.value;
}

applyTheme();
theme.addEventListener("change", () => {
  applyTheme();
  try {
    localStorage.setItem("pumas.theme", theme.value);
  } catch {
    // Keep using the selected theme in this tab.
  }
});

const cpu = [["E", "e"], ["P", "p"], ["S", "s"]];
const gpu = [["GPU", "gpu"]];
const power = [["Package", "package"], ["CPU", "p"], ["GPU", "gpu"], ["ANE", "s"]];
const plots = [
  chart("cpu-activity", cpu, "%", 100),
  chart("cpu-frequency", cpu, "GHz", 0),
  chart("gpu-activity", gpu, "%", 100),
  chart("gpu-frequency", gpu, "GHz", 0),
  chart("power", power, "W", 0),
];

const history = [];
let lastEvent = "";
let session = "";
let repaint = 0;

function svg(tag, attributes = {}) {
  const node = document.createElementNS(SVG_NS, tag);
  for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
  return node;
}

function label(x, y, text, anchor) {
  const node = svg("text", { x, y, "text-anchor": anchor });
  node.textContent = text;
  return node;
}

function chart(id, series, unit, fixedMax) {
  const width = 460;
  const height = 145;
  const left = 43;
  const right = width - 12;
  const top = 14;
  const bottom = height - 19;
  const legend = document.createElement("dl");
  legend.className = "legend";
  const graph = svg("svg", { viewBox: `0 0 ${width} ${height}`, "aria-hidden": "true" });
  const yTicks = [1, 0.5, 0].map((fraction) => {
    const y = bottom - (bottom - top) * fraction;
    graph.append(svg("line", { x1: left, x2: right, y1: y, y2: y }));
    const tick = label(left - 7, y + 4, "", "end");
    graph.append(tick);
    return [fraction, tick];
  });
  for (const [fraction, text, anchor] of [[0, "−60 s", "start"], [0.5, "−30 s", "middle"], [1, "now", "end"]]) {
    const x = left + (right - left) * fraction;
    graph.append(svg("line", { x1: x, x2: x, y1: top, y2: bottom }));
    graph.append(label(x, height - 4, text, anchor));
  }
  const tracks = series.map(([name, color]) => {
    const path = svg("path", { class: `series ${color}` });
    const dot = svg("circle", { r: 2.7, class: `series ${color}`, visibility: "hidden" });
    graph.append(path, dot);
    const item = document.createElement("div");
    const title = document.createElement("dt");
    const value = document.createElement("dd");
    title.className = color;
    title.textContent = name;
    item.append(title, value);
    legend.append(item);
    return { path, dot, item, value };
  });
  $(id).append(graph, legend);
  return { left, right, top, bottom, unit, fixedMax, yTicks, tracks };
}

function updateChart(plot, index) {
  const newest = history.at(-1);
  const end = newest?.time ?? 0;
  let peak = 0;
  for (const { values } of history) {
    for (const value of values[index]) {
      if (value !== null) peak = Math.max(peak, value);
    }
  }
  // Use 1/2/5 scales for frequency and power, and a fixed 0–100% for activity.
  const scale = 10 ** Math.floor(Math.log10(Math.max(peak, 0.2)));
  const upper = ([1, 2, 5, 10].find((factor) => peak / scale <= factor) ?? 10) * scale;
  const max = plot.fixedMax || (Number.isFinite(upper) ? upper : peak);
  const spacing = plot.unit === "%" ? "" : " ";
  for (const [fraction, tick] of plot.yTicks) {
    const value = max * fraction;
    tick.textContent = fraction === 0 ? "0" : `${Number(value.toPrecision(2))}${spacing}${plot.unit}`;
  }
  plot.tracks.forEach(({ path, dot, item, value: legend }, series) => {
    const points = [];
    let previous = null;
    for (const sample of history) {
      const value = sample.values[index][series];
      if (value === null) {
        previous = null;
        continue;
      }
      const x = plot.right - (end - sample.time) / WINDOW_MS * (plot.right - plot.left);
      const y = plot.bottom - Math.min(1, value / max) * (plot.bottom - plot.top);
      // Leave gaps when the feed skipped samples instead of inventing a line.
      const command = previous === sample.sequence - 1 ? "L" : "M";
      points.push(`${command}${x.toFixed(1)} ${y.toFixed(1)}${command === "M" ? "h0" : ""}`);
      previous = sample.sequence;
      if (sample === newest) {
        dot.setAttribute("cx", x);
        dot.setAttribute("cy", y);
      }
    }
    const value = newest?.values[index][series];
    dot.setAttribute("visibility", value == null ? "hidden" : "visible");
    path.setAttribute("d", points.join(""));
    item.hidden = history.length > 0 && points.length === 0;
    legend.textContent = value == null ? dash : `${value.toFixed(plot.unit === "%" ? 0 : 2)}${spacing}${plot.unit}`;
  });
}

function refreshCharts() {
  repaint = 0;
  plots.forEach(updateChart);
}

function status(state, message) {
  $("status").dataset.state = state;
  // Avoid a live-region announcement for each sample while live.
  if ($("status").textContent !== message) $("status").textContent = message;
}

function reading(value, scale, limit = Infinity) {
  return Number.isFinite(value * scale) ? Math.min(limit, Math.max(0, value * scale)) : null;
}

function cpuMean(clusters, field, scale, limit) {
  let mean = 0;
  let count = 0;
  for (const { cpus } of clusters) {
    for (const core of cpus) {
      const value = reading(core[field], scale, limit);
      if (value !== null) mean += (value - mean) / ++count;
    }
  }
  return count ? mean : null;
}

function memory(kind, used, total) {
  const meter = $(`${kind}-meter`);
  meter.hidden = total === 0;
  meter.value = total ? used / total : 0;
  $(`${kind}-text`).textContent = `${(used / GIB).toFixed(2)} / ${(total / GIB).toFixed(2)} GiB`;
}

function summary(sample, time) {
  const { soc, metrics, vm_stat: vm } = sample;
  $("machine").textContent = `${soc.cpu_brand_name} · ${soc.num_cpu_cores} CPU / ${soc.num_gpu_cores} GPU cores`;
  $("thermal").textContent = metrics.thermal_pressure || "Unknown";
  const stamp = new Date(time);
  $("last-sample").dateTime = stamp.toISOString();
  $("last-sample").textContent = stamp.toLocaleTimeString();
  const m = metrics.memory;
  memory("ram", m.ram_used, m.ram_total);
  memory("swap", m.swap_used, m.swap_total);
  $("vm").hidden = !vm;
  if (vm) {
    $("wired").textContent = `${(vm.pages_wired * vm.page_size / GIB).toFixed(2)} GiB`;
    $("compressed").textContent = `${(vm.pages_compressed * vm.page_size / GIB).toFixed(2)} GiB`;
  }
}

function append(event) {
  status("live", "Live");
  // The server sends its current snapshot on reconnect. Keep one point for
  // that ID, and start fresh if the dashboard server itself was restarted.
  if (event.lastEventId === lastEvent) return;
  lastEvent = event.lastEventId;
  const [instance, sequence] = lastEvent.split(":");
  const { received_at_ms: time, sample } = JSON.parse(event.data);
  if (instance !== session || time < history.at(-1)?.time) history.length = 0;
  session = instance;
  const m = sample.metrics;
  const clusters = [m.e_clusters, m.p_clusters, m.s_clusters];
  const { package_w, cpu_w, gpu_w, ane_w } = m.consumption;
  const values = [
    clusters.map((group) => cpuMean(group, "active_ratio", 100, 100)),
    clusters.map((group) => cpuMean(group, "freq_mhz", 0.001)),
    [reading(m.gpu.active_ratio, 100, 100)],
    [reading(m.gpu.freq_mhz, 0.001)],
    [package_w, cpu_w, gpu_w, ane_w].map((watts) => reading(watts, 1)),
  ];
  history.push({ time, sequence: Number(sequence), values });
  while (history.length > MAX_SAMPLES || history[0].time < time - WINDOW_MS) history.shift();
  summary(sample, time);
  if (!repaint) repaint = requestAnimationFrame(refreshCharts);
}

refreshCharts();
const feed = new EventSource("/api/v1/samples");
feed.addEventListener("sample", append);
feed.addEventListener("waiting", () => status("waiting", "Waiting for samples"));
feed.addEventListener("stale", () => status("stale", "Sample is stale"));
feed.addEventListener("error", () => {
  status("disconnected", feed.readyState === EventSource.CLOSED ? "Disconnected · reload to retry" : "Disconnected · reconnecting");
});
