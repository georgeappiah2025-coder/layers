# Layers Explorer and Faucet — Design (Day 1)

Minimal explorer and tLAY faucet for the Layers testnet (`layers-testnet-1`).
Layers is a Rust Layer 1 with Move contracts, so the explorer is built around
Move concepts: accounts, modules, resources and events. There are no EVM
contracts, ABIs or gas tokens here.

Roadmap fit: SDK against local RPC and faucet on Day 13, end-to-end demo on
Day 14, public RPC and explorer on Day 17. This document is the design only;
nothing here is deployed.

## Labelling (non-negotiable)

- Every page carries a visible banner: **Layers Testnet — prototype, not
  audited, tLAY has no value.**
- No mainnet language, no prices, no market data, no "buy" links.
- The network name `layers-testnet-1` is shown in the header so screenshots
  cannot be mistaken for a production chain.

## Explorer pages

1. **Home** — network name, latest block height, recent blocks (height,
   hash, transaction count, proposer/validator, timestamp), recent
   transactions, validator count. Finality shown only as measured on the
   running network, never as a marketing number.
2. **Block** (`/block/:heightOrHash`) — height, hash, parent hash,
   proposer, timestamp, transaction list, state root once the storage layer
   exposes one.
3. **Transaction** (`/tx/:hash`) — sender account, sequence number, status
   (success / Move abort code), gas used in tLAY, payload type (entry
   function call, module publish, script), module and function called,
   arguments rendered readably, events emitted, resources created or
   modified. Entry functions are displayed in canonical
   `0x<64 hex>::module::function` form, matching the SDK's
   `formatEntryFunctionId`.
4. **Account** (`/account/:address`) — 32-byte Move address, tLAY balance,
   sequence number, published modules, resources held (type and fields,
   e.g. coin store, agent account limits, identity records), recent
   transactions. No personal data: identity records display hashes and
   consent status only.
5. **Module** (`/module/:address/:name`) — publisher account, module name,
   entry functions with signatures, structs/resources defined, source link
   if the publisher provided one. Bytecode hash shown so users can verify
   what is actually on chain.
6. **Validators** — validator set, voting power/stake once staking exists
   (Day 18 design), blocks proposed, uptime as observed by the explorer's
   node. Clearly marked as testnet validators.
7. **Search** — one box accepting: block height, block/transaction hash,
   32-byte account address, or `address::module` reference. Invalid input
   gets a plain explanation, not a blank page.

## Data path

- **Phase 1 (Day 13–14, local):** explorer server queries a local node over
  JSON-RPC (`layers_network`, `layers_blockHeight`, `layers_balance`, plus
  block/transaction/account methods added on Day 12). The SDK in `sdk/` is
  the reference client; the explorer uses the same method names.
- **Phase 2 (Day 17, public testnet):** an indexer follows the chain and
  stores blocks, transactions, events and account snapshots, so history
  pages do not hammer validator RPC. If the indexer lags, pages show
  "indexer at height N, chain at height M" instead of stale data presented
  as live.
- **RPC safety:** browsers never talk to validator nodes directly. A
  server-side proxy with response caching and per-IP rate limits sits in
  front; public RPC comes from a non-validator node. The explorer is
  read-only: it holds no keys, signs nothing, and cannot submit
  transactions. Wallet actions, if added later, happen in the user's wallet.

## Faucet design

Purpose: give developers tLAY for gas on `layers-testnet-1`. tLAY is a
testnet coin with 8 decimals and no value.

- **Drip:** 10 tLAY per request, enough for many test transactions.
- **Limits:** one drip per account address per 24 hours; one drip per IP
  per 24 hours and at most 5 requests per IP per hour; global cap of
  100 drips per hour. Limit records store hashed IPs, not raw IPs, and
  expire after 48 hours.
- **Abuse controls:** CAPTCHA required before any public deployment
  (provider to choose on Day 15); address validated as 0x + 64 hex before
  any chain call; repeat/failed requests count against the limits.
- **Faucet account:** a dedicated account funded at genesis, used for
  nothing else. Its key lives in a secret store on the faucet host, never
  in this repo, never on a validator, and it is never a precompile,
  staking or admin account. If the key leaks, the loss is testnet coins
  and the account is rotated.
- **Safety switches:** automatic pause when the faucet balance falls below
  a set floor, a manual pause switch for operators, and full drip logging
  (address, amount, transaction hash, timestamp) shown on a public faucet
  page so abuse is visible.
- **UX copy:** the faucet page states the drip size, the limits, and
  "tLAY has no value and will not convert to anything" before the address
  field, not in fine print.

## Open questions

- Public RPC and explorer hostnames (Day 15–17 decision).
- Genesis faucet allocation size, tied to the drip and global cap above.
- CAPTCHA provider and whether GitHub-account gating is added for the
  public testnet.
- Which Move abort codes get human-readable explanations in the explorer,
  and who maintains that mapping as modules change.
