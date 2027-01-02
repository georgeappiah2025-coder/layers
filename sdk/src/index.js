// Layers SDK — Day 5 (ed25519 signed transactions, dry-run preview)
// Dependency-free JSON-RPC client for the Layers testnet.
// No public RPC exists yet: methods target the planned RPC surface
// (Day 12) and are exercised against mocked fetch in tests, not live.
// Layers is a Rust Layer 1 with Sui Move contracts. There is no EVM chain
// ID: the network is identified by name, e.g. "layers-testnet-1".
// Sui Move is object-centric: calls reference owned/shared objects by id
// (plus version/digest for owned objects), coin balances fragment across
// Coin objects, and an address balance is an indexed sum over its coins.
// Testnet prototype only. The RPC client never holds keys; the standalone
// signing helpers below (Day 5) are Node-only (node:crypto ed25519) and
// provisional: sender is defined as the signer's public key bytes.

import {
  createPrivateKey,
  createPublicKey,
  sign as cryptoSign,
} from "node:crypto";

export const LAYERS_TESTNET = Object.freeze({
  network: "layers-testnet-1",
  name: "Layers Testnet",
  nativeCoin: Object.freeze({ symbol: "tLAY", decimals: 8 }),
  testnet: true,
  provisional: true,
  rpcUrl: null, // No public RPC yet. Pass rpcUrl to LayersClient explicitly.
});

export class LayersRpcError extends Error {
  constructor(message, { code = null, httpStatus = null, data = undefined } = {}) {
    super(message);
    this.name = "LayersRpcError";
    this.code = code;
    this.httpStatus = httpStatus;
    this.data = data;
  }
}

// Move account addresses are 32 bytes: "0x" followed by 64 hex characters.
const ADDRESS_RE = /^0x[0-9a-fA-F]{64}$/;

export function isValidAddress(address) {
  return typeof address === "string" && ADDRESS_RE.test(address);
}

export function assertAddress(address) {
  if (!isValidAddress(address)) {
    throw new LayersRpcError(
      `Invalid Layers address: expected 0x followed by 64 hex characters (32 bytes), got ${JSON.stringify(address)}`,
    );
  }
  return address.toLowerCase();
}

// Block/transaction hashes are also 32 bytes: same 0x + 64 hex format.
export function isValidHash(hash) {
  return typeof hash === "string" && ADDRESS_RE.test(hash);
}

export function assertHash(hash) {
  if (!isValidHash(hash)) {
    throw new LayersRpcError(
      `Invalid Layers hash: expected 0x followed by 64 hex characters (32 bytes), got ${JSON.stringify(hash)}`,
    );
  }
  return hash.toLowerCase();
}

// Move identifiers (module and function names): a letter or underscore,
// then letters, digits or underscores. Non-empty.
const MOVE_IDENTIFIER_RE = /^[A-Za-z_][A-Za-z0-9_]*$/;

function assertMoveIdentifier(value, field) {
  if (typeof value !== "string" || !MOVE_IDENTIFIER_RE.test(value)) {
    throw new LayersRpcError(
      `Invalid Move ${field} identifier: expected [A-Za-z_][A-Za-z0-9_]*, got ${JSON.stringify(value)}`,
    );
  }
  return value;
}

// Validate a Move entry function, given either as a string
// "0x<64 hex>::module::function" or as { address, module, function }.
// Returns the normalized { address, module, function } (address lowercased).
export function validateEntryFunctionId(entryFunction) {
  let parts;
  if (typeof entryFunction === "string") {
    parts = entryFunction.split("::");
    if (parts.length !== 3) {
      throw new LayersRpcError(
        `Invalid entry function id: expected 0x<64 hex>::module::function, got ${JSON.stringify(entryFunction)}`,
      );
    }
    parts = { address: parts[0], module: parts[1], function: parts[2] };
  } else if (entryFunction && typeof entryFunction === "object" && !Array.isArray(entryFunction)) {
    parts = entryFunction;
  } else {
    throw new LayersRpcError(
      `Invalid entry function id: expected string or { address, module, function }, got ${JSON.stringify(entryFunction)}`,
    );
  }
  return {
    address: assertAddress(parts.address),
    module: assertMoveIdentifier(parts.module, "module"),
    function: assertMoveIdentifier(parts.function, "function"),
  };
}

// Canonical display/wire form: "0x<64 hex>::module::function".
export function formatEntryFunctionId(entryFunction) {
  const { address, module, function: fn } = validateEntryFunctionId(entryFunction);
  return `${address}::${module}::${fn}`;
}

// Parse an unsigned integer returned as a JSON number or a decimal string
// (u64 values from a Rust node are safest as strings). Returns BigInt.
function parseU64(value, field) {
  if (typeof value === "number") {
    if (!Number.isSafeInteger(value) || value < 0) {
      throw new LayersRpcError(`Malformed ${field}: unsafe or negative number ${value}`);
    }
    return BigInt(value);
  }
  if (typeof value === "string" && /^(0|[1-9][0-9]*)$/.test(value)) {
    return BigInt(value);
  }
  throw new LayersRpcError(`Malformed ${field}: expected unsigned integer, got ${JSON.stringify(value)}`);
}

export const MAX_U64 = (1n << 64n) - 1n;

// Canonical decimal u64 string: "0", or a non-zero digit then digits.
// No sign, no leading zeros, no hex, no fraction, no whitespace.
const DECIMAL_U64_RE = /^(0|[1-9][0-9]*)$/;

