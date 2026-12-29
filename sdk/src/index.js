// Layers SDK — Day 1
// Dependency-free JSON-RPC client for the Layers testnet.
// Layers is a Rust Layer 1 with Move contracts. There is no EVM chain ID:
// the network is identified by name, e.g. "layers-testnet-1".
// Testnet prototype only. This client never holds keys and never signs.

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

  // tLAY balance in base units (8 decimals) as BigInt.
  async balance(address) {
    const normalized = assertAddress(address);
    return parseU64(await this.rpc("layers_balance", [normalized]), "balance");
  }
}
