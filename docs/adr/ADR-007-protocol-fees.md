# ADR-007: Protocol fees

- **Status:** Accepted
- **Date:** 2026-04-20

## Context

PayStream needs a sustainable revenue mechanism that does not depend on
per-withdrawal charges (which would tax employees and add gas to the hot path)
and does not require custody of user funds. The fee must be simple to reason
about, cheap to compute on-chain, and impossible to use to drain a stream's
principal.

## Decision

**Fee is charged on stream creation, in basis points of the deposit.**

- `fee_bps` is an integer in `[0, 100]` (0–1%). `fee = deposit * fee_bps / 10_000`,
  computed with the overflow-safe split in `protocol_fee_amount`
  (`(deposit / 10_000) * fee_bps + ((deposit % 10_000) * fee_bps) / 10_000`),
  which rounds **down** and never overflows for `i128` deposits.
- **Upfront deduction.** At `create_stream` the fee is transferred from the
  employer to the configured `treasury` address and the stream's `deposit` is
  recorded as the **net** amount (`deposit - fee`). The fee is therefore never
  part of the streamed principal and can never be withdrawn by the employee.
- **Treasury handling.** The fee configuration is a single
  `ProtocolFeeConfig { fee_bps, treasury }` value set by the admin via
  `set_protocol_fee`. Absent configuration means fees are disabled
  (`get_protocol_fee` returns `(0, None)`). The contract never holds fee funds:
  they are sent to `treasury` in the same transaction as creation, so there is
  no fee balance to account for, sweep, or lose.
- **Refund on cancel.** The fee paid for a stream is recorded in
  `StreamFeePaid(stream_id)`. When the employer cancels, the unstreamed portion
  of the deposit is refunded together with the employer's proportional share of
  the fee, computed by `compute_fee_refund(fee_paid, remaining, total)`:
  `fee_paid * remaining / total`, rounded down and clamped to `fee_paid` so the
  treasury can never refund more than it received. The record is cleared with
  `clear_stream_fee_paid` so a fee cannot be refunded twice. The refunded amount
  is reported in the `stream_cancelled` event as `fee_refund`.
- **Cap of 100 bps.** The cap bounds the worst-case cost of using the protocol
  at 1% of the deposit. It is high enough to cover treasury operations and
  development funding, and low enough that a fee can never be mistaken for a
  meaningful share of a salary stream, nor make cancelling a stream
  economically punitive. Because the fee is charged upfront and partially
  refunded on cancel, the cap also bounds the maximum value that can ever sit
  in the treasury on behalf of a single stream.

## Alternatives considered

- **Fee on withdrawal.** Rejected: it taxes the employee, adds a transfer to
  the hot path, and makes every claim more expensive.
- **Fee held in the contract and swept later.** Rejected: it creates a custody
  liability and a second accounting surface; direct transfer to `treasury` is
  simpler and auditable.
- **No cap / admin-set cap.** Rejected: an uncapped fee is a rug vector and
  makes integration pricing impossible to state.

## Consequences

- Employers pay the fee once, at creation; the employee receives the full net
  deposit.
- Cancelling early returns part of the fee, so the effective fee scales with
  the portion of the stream actually used.
- Changing `fee_bps` or `treasury` only affects streams created afterwards;
  already-recorded `StreamFeePaid` values are unaffected.
- Integrators must read `get_protocol_fee` to know the fee before funding a
  stream.