// Parse a u64 that must arrive as a decimal string (never a JSON number:
// numbers above 2^53 lose precision, and Move abort codes are u64).
// Returns BigInt in [0, 2^64 - 1].
function parseDecimalStringU64(value, field) {
  if (typeof value !== "string" || !DECIMAL_U64_RE.test(value)) {
    throw new LayersRpcError(
      `Malformed ${field}: expected decimal-string u64, got ${JSON.stringify(value)}`,
    );
  }
  const parsed = BigInt(value);
  if (parsed > MAX_U64) {
    throw new LayersRpcError(`Malformed ${field}: ${value} exceeds u64 maximum ${MAX_U64}`);
  }
  return parsed;
}

// Parse a caller-supplied version: decimal string or safe integer, > 0,
// within u64. Returns the canonical decimal string used on the wire.
function parseVersion(value, field) {
  let parsed;
  if (typeof value === "number") {
    if (!Number.isSafeInteger(value)) {
      throw new LayersRpcError(
        `Invalid ${field}: expected decimal string or safe integer > 0, got ${JSON.stringify(value)}`,
      );
    }
    parsed = BigInt(value);
  } else {
    parsed = parseDecimalStringU64(value, field);
  }
  if (parsed <= 0n) {
    throw new LayersRpcError(`Invalid ${field}: version must be > 0, got ${JSON.stringify(value)}`);
  }
  if (parsed > MAX_U64) {
    throw new LayersRpcError(`Invalid ${field}: ${parsed} exceeds u64 maximum ${MAX_U64}`);
  }
  return parsed.toString();
}

// Object ids and digests are 32 bytes: same 0x + 64 hex format as addresses.
function assertObjectId(value, field) {
  if (typeof value !== "string" || !ADDRESS_RE.test(value)) {
    throw new LayersRpcError(
      `Invalid ${field}: expected 0x followed by 64 hex characters (32 bytes), got ${JSON.stringify(value)}`,
    );
  }
  return value.toLowerCase();
}

// Provisional cap on object inputs per call, enforced client-side so a
// malformed call fails before any network traffic. The node/RPC limit is
// not defined yet (Day 12); revisit this number when it is.
export const MAX_OBJECT_INPUTS = 64;

function assertOnlyKeys(object, allowed, field) {
  for (const key of Object.keys(object)) {
    if (!allowed.includes(key)) {
      throw new LayersRpcError(`Invalid ${field}: unexpected field ${JSON.stringify(key)}`);
    }
  }
}

// Validate and normalize Sui Move object inputs for a call. Provisional
// RPC shape (mocked only, unsigned, no real submission):
//   owned:  { kind: "owned",  objectId, version, digest }
//           version/digest pin the exact object revision being consumed;
//           a stale version is a conflict the node must reject.
//   shared: { kind: "shared", objectId, initialSharedVersion, mutable }
//           shared objects are sequenced by consensus, so there is no
//           version/digest to pin; initialSharedVersion identifies when
//           the object became shared and mutable declares write access.
// objectId/digest normalize to lowercase; versions normalize to canonical
// decimal strings. Duplicate objectIds and > MAX_OBJECT_INPUTS are rejected.
export function validateObjectInputs(objectInputs = []) {
  if (!Array.isArray(objectInputs)) {
    throw new LayersRpcError(
      `Invalid objectInputs: expected array, got ${JSON.stringify(objectInputs)}`,
    );
  }
  if (objectInputs.length > MAX_OBJECT_INPUTS) {
    throw new LayersRpcError(
      `Invalid objectInputs: ${objectInputs.length} inputs exceeds cap of ${MAX_OBJECT_INPUTS}`,
    );
  }
  const seen = new Set();
  return objectInputs.map((input, index) => {
    const field = `objectInputs[${index}]`;
    if (!input || typeof input !== "object" || Array.isArray(input)) {
      throw new LayersRpcError(`Invalid ${field}: expected object, got ${JSON.stringify(input)}`);
    }
    let normalized;
    if (input.kind === "owned") {
      assertOnlyKeys(input, ["kind", "objectId", "version", "digest"], field);
      normalized = {
        kind: "owned",
        objectId: assertObjectId(input.objectId, `${field}.objectId`),
        version: parseVersion(input.version, `${field}.version`),
        digest: assertObjectId(input.digest, `${field}.digest`),
      };
    } else if (input.kind === "shared") {
      assertOnlyKeys(input, ["kind", "objectId", "initialSharedVersion", "mutable"], field);
      if (typeof input.mutable !== "boolean") {
        throw new LayersRpcError(
          `Invalid ${field}.mutable: expected boolean, got ${JSON.stringify(input.mutable)}`,
        );
      }
      normalized = {
        kind: "shared",
        objectId: assertObjectId(input.objectId, `${field}.objectId`),
        initialSharedVersion: parseVersion(
          input.initialSharedVersion,
          `${field}.initialSharedVersion`,
        ),
        mutable: input.mutable,
      };
    } else {
      throw new LayersRpcError(
        `Invalid ${field}.kind: expected "owned" or "shared", got ${JSON.stringify(input.kind)}`,
      );
    }
    if (seen.has(normalized.objectId)) {
      throw new LayersRpcError(`Invalid objectInputs: duplicate objectId ${normalized.objectId}`);
    }
    seen.add(normalized.objectId);
    return normalized;
  });
}

// Parse a coin balance / amount supplied as a decimal string or BigInt
// (a safe-integer number is also accepted for amounts). u64-bounded.
function parseCoinAmount(value, field) {
  if (typeof value === "bigint") {
    if (value < 0n || value > MAX_U64) {
      throw new LayersRpcError(`Invalid ${field}: expected u64 amount, got ${value}`);
    }
    return value;
  }
  if (typeof value === "number" && Number.isSafeInteger(value) && value >= 0) {
    return BigInt(value);
  }
  return parseDecimalStringU64(value, field);
}

