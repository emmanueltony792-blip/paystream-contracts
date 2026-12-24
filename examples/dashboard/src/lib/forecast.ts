// Employer spend-forecast analytics: projects remaining spend and stream
// exhaustion over the next N days from active rates and stop times.
"use client";

import type { StreamRow } from "./stellar";

export interface ForecastPoint {
  /** Days from now (0 = today). */
  day: number;
  /** Cumulative spend projected by this day, in base units. */
  cumulative: bigint;
  /** Remaining unspent balance across all streams at this day. */
  remaining: bigint;
}

export interface StreamExhaustion {
  id: bigint;
  /** Unix seconds when the stream is projected to run out, or null if indefinite. */
  exhaustion_time: bigint | null;
  /** True when the stream has no stop_time and no finite exhaustion. */
  indefinite: boolean;
  /** True when the stream is paused and therefore not accruing. */
  paused: boolean;
}

export interface SpendForecast {
  horizon_days: number;
  /** Total remaining balance across all streams today. */
  remaining_now: bigint;
  /** Projected spend over the horizon. */
  projected_spend: bigint;
  /** Remaining balance at the end of the horizon. */
  remaining_end: bigint;
  /** Daily cumulative/remaining series for charting. */
  points: ForecastPoint[];
  /** Per-stream exhaustion projections. */
  streams: StreamExhaustion[];
}

const SECONDS_PER_DAY = 86400n;

/**
 * Project remaining spend and exhaustion for `streams` over `horizonDays`.
 *
 * - Paused streams do not accrue and are reported as paused with no exhaustion.
 * - Streams with no stop_time (stop_time === 0n) are indefinite: they accrue at
 *   their rate until their balance runs out, and are flagged `indefinite`.
 * - Active streams are capped by stop_time, matching `estimated_exhaustion_time`.
 */
export function buildSpendForecast(
  streams: StreamRow[],
  horizonDays: number,
  nowSeconds: bigint = BigInt(Math.floor(Date.now() / 1000)),
): SpendForecast {
  const horizon = Math.max(0, Math.floor(horizonDays));
  const horizonSeconds = BigInt(horizon) * SECONDS_PER_DAY;

  const remainingNow = streams.reduce((s, x) => s + x.remaining, 0n);

  const exhaustions: StreamExhaustion[] = streams.map((s) => {
    const paused = s.status_label === "Paused";
    const indefinite = s.stop_time === 0n;
    if (paused || s.rate_per_second <= 0n || s.remaining <= 0n) {
      return { id: s.id, exhaustion_time: null, indefinite, paused };
    }
    const byBalance = nowSeconds + s.remaining / s.rate_per_second;
    const exhaustion_time =
      !indefinite && s.stop_time < byBalance ? s.stop_time : byBalance;
    return { id: s.id, exhaustion_time, indefinite, paused };
  });

  const points: ForecastPoint[] = [];
  let cumulative = 0n;
  for (let day = 0; day <= horizon; day++) {
    const elapsed = BigInt(day) * SECONDS_PER_DAY;
    let spend = 0n;
    for (const s of streams) {
      if (s.status_label === "Paused" || s.rate_per_second <= 0n || s.remaining <= 0n) continue;
      const cap = s.stop_time === 0n ? null : s.stop_time - nowSeconds;
      const window = cap !== null && cap < elapsed ? cap : elapsed;
      if (window <= 0n) continue;
      const accrued = window * s.rate_per_second;
      spend += accrued > s.remaining ? s.remaining : accrued;
    }
    cumulative = spend;
    points.push({ day, cumulative, remaining: remainingNow - cumulative });
  }

  const projectedSpend = cumulative;
  return {
    horizon_days: horizon,
    remaining_now: remainingNow,
    projected_spend: projectedSpend,
    remaining_end: remainingNow - projectedSpend,
    points,
    streams: exhaustions,
  };
}

/** Serialize a forecast to CSV for export. */
export function forecastToCsv(forecast: SpendForecast): string {
  const rows = ["day,cumulative_spend,remaining"];
  for (const p of forecast.points) {
    rows.push(`${p.day},${p.cumulative.toString()},${p.remaining.toString()}`);
  }
  return rows.join("\n");
}
