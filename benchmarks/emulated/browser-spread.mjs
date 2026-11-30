// Reanalyse archived Chromium batches without timing any workload on the host.
// Each fresh process contributes once to the median, regardless of batch size.
import { execFileSync } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const archive = process.argv[2] ?? fileURLToPath(new URL('../results/patch-encode/samples.tar.gz', import.meta.url));
const output = process.argv[3] ?? fileURLToPath(new URL('../results/emulated/browser-spread.csv', import.meta.url));
const ratios = [];
const median = values => {
  const sorted = [...values].sort((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
};
const header = [
  'chromium', 'suite', 'packing', 'pattern', 'bytes', 'effort', 'processes',
  'processes_candidate_faster', 'min_speedup', 'median_speedup', 'max_speedup',
  'release_first_median_speedup', 'candidate_first_median_speedup',
];

for (const suite of ['workbench', 'pair']) {
  for (const effort of ['fast', 'full']) {
    const file = `current/${suite}-${effort}.json`;
    const data = JSON.parse(execFileSync('tar', ['-xOzf', archive, file], { maxBuffer: 32 * 1024 * 1024 }));
    const groups = new Map();
    for (const { run, codec, pattern, size, batches } of data.records) {
      const [before, after] = batches;
      if (!before.length || before.length !== after.length || [...before, ...after].some(ms => !Number.isFinite(ms) || ms <= 0)) {
        throw Error(`Invalid batch in ${file}`);
      }
      const key = [codec, pattern, size].join(',');
      if (!groups.has(key)) groups.set(key, new Map());
      const processes = groups.get(key);
      if (processes.has(run)) throw Error(`Duplicate process ${run} in ${file}`);
      const byOrder = [[], []];
      for (let i = 0; i < before.length; i++) byOrder[(i + run) % 2].push(before[i] / after[i]);
      if (byOrder.some(order => !order.length)) throw Error('Both run orders are required');
      processes.set(run, [median(before) / median(after), ...byOrder.map(median)]);
    }
    for (const [key, processes] of groups) {
      const n = suite === 'pair' ? 5 : 3;
      if (processes.size !== n) throw Error(`Incomplete process series for ${key}`);
      const samples = [...processes.values()];
      const overall = samples.map(([ratio]) => ratio);
      const values = [Math.min(...overall), median(overall), Math.max(...overall),
        median(samples.map(sample => sample[1])), median(samples.map(sample => sample[2]))];
      ratios.push([data.version, suite, key, effort, n, overall.filter(x => x > 1).length,
        ...values.map(value => value.toFixed(4))].join(','));
    }
  }
}
writeFileSync(output, [header.join(','), ...ratios, ''].join('\n'));