// Validate a coin-object list: [{ objectId, balance }] with balance a
// decimal string or BigInt (base units). Returns normalized coins with
// lowercase ids and BigInt balances, in input order.
function validateCoins(coins) {
  if (!Array.isArray(coins)) {
    throw new LayersRpcError(`Invalid coins: expected array, got ${JSON.stringify(coins)}`);
  }
  const seen = new Set();
  return coins.map((coin, index) => {
    const field = `coins[${index}]`;
    if (!coin || typeof coin !== "object" || Array.isArray(coin)) {
      throw new LayersRpcError(`Invalid ${field}: expected object, got ${JSON.stringify(coin)}`);
    }
    const objectId = assertObjectId(coin.objectId, `${field}.objectId`);
    if (seen.has(objectId)) {
      throw new LayersRpcError(`Invalid coins: duplicate objectId ${objectId}`);
    }
    seen.add(objectId);
    return { objectId, balance: parseCoinAmount(coin.balance, `${field}.balance`) };
  });
}

// Total balance across coin objects, as BigInt. An address balance is this
// indexed sum over its (possibly fragmented) Coin objects, not a single
// account field.
export function sumBalances(coins) {
  return validateCoins(coins).reduce((sum, coin) => sum + coin.balance, 0n);
}

// Select coin objects covering `amount` (base units, decimal string or
// BigInt). Coin objects fragment over time, so a payment often needs
// several inputs (later merged or split by the call). Selection is
// largest-first, which covers the amount with the fewest coins, with
// objectId ascending as the tie-break so the result is deterministic for
// a given set. Zero-balance coins are never selected.
// Returns { selected: [{ objectId, balance: BigInt }], total, change }
// with total/change BigInt and change = total - amount. Throws
// LayersRpcError if the coins cannot cover the amount.
export function selectCoins(coins, amount) {
  const target = parseCoinAmount(amount, "amount");
  const normalized = validateCoins(coins);
  if (target === 0n) {
    return { selected: [], total: 0n, change: 0n };
  }
  const sorted = normalized
    .filter((coin) => coin.balance > 0n)
    .sort((a, b) =>
      a.balance !== b.balance
        ? a.balance > b.balance
          ? -1
          : 1
        : a.objectId < b.objectId
          ? -1
          : 1,
    );
  const selected = [];
  let total = 0n;
  for (const coin of sorted) {
    if (total >= target) break;
    selected.push(coin);
    total += coin.balance;
  }
  if (total < target) {
    throw new LayersRpcError(
      `Insufficient coin balance: need ${target} base units, coins total ${total}`,
    );
  }
  return { selected, total, change: total - target };
}

// Format tLAY base units (8 decimals) as a decimal string. No floating point.
export function formatTLAY(baseUnits) {
  const value = typeof baseUnits === "bigint" ? baseUnits : parseU64(baseUnits, "amount");
  if (value < 0n) throw new LayersRpcError("Amount must not be negative");
  const decimals = LAYERS_TESTNET.nativeCoin.decimals;
  const scale = 10n ** BigInt(decimals);
  const whole = value / scale;
  const fraction = (value % scale).toString().padStart(decimals, "0").replace(/0+$/, "");
  return fraction ? `${whole}.${fraction}` : `${whole}`;
}

// ---------------------------------------------------------------------------
// Day 5: ed25519 signed transactions (provisional, testnet only).
//
// Canonical signing bytes v1, mirrored byte-for-byte from the Rust side
// (all integers little-endian):
//   domain "Layers::SignedTransaction::v1" (raw ASCII, no length prefix)
//   | network name: u32LE byte length + UTF-8 bytes
//   | sender: 32 bytes
//   | sequence: u64LE
//   | gas: u64LE
//   | payload: u32LE byte length + bytes
//   | object input count: u32LE
//   | per input, tag u8:
//       0 = owned:  objectId 32 + version u64LE + digest 32
//       1 = shared: objectId 32 + initialSharedVersion u64LE + mutable u8
// Length prefixes on the network name and payload keep field boundaries
// unambiguous: shifting bytes between adjacent fields changes the encoding.
// Provisional sender rule: sender IS the ed25519 public key bytes (no
// address derivation/hashing yet). Do not use these helpers with real keys
// or real funds; tLAY on layers-testnet-1 has no value.
// ---------------------------------------------------------------------------

export const SIGNING_DOMAIN = "Layers::SignedTransaction::v1";

function hexToBytes(hex) {
  const body = hex.slice(2);
  const bytes = new Uint8Array(body.length / 2);
  for (let i = 0; i < bytes.length; i++) {
    bytes[i] = parseInt(body.slice(i * 2, i * 2 + 2), 16);
  }
  return bytes;
}

