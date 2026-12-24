// SPDX-License-Identifier: Apache-2.0

/**
 * exportCsv — in-browser CSV export of employer streams.
 *
 * Issue #635: mirrors scripts/export-streams.sh columns
 * (id, employee, status, claimable, remaining, rate) and adds a
 * warning when not all stream chunks have been loaded.
 *
 * Columns: id,employee,token,deposit,withdrawn,claimable,remaining,status,
 *           start_time,stop_time,rate_per_second
 */

import type { StreamRow } from "@/lib/stellar";
import { formatAmount } from "@/lib/stellar";

const COLUMNS = [
  "id",
  "employee",
  "token",
  "deposit",
  "withdrawn",
  "claimable",
  "remaining",
  "status",
  "start_time",
  "stop_time",
  "rate_per_second",
] as const;

/** Escape a CSV field: wrap in quotes if it contains a comma, quote, or newline. */
function escCsv(value: string): string {
  if (/[",\n\r]/.test(value)) return `"${value.replace(/"/g, '""')}"`;
  return value;
}

function fmtUnix(seconds: bigint): string {
  if (seconds === 0n) return "";
  return new Date(Number(seconds) * 1000).toISOString();
}

function rowToCsv(s: StreamRow): string {
  const fields: string[] = [
    s.id.toString(),
    s.employee,
    s.token,
    formatAmount(s.deposit),
    formatAmount(s.withdrawn),
    formatAmount(s.claimable),
    formatAmount(s.remaining),
    s.status_label,
    fmtUnix(s.start_time),
    fmtUnix(s.stop_time),
    `${formatAmount(s.rate_per_second)}/s`,
  ];
  return fields.map(escCsv).join(",");
}

/** True when streams list may be incomplete (e.g. partial loads). */
export function streamsIncomplete(streams: StreamRow[], totalKnown: number): boolean {
  return streams.length < totalKnown;
}

/**
 * Build a CSV string from a list of StreamRows.
 * Returns the header + one line per stream.
 */
export function streamsToCsv(streams: StreamRow[]): string {
  const header = COLUMNS.join(",");
  const lines = streams.map(rowToCsv);
  return [header, ...lines].join("\n");
}

/**
 * Trigger a browser download of `content` as `filename`.
 *
 * Uses a temporary <a> element with an object URL — compatible with all
 * modern browsers and does not require a server round-trip.
 */
export function downloadBlob(filename: string, content: string, mime = "text/csv;charset=utf-8;"): void {
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.style.display = "none";
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  URL.revokeObjectURL(url);
}

/**
 * Compose a filename: `streams-<shortAddr>-<YYYY-MM-DD>.csv`
 */
export function csvFilename(employerAddress: string): string {
  const short = `${employerAddress.slice(0, 6)}…${employerAddress.slice(-4)}`;
  const date = new Date().toISOString().slice(0, 10);
  return `streams-${short}-${date}.csv`;
}

/**
 * One-call helper: export and download employer streams as CSV.
 * Returns a warning string if the list appears to be incomplete, else null.
 */
export function exportStreams(
  streams: StreamRow[],
  employerAddress: string,
  totalKnown?: number,
): string | null {
  const csv = streamsToCsv(streams);
  downloadBlob(csvFilename(employerAddress), csv);

  if (totalKnown !== undefined && streams.length < totalKnown) {
    return `Warning: only ${streams.length} of ${totalKnown} streams were loaded. Scroll down to load more, then export again.`;
  }
  return null;
}
