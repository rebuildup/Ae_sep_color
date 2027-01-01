// Aggregate criterion bench results into verify/bench/results-<date>.json.
//
// Usage: bun verify/bench/aggregate.ts <criterion-dir> <out-json>
//   <criterion-dir>  e.g. core/target/criterion
//
// Reads <dir>/<group>/<bench>/new/{estimates.json,sample.json}; reports the
// median (criterion point estimate) and a p95 computed from the per-sample
// iteration times (times[i] / iters[i]).
import { readdirSync, readFileSync, writeFileSync, statSync } from "node:fs";
import { join } from "node:path";

const criterionDir = process.argv[2];
const outPath = process.argv[3];
if (!criterionDir || !outPath) {
  console.error("usage: bun aggregate.ts <criterion-dir> <out-json>");
  process.exit(2);
}

type Estimates = {
  median?: { point_estimate: number };
  mean?: { point_estimate: number };
  std_dev?: { point_estimate: number };
};
type Samples = { iters: number[]; times: number[]; sampling_mode: string };

function readJson(p: string): any {
  return JSON.parse(readFileSync(p, "utf8"));
}

function percentile(sorted: number[], q: number): number {
  if (sorted.length === 0) return NaN;
  const idx = (sorted.length - 1) * q;
  const lo = Math.floor(idx);
  const hi = Math.ceil(idx);
  if (lo === hi) return sorted[lo];
  return sorted[lo] + (sorted[hi] - sorted[lo]) * (idx - lo);
}

const groups = readdirSync(criterionDir).filter((d) =>
  statSync(join(criterionDir, d)).isDirectory() && d.startsWith("kernel_"),
);

const results: any[] = [];
for (const group of groups) {
  const groupDir = join(criterionDir, group);
  const impl = group === "kernel_rust" ? "rust" : "ref";
  const loads = readdirSync(groupDir).filter((d) =>
    statSync(join(groupDir, d)).isDirectory(),
  );
  for (const loadDir of loads) {
    const sizes = readdirSync(join(groupDir, loadDir)).filter((d) =>
      statSync(join(groupDir, loadDir, d)).isDirectory(),
    );
    for (const size of sizes) {
    const bench = `${loadDir}/${size}`;
    const newDir = join(groupDir, loadDir, size, "new");
    let est: Estimates, samples: Samples;
    try {
      est = readJson(join(newDir, "estimates.json"));
      samples = readJson(join(newDir, "sample.json"));
    } catch {
      console.error(`skip ${group}/${bench}: no new/ results`);
      continue;
    }
    const perIter = samples.times.map((t, i) => t / samples.iters[i]).sort((a, b) => a - b);
    // bench dir shape: <load>_d<depth>/<size>
    const m = loadDir.match(/^(.*)_d(\d+)$/);
    const load = m ? m[1] : loadDir;
    const depth = m ? parseInt(m[2], 10) : 0;
    results.push({
      id: `${group}/${bench}`,
      impl,
      load,
      depth,
      size,
      samples: samples.iters.length,
      median_ms: est.median!.point_estimate / 1e6,
      mean_ms: est.mean!.point_estimate / 1e6,
      std_dev_ms: est.std_dev!.point_estimate / 1e6,
      p95_ms: percentile(perIter, 0.95) / 1e6,
      min_ms: perIter[0] / 1e6,
      max_ms: perIter[perIter.length - 1] / 1e6,
      sampling_mode: samples.sampling_mode,
    });
    }
  }
}

// Pairwise comparison per (load, depth, size).
const comparison: any[] = [];
const byKey = new Map<string, Map<string, any>>();
for (const r of results) {
  const key = `${r.load}/d${r.depth}/${r.size}`;
  if (!byKey.has(key)) byKey.set(key, new Map());
  byKey.get(key)!.set(r.impl, r);
}
for (const [key, impls] of [...byKey.entries()].sort()) {
  const rust = impls.get("rust");
  const ref = impls.get("ref");
  if (!rust || !ref) continue;
  const change = ((ref.median_ms - rust.median_ms) / ref.median_ms) * 100;
  comparison.push({
    key,
    rust_median_ms: rust.median_ms,
    ref_median_ms: ref.median_ms,
    rust_p95_ms: rust.p95_ms,
    ref_p95_ms: ref.p95_ms,
    median_shortening_pct: change,
  });
}

function firstLine(p: string): string {
  try {
    return readFileSync(p, "utf8").split("\n")[0].trim();
  } catch {
    return "unknown";
  }
}
const cpuinfo = readFileSync("/proc/cpuinfo", "utf8");
const cpuModel =
  cpuinfo.split("\n").find((l) => l.startsWith("model name"))?.replace(/^model name\s*:\s*/, "")
    ?? "unknown";
const cores = cpuinfo.split("\n").filter((l) => l.startsWith("processor")).length;
const memTotalKb = parseInt(firstLine("/proc/meminfo").replace(/^MemTotal:\s+/,""), 10);

const out = {
  date: new Date().toISOString().slice(0, 10),
  product: "sep_color",
  purpose: "Rust core vs old-kernel reference harness (FFI, -O2), kernel only",
  environment: {
    os: `${firstLine("/etc/os-release")} (Linux x86_64)`,
    kernel: firstLine("/proc/version"),
    cpu: cpuModel,
    cores,
    mem_total_kb: Number.isNaN(memTotalKb) ? "unknown" : memTotalKb,
    rustc: "1.101.0 (4fe83d837 2026-12-22)",
    ref_build: "make -C ref lib (g++ 14.2, -O2, extracted old kernel)",
  },
  command: "cd core && cargo bench --features ref --bench kernel",
  warmup: "criterion default 3.0s per benchmark; sample sizes: 1080p=30, 4k=10",
  results,
  comparison,
};
writeFileSync(outPath, JSON.stringify(out, null, 2) + "\n");
console.log(`wrote ${outPath}: ${results.length} benchmarks, ${comparison.length} comparisons`);