function bytesToHex(bytes) {
  return "0x" + Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

// Caller-supplied u64 for signing: BigInt or non-negative safe integer,
// within u64. Decimal strings are rejected here (unlike wire parsing):
// signing inputs are constructed in code, so exact types are available.
function parseSigningU64(value, field) {
  let parsed;
  if (typeof value === "bigint") {
    parsed = value;
  } else if (typeof value === "number" && Number.isSafeInteger(value)) {
    parsed = BigInt(value);
  } else {
    throw new LayersRpcError(
      `Invalid ${field}: expected non-negative safe integer or BigInt within u64, got ${JSON.stringify(value)}`,
    );
  }
  if (parsed < 0n || parsed > MAX_U64) {
    throw new LayersRpcError(`Invalid ${field}: expected u64 in [0, ${MAX_U64}], got ${parsed}`);
  }
  return parsed;
}

// Payload: Uint8Array (Buffer included), or a 0x-prefixed even-length hex
// string ("0x" is the empty payload). Returns a defensive copy.
function parsePayload(payload) {
  if (payload instanceof Uint8Array) {
    return Uint8Array.from(payload);
  }
  if (typeof payload === "string" && /^0x(?:[0-9a-fA-F]{2})*$/.test(payload)) {
    return hexToBytes(payload.toLowerCase());
  }
  throw new LayersRpcError(
    `Invalid payload: expected Uint8Array or 0x-prefixed even-length hex string, got ${JSON.stringify(payload)}`,
  );
}

const TRANSACTION_FIELDS = ["networkName", "sender", "sequence", "gas", "payload", "objectInputs"];

// Validate and normalize transaction fields for signing. Unknown fields are
// rejected rather than silently left unsigned. Returns
// { networkName, sender, sequence: BigInt, gas: BigInt,
//   payload: Uint8Array, objectInputs } with sender/object ids lowercased
// and object inputs in validateObjectInputs shape (duplicate ids rejected).
export function validateTransactionFields(fields) {
  if (!fields || typeof fields !== "object" || Array.isArray(fields)) {
    throw new LayersRpcError(`Invalid transaction fields: expected object, got ${JSON.stringify(fields)}`);
  }
  assertOnlyKeys(fields, TRANSACTION_FIELDS, "transaction fields");
  const networkName = fields.networkName ?? LAYERS_TESTNET.network;
  if (typeof networkName !== "string" || networkName.length === 0) {
    throw new LayersRpcError(
      `Invalid networkName: expected non-empty string, got ${JSON.stringify(fields.networkName)}`,
    );
  }
  return {
    networkName,
    sender: assertAddress(fields.sender),
    sequence: parseSigningU64(fields.sequence, "sequence"),
    gas: parseSigningU64(fields.gas, "gas"),
    payload: parsePayload(fields.payload),
    objectInputs: validateObjectInputs(fields.objectInputs ?? []),
  };
}

function u32LE(value, field) {
  if (!Number.isSafeInteger(value) || value < 0 || value > 0xffffffff) {
    throw new LayersRpcError(`Invalid ${field}: length ${value} does not fit u32`);
  }
  return Uint8Array.of(value & 0xff, (value >>> 8) & 0xff, (value >>> 16) & 0xff, (value >>> 24) & 0xff);
}

function u64LE(value) {
  const bytes = new Uint8Array(8);
  let rest = value;
  for (let i = 0; i < 8; i++) {
    bytes[i] = Number(rest & 0xffn);
    rest >>= 8n;
  }
  return bytes;
}

// Build the canonical signing bytes v1 (layout above) for transaction
// fields { networkName = "layers-testnet-1", sender, sequence, gas,
// payload, objectInputs = [] }. Pure and deterministic: the same fields
// always produce the same bytes, matching the Rust encoder exactly.
export function buildSigningBytes(fields) {
  const tx = validateTransactionFields(fields);
  const networkBytes = new TextEncoder().encode(tx.networkName);
  const chunks = [
    new TextEncoder().encode(SIGNING_DOMAIN),
    u32LE(networkBytes.length, "networkName"),
    networkBytes,
    hexToBytes(tx.sender),
    u64LE(tx.sequence),
    u64LE(tx.gas),
    u32LE(tx.payload.length, "payload"),
    tx.payload,
    u32LE(tx.objectInputs.length, "objectInputs"),
  ];
  for (const input of tx.objectInputs) {
    if (input.kind === "owned") {
      chunks.push(
        Uint8Array.of(0),
        hexToBytes(input.objectId),
        u64LE(BigInt(input.version)),
        hexToBytes(input.digest),
      );
    } else {
      chunks.push(
        Uint8Array.of(1),
        hexToBytes(input.objectId),
        u64LE(BigInt(input.initialSharedVersion)),
        Uint8Array.of(input.mutable ? 1 : 0),
      );
    }
  }
  const total = chunks.reduce((sum, chunk) => sum + chunk.length, 0);
  const bytes = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    bytes.set(chunk, offset);
    offset += chunk.length;
  }
  return bytes;
}

function assertSignatureBytes(signature) {
  let bytes;
  if (signature instanceof Uint8Array) {
    bytes = Uint8Array.from(signature);
  } else if (typeof signature === "string" && /^0x[0-9a-fA-F]{128}$/.test(signature)) {
    bytes = hexToBytes(signature.toLowerCase());
  } else {
    throw new LayersRpcError("Invalid signature: expected 64-byte Uint8Array or 0x + 128 hex characters");
  }
  if (bytes.length !== 64) {
    throw new LayersRpcError(`Invalid signature: expected 64 bytes, got ${bytes.length}`);
  }
  return bytes;
}

// Assemble the signed-transaction result. sequence/gas stay BigInt and
// payload becomes 0x-hex, so the result is not JSON-serializable as-is;
// convert BigInts to decimal strings at any JSON boundary.
function finishSignedTransaction(tx, publicKey, signature) {
  return {
    networkName: tx.networkName,
    sender: tx.sender,
    sequence: tx.sequence,
    gas: tx.gas,
    payload: bytesToHex(tx.payload),
    objectInputs: tx.objectInputs,
    publicKey,
    signature: bytesToHex(assertSignatureBytes(signature)),
  };
}

