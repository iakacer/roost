<script lang="ts">
  // One measure (memory or CPU) over time, a line per group, on one axis. The pointer shows the
  // values at that moment for every group; each line is named at its end.
  import { GROUPS, COLORS, type Sample } from "./usage.svelte";
  import { t } from "./i18n.svelte";

  let { samples, from, to, get, fmt, floor = 0, label }: {
    samples: Sample[];
    from: number;
    to: number;
    /** The value of a group in a sample. */
    get: (s: Sample, g: (typeof GROUPS)[number][0]) => number;
    fmt: (v: number) => string;
    /** The top of the scale is at least this. */
    floor?: number;
    label: string;
  } = $props();

  const H = 132, PAD_L = 4, PAD_R = 86, PAD_T = 18, PAD_B = 4;
  let w = $state(480);
  let hover = $state<number | null>(null);

  let shown = $derived(samples.filter((s) => s.t >= from - 5000 && s.t <= to));
  let max = $derived.by(() => {
    let m = floor;
    for (const s of shown) for (const [g] of GROUPS) m = Math.max(m, get(s, g));
    return m * 1.15 || 1;
  });
  const x = (tm: number) => PAD_L + ((tm - from) / (to - from)) * (w - PAD_L - PAD_R);
  const y = (v: number) => PAD_T + (1 - v / max) * (H - PAD_T - PAD_B);
  /** A line per group; it breaks where measuring stopped (a gap of more than 15 s). */
  function path(g: (typeof GROUPS)[number][0]) {
    let d = "", last = 0;
    for (const s of shown) {
      d += `${!d || s.t - last > 15000 ? "M" : "L"}${x(s.t).toFixed(1)} ${y(get(s, g)).toFixed(1)}`;
      last = s.t;
    }
    return d;
  }
  /** End labels, pushed apart so they don't overlap. */
  let ends = $derived.by(() => {
    const s = shown.at(-1);
    if (!s) return [];
    const out = GROUPS.map(([g, name]) => ({ g, name, v: get(s, g), at: y(get(s, g)) })).sort((a, b) => a.at - b.at);
    for (let i = 1; i < out.length; i++) out[i].at = Math.max(out[i].at, out[i - 1].at + 13);
    const over = out.at(-1)!.at - (H - 4);
    if (over > 0) for (const o of out) o.at -= over;
    return out;
  });
  let picked = $derived(hover === null ? null : shown[hover]);
  function onMove(e: PointerEvent) {
    if (!shown.length) return;
    const r = (e.currentTarget as SVGElement).getBoundingClientRect();
    const tm = from + ((e.clientX - r.left - PAD_L) / (w - PAD_L - PAD_R)) * (to - from);
    let best = 0;
    for (let i = 1; i < shown.length; i++) if (Math.abs(shown[i].t - tm) < Math.abs(shown[best].t - tm)) best = i;
    hover = best;
  }
  const grid = $derived([0.5, 1].map((f) => (max / 1.15) * f));
</script>

<div class="chart" bind:clientWidth={w}>
  <div class="c-head">{label}</div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <svg width={w} height={H} onpointermove={onMove} onpointerleave={() => (hover = null)} role="img" aria-label={label}>
    {#each grid as v}
      <line class="grid" x1={PAD_L} x2={w - PAD_R} y1={y(v)} y2={y(v)} />
      <text class="axis" x={PAD_L} y={y(v) - 4}>{fmt(v)}</text>
    {/each}
    <line class="base" x1={PAD_L} x2={w - PAD_R} y1={H - PAD_B} y2={H - PAD_B} />
    {#each GROUPS as [g]}
      <path d={path(g)} stroke={COLORS[g]} />
    {/each}
    {#if picked}
      <line class="cross" x1={x(picked.t)} x2={x(picked.t)} y1={PAD_T} y2={H - PAD_B} />
      {#each GROUPS as [g]}<circle cx={x(picked.t)} cy={y(get(picked, g))} r="3.5" fill={COLORS[g]} />{/each}
    {:else}
      {#each ends as e}
        <text class="end" x={w - PAD_R + 6} y={e.at + 4}>{e.name}</text>
      {/each}
    {/if}
  </svg>
  {#if picked}
    <div class="tip" style:left="{x(picked.t) > w / 2 ? Math.max(0, x(picked.t) - 174) : x(picked.t) + 12}px">
      <div class="tip-time">{new Date(picked.t).toLocaleTimeString()}</div>
      {#each GROUPS as [g, name]}
        <div class="tip-row"><i style:background={COLORS[g]}></i><b>{fmt(get(picked, g))}</b><span>{name}</span></div>
      {/each}
    </div>
  {/if}
  {#if !shown.length}<div class="none">{t("Measuring…")}</div>{/if}
</div>

<style>
  .chart {
    position: relative;
    min-width: 0;
  }
  .c-head {
    margin-bottom: 6px;
    color: var(--fg-2);
    font-size: 12px;
    font-weight: 600;
  }
  svg {
    display: block;
    overflow: visible;
  }
  path {
    fill: none;
    stroke-width: 2;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  .grid {
    stroke: var(--line);
    stroke-dasharray: 2 3;
  }
  .base {
    stroke: var(--line-2);
  }
  .cross {
    stroke: var(--fg-3);
  }
  circle {
    stroke: var(--bg);
    stroke-width: 2;
  }
  text {
    fill: var(--fg-3);
    font-size: 11px;
  }
  .end {
    fill: var(--fg-2);
  }
  .tip {
    position: absolute;
    top: 22px;
    z-index: 2;
    min-width: 150px;
    padding: 6px 10px;
    border: 1px solid var(--line-2);
    border-radius: var(--r-sm);
    background: var(--panel);
    box-shadow: 0 8px 20px #0008;
    font-size: 12px;
    pointer-events: none;
  }
  .tip-time {
    margin-bottom: 4px;
    color: var(--fg-3);
  }
  .tip-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .tip-row i {
    width: 10px;
    height: 2px;
    border-radius: 1px;
  }
  .tip-row b {
    min-width: 56px;
    color: var(--fg);
    font-weight: 600;
  }
  .tip-row span {
    color: var(--fg-2);
  }
  .none {
    position: absolute;
    inset: 22px 0 0;
    display: grid;
    place-items: center;
    color: var(--fg-3);
    font-size: 12px;
  }
</style>
