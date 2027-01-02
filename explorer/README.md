# Layers Explorer and Faucet — Design (Day 1, Sui Move update Day 4)

Minimal explorer and tLAY faucet for the Layers testnet (`layers-testnet-1`).
Layers is a Rust Layer 1 with Sui Move contracts, so the explorer is built
around Sui Move concepts: objects (owned and shared), modules and events.
State lives in objects referenced by id, not in account resources. There are
no EVM contracts, ABIs or gas tokens here.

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
3. **Transaction** (`/tx/:hash`) — sender address, status (success / Move
   abort code), gas used in tLAY, payload type (entry function call, module
   publish), module and function called, arguments rendered readably, object
   inputs (owned inputs with the version/digest consumed, shared inputs with
   their mutable flag), objects created, mutated or deleted, events emitted.
   Entry functions are displayed in canonical `0x<64 hex>::module::function`
   form, matching the SDK's `formatEntryFunctionId`. Abort codes are u64:
   they arrive as decimal strings and are displayed in full (never through a
   floating-point number, which would corrupt codes above 2^53), with a
   human-readable explanation where the mapping below provides one.
4. **Address** (`/address/:address`) — 32-byte Move address, tLAY balance as
   the indexed sum over the address's Coin objects (balances fragment across
   coin objects; the page lists each coin object with its balance so the sum
   is auditable), owned objects held (type and fields, e.g. agent account,
   identity records), published modules, recent transactions. No personal
   data: identity records display hashes and consent status only.
5. **Object** (`/object/:id`, optionally `?version=`) — object id, type,
   current version and digest, ownership (owned by an address, shared, or
   immutable; shared objects show their initial shared version), fields, and
   the transactions that created or last mutated it. A versioned view shows
   that exact revision, so an owned input pinned by version/digest in a
   transaction can be inspected as consumed. Coin objects show their balance
   and link to the owning address.
6. **Module** (`/module/:address/:name`) — publisher address, module name,
   entry functions with signatures, structs defined, source link if the
   publisher provided one. Bytecode hash shown so users can verify what is
   actually on chain.
7. **Validators** — validator set, voting power/stake once staking exists
   (Day 18 design), blocks proposed, uptime as observed by the explorer's
   node. Clearly marked as testnet validators.
8. **Search** — one box accepting: block height, block/transaction hash,
   32-byte address, object id, or `address::module` reference. An id that
   could be an address or an object resolves to both candidates. Invalid
   input gets a plain explanation, not a blank page.

## Data path

- **Phase 1 (Day 13–14, local):** explorer server queries a local node over
  JSON-RPC (`layers_network`, `layers_blockHeight`, `layers_balance`, plus
  block/transaction/object methods added on Day 12). The SDK in `sdk/` is
  the reference client; the explorer uses the same method names.
- **Phase 2 (Day 17, public testnet):** an indexer follows the chain and
  stores blocks, transactions, events and object versions, and maintains
  per-address coin-object indexes so balances (indexed sums) and owned-object
  lists do not hammer validator RPC. If the indexer lags, pages show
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

- **Drip:** 10 tLAY per request, enough for many test transactions, delivered
  as a new Coin object owned by the requesting address.
- **Limits:** one drip per address per 24 hours; one drip per IP
  per 24 hours and at most 5 requests per IP per hour; global cap of
  100 drips per hour. Limit records store hashed IPs, not raw IPs, and
  expire after 48 hours.
- **Abuse controls:** CAPTCHA required before any public deployment
  (provider to choose on Day 15); address validated as 0x + 64 hex before
  any chain call; repeat/failed requests count against the limits.
- **Faucet address:** a dedicated address funded at genesis (holding the
  faucet's Coin objects / mint capability), used for nothing else. Its key
  lives in a secret store on the faucet host, never in this repo, never on a
  validator, and it is never a staking or admin address. If the key leaks,
  the loss is testnet coins and the address is rotated.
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