// Reference ed25519 signer backed by node:crypto (Node only). `privateKey`
// is a node:crypto private KeyObject, or PKCS8 DER as a Uint8Array or
// 0x-prefixed hex string. The key is held only in this closure: it is
// never logged, serialized or stored by the SDK, and stays the caller's
// responsibility. Returns { publicKey: "0x<64 hex>", sign(bytes) } where
// sign returns the 64-byte signature as a Uint8Array. Under the
// provisional sender rule, publicKey is also the sender address.
export function createEd25519Signer(privateKey) {
  let keyObject;
  try {
    if (privateKey && typeof privateKey === "object" && privateKey.type === "private") {
      keyObject = privateKey;
    } else {
      let der;
      if (privateKey instanceof Uint8Array) {
        der = Buffer.from(privateKey);
      } else if (typeof privateKey === "string" && /^0x(?:[0-9a-fA-F]{2})+$/.test(privateKey)) {
        der = Buffer.from(hexToBytes(privateKey.toLowerCase()));
      } else {
        throw new LayersRpcError(
          "Invalid privateKey: expected node:crypto private KeyObject, PKCS8 DER Uint8Array, or 0x-hex PKCS8 DER",
        );
      }
      keyObject = createPrivateKey({ key: der, format: "der", type: "pkcs8" });
    }
  } catch (err) {
    if (err instanceof LayersRpcError) throw err;
    // Never echo key material in errors.
    throw new LayersRpcError("Invalid privateKey: could not load ed25519 private key");
  }
  if (keyObject.asymmetricKeyType !== "ed25519") {
    throw new LayersRpcError(
      `Invalid privateKey: expected ed25519 key, got ${JSON.stringify(keyObject.asymmetricKeyType)}`,
    );
  }
  // SPKI DER for ed25519 is a fixed 12-byte header + the 32 raw key bytes.
  const spki = createPublicKey(keyObject).export({ type: "spki", format: "der" });
  const publicKeyBytes = Uint8Array.from(spki.subarray(spki.length - 32));
  return Object.freeze({
    publicKey: bytesToHex(publicKeyBytes),
    sign(bytes) {
      if (!(bytes instanceof Uint8Array)) {
        throw new LayersRpcError("Invalid signing bytes: expected Uint8Array");
      }
      return Uint8Array.from(cryptoSign(null, bytes, keyObject));
    },
  });
}

// Sign transaction fields with a user-supplied signer:
// { publicKey?: "0x<64 hex>", sign(bytes) -> Uint8Array | 0x-hex |
//   Promise<...> }. If fields.sender is omitted it is derived from
// signer.publicKey; if both are present they must match (provisional
// sender rule). Async because external signers (hardware, remote) may be.
// Returns the normalized fields plus { publicKey, signature } as 0x-hex
// (publicKey is null when the signer does not expose one).
export async function signWithSigner(fields, signer) {
  if (!signer || typeof signer !== "object" || typeof signer.sign !== "function") {
    throw new LayersRpcError("Invalid signer: expected object with a sign(bytes) function");
  }
  const signerPublicKey =
    signer.publicKey === undefined || signer.publicKey === null
      ? null
      : assertAddress(signer.publicKey);
  const withSender =
    fields && typeof fields === "object" && !Array.isArray(fields) && fields.sender === undefined
      ? { ...fields, sender: signerPublicKey ?? undefined }
      : fields;
  const tx = validateTransactionFields(withSender);
  if (signerPublicKey !== null && tx.sender !== signerPublicKey) {
    throw new LayersRpcError(
      `Sender/key mismatch: sender ${tx.sender} does not equal signer public key ${signerPublicKey} (provisional sender rule)`,
    );
  }
  const signature = await signer.sign(buildSigningBytes(tx));
  return finishSignedTransaction(tx, signerPublicKey, signature);
}

// Sign transaction fields with an ed25519 private key (see
// createEd25519Signer for accepted forms). Synchronous node:crypto route.
// fields.sender may be omitted (derived from the key); if present it must
// equal the public key bytes. Returns normalized fields plus
// { publicKey, signature } as 0x-hex.
export function signTransaction(fields, privateKey) {
  const signer = createEd25519Signer(privateKey);
  const withSender =
    fields && typeof fields === "object" && !Array.isArray(fields) && fields.sender === undefined
      ? { ...fields, sender: signer.publicKey }
      : fields;
  const tx = validateTransactionFields(withSender);
  if (tx.sender !== signer.publicKey) {
    throw new LayersRpcError(
      `Sender/key mismatch: sender ${tx.sender} does not equal signer public key ${signer.publicKey} (provisional sender rule)`,
    );
  }
  return finishSignedTransaction(tx, signer.publicKey, signer.sign(buildSigningBytes(tx)));
}

// ---------------------------------------------------------------------------
// Day 5: dry-run / effects preview (Day 4 research improvement).
// No RPC endpoint exists yet (Day 12), so this pins the provisional wire
// shape: validateDryRunResult is a pure validator for a dry-run response,
// and LayersClient.dryRun/previewMoveCall exercise it against mocked RPC.
// A preview shows, before signing: which coin objects would fund the call,
// the object inputs with pinned versions, the expected created/mutated/
// deleted objects, and the decoded abort code (BigInt, decimal-string u64
// on the wire, exactly as in moveCall).
// ---------------------------------------------------------------------------

function validateEffectRefs(refs, field, { digestRequired }) {
  if (!Array.isArray(refs)) {
    throw new LayersRpcError(`Malformed ${field}: expected array, got ${JSON.stringify(refs)}`);
  }
  return refs.map((ref, index) => {
    const refField = `${field}[${index}]`;
    if (!ref || typeof ref !== "object" || Array.isArray(ref)) {
      throw new LayersRpcError(`Malformed ${refField}: expected object, got ${JSON.stringify(ref)}`);
    }
    assertOnlyKeys(ref, ["objectId", "version", "digest"], refField);
    if (digestRequired && ref.digest === undefined) {
      throw new LayersRpcError(`Malformed ${refField}.digest: required for ${field} objects`);
    }
    return {
      objectId: assertObjectId(ref.objectId, `${refField}.objectId`),
      version: parseVersion(ref.version, `${refField}.version`),
      digest: ref.digest === undefined ? null : assertObjectId(ref.digest, `${refField}.digest`),
    };
  });
}

