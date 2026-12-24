# Mobile Stream Tracking Research (PROD-52)

**Issue:** #612  
**Status:** Recommendation (research note)  
**Scope:** Employee-focused "track my stream / claim" mobile experience for PayStream (Stellar/Soroban)

## Problem

Employees currently track and claim streams through the web reference dashboard (`examples/dashboard`). A mobile app could improve claim UX, but it adds delivery and wallet-support risk. This note evaluates whether a React Native app wrapping the existing SDK + wallet flow is worth building now.

## What "mobile app" would need

- Read stream state for a connected employee (`streams_by_employee`, `get_streams_batch`, `claimable`/`claimable_batch`) on testnet/mainnet.
- Build and submit `withdraw` / `withdraw_all` transactions signed by a mobile wallet.
- Show network/contract context, pending tx status, and clear failure states (paused contract, exhausted stream, insufficient trustline/balance constraints surfaced by RPC/simulation).
- Reuse existing product model from [dashboard-data-model.md](dashboard-data-model.md) and [webhook-relay-design.md](webhook-relay-design.md) (for future notifications).

## Options evaluated

| Option | What it means | Pros | Cons / risks | Effort |
|---|---|---|---|---|
| **A. Mobile-first web/PWA (recommended now)** | Optimize existing Next.js dashboard for mobile browser + installable PWA; keep wallet signing in browser wallet flows | Fastest path; reuses existing TS/Next code and SDK patterns; no app-store release pipeline; works with Freighter/web wallet sessions | Limited push notifications/background refresh on iOS; wallet connection depends on mobile browser wallet support | Small-Medium |
| **B. React Native app (defer)** | New RN app using `@stellar/stellar-sdk` JS + wallet deep links / WalletConnect-style signer | Native shell, better home-screen presence, future push notifications | Highest product/ops cost; mobile Soroban wallet support is uneven; transaction signing UX is fragmented; separate CI/release/support surface | Large |
| **C. Native iOS/Android (no)** | Fully native clients | Max platform control | Duplicated business logic; slowest; highest maintenance; no SDK parity advantage today | Very Large |

## Mobile wallet support risk (key decision factor)

- **Current supported wallet path is browser-first (Freighter extension)** used by `examples/dashboard`. That path does not translate directly to React Native.
- **Mobile signing options are immature/fragmented for Soroban contract invocation flows.** A RN app would need deep-link or WalletConnect-style signing and careful handling of XDR simulation/sign/submit across wallets; support differs by wallet and OS.
- **Account/security constraints:** seed-key custody in-app is unacceptable for this product; the app must delegate signing to an external wallet. That makes the UX only as good as the weakest supported mobile wallet integration.
- **Operational risk:** wallet SDK/API churn on Stellar/Soroban would create mobile release churn (app-store updates) versus instant web fixes.

**Risk rating:** High for React Native now (wallet/support fragmentation + release/maintenance overhead). Medium for mobile-web/PWA.

## Recommendation

**Do not build a React Native app now.** Recommend **Option A (mobile-first web/PWA)** for employee claim/tracking UX.

Rationale:
- The core employee job (see balance/claimable, withdraw) is already implemented in web and can be made mobile-friendly with low risk.
- Wallet connectivity is the critical dependency and is currently best on web; RN would add cost without solving wallet fragmentation.
- A PWA/mobile-web path preserves one codebase and keeps protocol/UI fixes deployable without app-store cycles.

## Go / No-Go

- **React Native mobile app:** **NO-GO (for now)**.
- **Mobile-first web/PWA improvements:** **GO**.

## Revisit triggers (when RN becomes worth it)

- >=2 production-grade mobile wallets support Soroban contract invocation signing with stable deep-link/WalletConnect flows.
- Measured mobile-web claim completion/drop-off shows wallet/browser limits as the primary blocker.
- Product requires push notifications/background alerts that cannot be met by PWA + webhook/email channels.

## If/when "Go": follow-up design issue (to create)

Create: **"PROD: Mobile employee claim app (RN) - wallet + signing design"** with scope:
- Wallet integration matrix (wallets, networks, signing method, Soroban support, fallback).
- Auth/session model (address-only, no custody) and transaction signing UX.
- Read/write architecture (RPC + optional indexer), offline/error states, and telemetry.
- Security review (deep-link origin validation, tx preview, amount/rate display parity with on-chain).
- MVP: connect wallet, list my streams, claim single/all, tx status; non-goals: employer admin, fiat on-ramp.
- Release/ops: app signing, store review, support matrix, feature-flag/kill-switch plan.

## Decision record

- **Date:** 2026-12-21
- **Decision:** Defer React Native mobile app; prioritize mobile-first web/PWA for employee claim UX.
- **Owner:** Product/Frontend
- **Status:** Recorded (research complete)