// Validate a provisional dry-run response:
//   { success, gasUsed, abortCode? (failure only, decimal-string u64|null),
//     selectedCoinObjects: [{ objectId, balance: decimal-string u64 }],
//     objectInputs: [...validateObjectInputs shape],
//     expectedEffects: { created: [ref], mutated: [ref], deleted: [ref] } }
// where ref = { objectId, version, digest } (digest optional for deleted).
// Returns the normalized preview with BigInt balances/abortCode. An object
// appearing in two effect categories, duplicate coin ids, zero-balance
// selected coins and unknown fields are all rejected. Pass { maxGasUnits }
// to also bound gasUsed.
export function validateDryRunResult(result, { maxGasUnits } = {}) {
  if (!result || typeof result !== "object" || Array.isArray(result)) {
    throw new LayersRpcError(`Malformed dryRun result: expected object, got ${JSON.stringify(result)}`);
  }
  assertOnlyKeys(
    result,
    ["success", "gasUsed", "abortCode", "selectedCoinObjects", "objectInputs", "expectedEffects"],
    "dryRun result",
  );
  if (typeof result.success !== "boolean") {
    throw new LayersRpcError(
      `Malformed dryRun result.success: expected boolean, got ${JSON.stringify(result.success)}`,
    );
  }
  if (!Number.isSafeInteger(result.gasUsed) || result.gasUsed < 0) {
    throw new LayersRpcError(
      `Malformed dryRun result.gasUsed: expected non-negative integer, got ${JSON.stringify(result.gasUsed)}`,
    );
  }
  if (maxGasUnits !== undefined) {
    if (!Number.isSafeInteger(maxGasUnits) || maxGasUnits <= 0) {
      throw new LayersRpcError(
        `Invalid maxGasUnits: expected positive safe integer, got ${JSON.stringify(maxGasUnits)}`,
      );
    }
    if (result.gasUsed > maxGasUnits) {
      throw new LayersRpcError(
        `Malformed dryRun result.gasUsed: ${result.gasUsed} exceeds maxGasUnits ${maxGasUnits}`,
      );
    }
  }
  const hasAbortCode = Object.prototype.hasOwnProperty.call(result, "abortCode");
  if (result.success && hasAbortCode) {
    throw new LayersRpcError("Malformed dryRun result: abortCode present on success");
  }
  if (!result.success && !hasAbortCode) {
    throw new LayersRpcError("Malformed dryRun result: abortCode missing on failure");
  }
  const abortCode =
    result.success || result.abortCode === null
      ? null
      : parseDecimalStringU64(result.abortCode, "dryRun result.abortCode");

  if (!Array.isArray(result.selectedCoinObjects)) {
    throw new LayersRpcError(
      `Malformed dryRun result.selectedCoinObjects: expected array, got ${JSON.stringify(result.selectedCoinObjects)}`,
    );
  }
  if (result.selectedCoinObjects.length > MAX_OBJECT_INPUTS) {
    throw new LayersRpcError(
      `Malformed dryRun result.selectedCoinObjects: ${result.selectedCoinObjects.length} coins exceeds cap of ${MAX_OBJECT_INPUTS}`,
    );
  }
  const seenCoins = new Set();
  const selectedCoinObjects = result.selectedCoinObjects.map((coin, index) => {
    const field = `dryRun result.selectedCoinObjects[${index}]`;
    if (!coin || typeof coin !== "object" || Array.isArray(coin)) {
      throw new LayersRpcError(`Malformed ${field}: expected object, got ${JSON.stringify(coin)}`);
    }
    assertOnlyKeys(coin, ["objectId", "balance"], field);
    const objectId = assertObjectId(coin.objectId, `${field}.objectId`);
    if (seenCoins.has(objectId)) {
      throw new LayersRpcError(`Malformed dryRun result.selectedCoinObjects: duplicate objectId ${objectId}`);
    }
    seenCoins.add(objectId);
    const balance = parseDecimalStringU64(coin.balance, `${field}.balance`);
    if (balance === 0n) {
      throw new LayersRpcError(`Malformed ${field}.balance: selected coin must have balance > 0`);
    }
    return { objectId, balance };
  });

  if (result.objectInputs === undefined) {
    throw new LayersRpcError("Malformed dryRun result.objectInputs: required (use [] for none)");
  }
  const objectInputs = validateObjectInputs(result.objectInputs);

  const effects = result.expectedEffects;
  if (!effects || typeof effects !== "object" || Array.isArray(effects)) {
    throw new LayersRpcError(
      `Malformed dryRun result.expectedEffects: expected object, got ${JSON.stringify(effects)}`,
    );
  }
  assertOnlyKeys(effects, ["created", "mutated", "deleted"], "dryRun result.expectedEffects");
  const expectedEffects = {
    created: validateEffectRefs(effects.created, "dryRun result.expectedEffects.created", {
      digestRequired: true,
    }),
    mutated: validateEffectRefs(effects.mutated, "dryRun result.expectedEffects.mutated", {
      digestRequired: true,
    }),
    deleted: validateEffectRefs(effects.deleted, "dryRun result.expectedEffects.deleted", {
      digestRequired: false,
    }),
  };
  const seenEffects = new Set();
  for (const [category, refs] of Object.entries(expectedEffects)) {
    for (const ref of refs) {
      if (seenEffects.has(ref.objectId)) {
        throw new LayersRpcError(
          `Malformed dryRun result.expectedEffects: objectId ${ref.objectId} appears more than once (again in ${category})`,
        );
      }
      seenEffects.add(ref.objectId);
    }
  }

  return {
    success: result.success,
    gasUsed: result.gasUsed,
    selectedCoinObjects,
    objectInputs,
    expectedEffects,
    abortCode,
  };
}

export class LayersClient {
  constructor({ rpcUrl, network = LAYERS_TESTNET.network, fetchImpl = globalThis.fetch, timeoutMs = 10000 } = {}) {
    if (!rpcUrl || typeof rpcUrl !== "string") {
      throw new LayersRpcError("LayersClient requires an rpcUrl (no public Layers testnet RPC exists yet)");
    }
    if (typeof fetchImpl !== "function") {
      throw new LayersRpcError("LayersClient requires a fetch implementation (Node >= 18 provides one)");
    }
    this.rpcUrl = rpcUrl;
    this.network = network;
    this.fetchImpl = fetchImpl;
    this.timeoutMs = timeoutMs;
    this.nextId = 1;
  }

  async rpc(method, params = []) {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), this.timeoutMs);
    let response;
    try {
      response = await this.fetchImpl(this.rpcUrl, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ jsonrpc: "2.0", id: this.nextId++, method, params }),
        signal: controller.signal,
      });
    } catch (err) {
      const timedOut = err && err.name === "AbortError";
      throw new LayersRpcError(
        timedOut ? `RPC ${method} timed out after ${this.timeoutMs}ms` : `RPC ${method} failed: ${err.message}`,
      );
    } finally {
      clearTimeout(timer);
    }

    if (!response.ok) {
      throw new LayersRpcError(`RPC ${method} returned HTTP ${response.status}`, { httpStatus: response.status });
    }

    let payload;
    try {
      payload = await response.json();
    } catch {
      throw new LayersRpcError(`RPC ${method} returned non-JSON response`);
    }
    if (payload && payload.error) {
      throw new LayersRpcError(payload.error.message || `RPC ${method} error`, {
        code: payload.error.code ?? null,
        data: payload.error.data,
      });
    }
    if (!payload || !("result" in payload)) {
      throw new LayersRpcError(`RPC ${method} returned no result`);
    }
    return payload.result;
  }

  // Network name reported by the node, e.g. "layers-testnet-1".
  async networkId() {
    const result = await this.rpc("layers_network");
    if (typeof result !== "string" || result.length === 0) {
      throw new LayersRpcError(`Malformed network: expected non-empty string, got ${JSON.stringify(result)}`);
    }
    return result;
  }

  // Alias: Layers has no numeric EVM chain ID, so the chain identifier
  // is the network name string.
  async chainId() {
    return this.networkId();
  }

  // Refuse to talk to any network other than the expected testnet.
  async assertNetwork() {
    const actual = await this.networkId();
    if (actual !== this.network) {
      throw new LayersRpcError(
        `Wrong network: expected ${this.network} (testnet), node reports ${actual}. Refusing to continue.`,
      );
    }
    return actual;
  }

  // Latest block height as a Number (heights stay far below 2^53 on testnet).
  async blockHeight() {
    const height = parseU64(await this.rpc("layers_blockHeight"), "blockHeight");
    if (height > BigInt(Number.MAX_SAFE_INTEGER)) {
      throw new LayersRpcError(`Block height ${height} exceeds safe integer range`);
    }
    return Number(height);
  }

  // tLAY balance in base units (8 decimals) as BigInt. Under the object
  // model this is an indexed sum over the address's Coin objects (see
  // sumBalances/selectCoins), not a single account field.
  async balance(address) {
    const normalized = assertAddress(address);
    return parseU64(await this.rpc("layers_balance", [normalized]), "balance");
  }

  // Genesis/current validator set from the planned RPC surface (Day 12);
  // no public RPC exists yet. Returns [{ address, votingPower: BigInt }].
  async validators() {
    const result = await this.rpc("layers_validators");
    if (!Array.isArray(result) || result.length === 0) {
      throw new LayersRpcError(
        `Malformed validators: expected non-empty array, got ${JSON.stringify(result)}`,
      );
    }
    const seen = new Set();
    return result.map((entry, index) => {
      if (!entry || typeof entry !== "object" || Array.isArray(entry)) {
        throw new LayersRpcError(
          `Malformed validators[${index}]: expected object, got ${JSON.stringify(entry)}`,
        );
      }
      const address = assertAddress(entry.address);
      if (seen.has(address)) {
        throw new LayersRpcError(`Malformed validators: duplicate validator address ${address}`);
      }
      seen.add(address);
      const votingPower = parseU64(entry.votingPower, `validators[${index}].votingPower`);
      if (votingPower === 0n) {
        throw new LayersRpcError(`Malformed validators[${index}].votingPower: must be > 0`);
      }
      return { address, votingPower };
    });
  }

  // Block at a given height from the planned RPC surface (Day 12);
  // no public RPC exists yet.
  // Returns { height, hash, parentHash, proposer, timestamp: BigInt, txCount }.
  async block(height) {
    if (!Number.isSafeInteger(height) || height < 0) {
      throw new LayersRpcError(
        `Invalid block height: expected non-negative safe integer, got ${JSON.stringify(height)}`,
      );
    }
    const result = await this.rpc("layers_block", [height]);
    if (!result || typeof result !== "object" || Array.isArray(result)) {
      throw new LayersRpcError(`Malformed block: expected object, got ${JSON.stringify(result)}`);
    }
    const resultHeight = parseU64(result.height, "block.height");
    if (resultHeight !== BigInt(height)) {
      throw new LayersRpcError(
        `Malformed block: requested height ${height}, node returned height ${resultHeight}`,
      );
    }
    const txCount = parseU64(result.txCount, "block.txCount");
    if (txCount > BigInt(Number.MAX_SAFE_INTEGER)) {
      throw new LayersRpcError(`Block txCount ${txCount} exceeds safe integer range`);
    }
    return {
      height,
      hash: assertHash(result.hash),
      parentHash: assertHash(result.parentHash),
      proposer: assertAddress(result.proposer),
      timestamp: parseU64(result.timestamp, "block.timestamp"),
      txCount: Number(txCount),
    };
  }

  // Provisional, UNSIGNED Sui Move entry-function call.
  // Signing helpers exist (Day 5) but this method does not use them; there
  // is no Move VM embedded in the node yet (Day 9)
  // and no public RPC yet (Day 12), so this does NOT submit a real
  // transaction and must not be presented as doing so. It pins down the
  // client-side validation and response shape mirroring the Rust execution
  // boundary, against the provisional RPC method name "layers_moveCall".
  //
  // entryFunction: "0x<64 hex>::module::function", or
  // { address, module, function } (either as entryFunction or inline).
  // args: array of JSON values, passed through unencoded for now; the
  // Move argument encoding is not defined yet.
  // objectInputs: owned/shared object references the call touches, see
  // validateObjectInputs. Defaults to []; always sent in the RPC params
  // so the provisional wire shape is explicit.
  // Returns { success, gasUsed, abortCode }.
  //
  // BREAKING CHANGE (Day 4): abortCode is now a BigInt (or null), not a
  // Number. On the wire it is a decimal-string u64, because Move abort
  // codes are u64 and a JSON number loses precision above 2^53. Callers
  // comparing against a number must switch to BigInt literals (3n).
  async moveCall({
    sender,
    entryFunction,
    address,
    module,
    function: fn,
    args = [],
    objectInputs = [],
    maxGasUnits,
  } = {}) {
    const normalizedSender = assertAddress(sender);
    const normalizedEntryFunction = formatEntryFunctionId(
      entryFunction ?? { address, module, function: fn },
    );
    if (!Array.isArray(args)) {
      throw new LayersRpcError(`Invalid moveCall args: expected array, got ${JSON.stringify(args)}`);
    }
    const normalizedObjectInputs = validateObjectInputs(objectInputs);
    if (!Number.isSafeInteger(maxGasUnits) || maxGasUnits <= 0) {
      throw new LayersRpcError(
        `Invalid maxGasUnits: expected positive safe integer, got ${JSON.stringify(maxGasUnits)}`,
      );
    }

    const result = await this.rpc("layers_moveCall", {
      sender: normalizedSender,
      entryFunction: normalizedEntryFunction,
      args,
      objectInputs: normalizedObjectInputs,
      maxGasUnits,
    });

    if (!result || typeof result !== "object" || Array.isArray(result)) {
      throw new LayersRpcError(`Malformed moveCall result: expected object, got ${JSON.stringify(result)}`);
    }
    if (typeof result.success !== "boolean") {
      throw new LayersRpcError(
        `Malformed moveCall result.success: expected boolean, got ${JSON.stringify(result.success)}`,
      );
    }
    if (!Number.isSafeInteger(result.gasUsed) || result.gasUsed < 0) {
      throw new LayersRpcError(
        `Malformed moveCall result.gasUsed: expected non-negative integer, got ${JSON.stringify(result.gasUsed)}`,
      );
    }
    if (result.gasUsed > maxGasUnits) {
      throw new LayersRpcError(
        `Malformed moveCall result.gasUsed: ${result.gasUsed} exceeds maxGasUnits ${maxGasUnits}`,
      );
    }
    // Wire shape: abortCode is present only on failure, as a decimal-string
    // u64 or null (unknown code). A JSON number is rejected outright: it
    // cannot represent u64 codes above 2^53 exactly. See the breaking-change
    // note above; the returned abortCode is a BigInt or null.
    const hasAbortCode = Object.prototype.hasOwnProperty.call(result, "abortCode");
    if (result.success && hasAbortCode) {
      throw new LayersRpcError("Malformed moveCall result: abortCode present on success");
    }
    if (!result.success && !hasAbortCode) {
      throw new LayersRpcError("Malformed moveCall result: abortCode missing on failure");
    }
    const abortCode =
      result.success || result.abortCode === null
        ? null
        : parseDecimalStringU64(result.abortCode, "moveCall result.abortCode");
    return {
      success: result.success,
      gasUsed: result.gasUsed,
      abortCode,
    };
  }

  // Provisional dry-run preview of a Move call (Day 5, from Day 4
  // research). Same inputs as moveCall; against the provisional RPC method
  // "layers_dryRun" (no public RPC yet, Day 12; mocked in tests). Nothing
  // is signed or submitted: the point is to show the caller, before
  // signing, the selected coin objects, object inputs with versions, and
  // expected created/mutated/deleted objects. Returns the validated
  // preview from validateDryRunResult, abortCode as BigInt|null.
  async dryRun({
    sender,
    entryFunction,
    address,
    module,
    function: fn,
    args = [],
    objectInputs = [],
    maxGasUnits,
  } = {}) {
    const normalizedSender = assertAddress(sender);
    const normalizedEntryFunction = formatEntryFunctionId(
      entryFunction ?? { address, module, function: fn },
    );
    if (!Array.isArray(args)) {
      throw new LayersRpcError(`Invalid dryRun args: expected array, got ${JSON.stringify(args)}`);
    }
    const normalizedObjectInputs = validateObjectInputs(objectInputs);
    if (!Number.isSafeInteger(maxGasUnits) || maxGasUnits <= 0) {
      throw new LayersRpcError(
        `Invalid maxGasUnits: expected positive safe integer, got ${JSON.stringify(maxGasUnits)}`,
      );
    }
    const result = await this.rpc("layers_dryRun", {
      sender: normalizedSender,
      entryFunction: normalizedEntryFunction,
      args,
      objectInputs: normalizedObjectInputs,
      maxGasUnits,
    });
    return validateDryRunResult(result, { maxGasUnits });
  }

  // Alias for dryRun(): preview a Move call's effects before signing.
  async previewMoveCall(input) {
    return this.dryRun(input);
  }
}
