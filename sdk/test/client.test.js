import { test } from "node:test";
import assert from "node:assert/strict";
import {
  LAYERS_TESTNET,
  LayersClient,
  LayersRpcError,
  isValidAddress,
  isValidHash,
  formatTLAY,
  validateEntryFunctionId,
  formatEntryFunctionId,
  validateObjectInputs,
  selectCoins,
  sumBalances,
  MAX_OBJECT_INPUTS,
  MAX_U64,
} from "../src/index.js";

const RPC_URL = "http://127.0.0.1:8080/rpc";
const ADDRESS = "0x" + "ab".repeat(32); // 32-byte Move address

// Mocked fetch: records requests, returns a canned JSON-RPC payload.
// No network is touched in any test.
function mockFetch(resultOrHandler) {
  const calls = [];
  const fetchImpl = async (url, options) => {
    const request = JSON.parse(options.body);
    calls.push({ url, request });
    const payload =
      typeof resultOrHandler === "function"
        ? resultOrHandler(request)
        : { jsonrpc: "2.0", id: request.id, result: resultOrHandler };
    return {
      ok: payload.__httpStatus ? payload.__httpStatus < 400 : true,
      status: payload.__httpStatus ?? 200,
      json: async () => payload,
    };
  };
  return { fetchImpl, calls };
}

test("provisional testnet config is layers-testnet-1 / tLAY / 8 decimals", () => {
  assert.equal(LAYERS_TESTNET.network, "layers-testnet-1");
  assert.equal(LAYERS_TESTNET.nativeCoin.symbol, "tLAY");
  assert.equal(LAYERS_TESTNET.nativeCoin.decimals, 8);
  assert.equal(LAYERS_TESTNET.testnet, true);
  assert.equal(LAYERS_TESTNET.provisional, true);
  assert.equal(LAYERS_TESTNET.rpcUrl, null);
});

test("networkId() calls layers_network and returns the network name", async () => {
  const { fetchImpl, calls } = mockFetch("layers-testnet-1");
  const client = new LayersClient({ rpcUrl: RPC_URL, fetchImpl });
  assert.equal(await client.networkId(), "layers-testnet-1");
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, RPC_URL);
  assert.equal(calls[0].request.method, "layers_network");
  assert.deepEqual(calls[0].request.params, []);
  assert.equal(calls[0].request.jsonrpc, "2.0");
});

test("chainId() is the network name string, not a numeric EVM id", async () => {
  const { fetchImpl } = mockFetch("layers-testnet-1");
  const client = new LayersClient({ rpcUrl: RPC_URL, fetchImpl });
  const id = await client.chainId();
  assert.equal(typeof id, "string");
  assert.equal(id, "layers-testnet-1");
});

test("assertNetwork() passes on layers-testnet-1 and refuses another network", async () => {
  const good = new LayersClient({ rpcUrl: RPC_URL, fetchImpl: mockFetch("layers-testnet-1").fetchImpl });
  assert.equal(await good.assertNetwork(), "layers-testnet-1");

  const bad = new LayersClient({ rpcUrl: RPC_URL, fetchImpl: mockFetch("layers-mainnet-1").fetchImpl });
  await assert.rejects(() => bad.assertNetwork(), LayersRpcError);
});

test("blockHeight() parses a string u64 and a number", async () => {
  const fromString = new LayersClient({ rpcUrl: RPC_URL, fetchImpl: mockFetch("12345").fetchImpl });
  assert.equal(await fromString.blockHeight(), 12345);

  const { fetchImpl, calls } = mockFetch(678);
  const fromNumber = new LayersClient({ rpcUrl: RPC_URL, fetchImpl });
  assert.equal(await fromNumber.blockHeight(), 678);
  assert.equal(calls[0].request.method, "layers_blockHeight");
});

test("balance() returns tLAY base units as BigInt and sends normalized address", async () => {
  const { fetchImpl, calls } = mockFetch("150000000"); // 1.5 tLAY at 8 decimals
  const client = new LayersClient({ rpcUrl: RPC_URL, fetchImpl });
  const balance = await client.balance("0x" + "AB".repeat(32));
  assert.equal(balance, 150000000n);
  assert.equal(calls[0].request.method, "layers_balance");
  assert.deepEqual(calls[0].request.params, [ADDRESS]);
});

test("address validation accepts only 0x + 64 hex characters", async () => {
  assert.equal(isValidAddress(ADDRESS), true);
  assert.equal(isValidAddress("0x" + "ab".repeat(20)), false); // 20-byte EVM-style: rejected
  assert.equal(isValidAddress("ab".repeat(32)), false); // missing 0x
  assert.equal(isValidAddress("0x" + "zz".repeat(32)), false);
  assert.equal(isValidAddress(null), false);

  const { fetchImpl, calls } = mockFetch("0");
  const client = new LayersClient({ rpcUrl: RPC_URL, fetchImpl });
  await assert.rejects(() => client.balance("0x1234"), LayersRpcError);
  assert.equal(calls.length, 0); // rejected before any network call
});

test("JSON-RPC errors surface as LayersRpcError with code", async () => {
  const { fetchImpl } = mockFetch((req) => ({
    jsonrpc: "2.0",
    id: req.id,
    error: { code: -32601, message: "method not found" },
  }));
  const client = new LayersClient({ rpcUrl: RPC_URL, fetchImpl });
  await assert.rejects(
    () => client.blockHeight(),
    (err) => err instanceof LayersRpcError && err.code === -32601,
  );
});

test("HTTP errors surface as LayersRpcError with httpStatus", async () => {
  const { fetchImpl } = mockFetch(() => ({ __httpStatus: 503 }));
  const client = new LayersClient({ rpcUrl: RPC_URL, fetchImpl });
  await assert.rejects(
    () => client.networkId(),
    (err) => err instanceof LayersRpcError && err.httpStatus === 503,
  );
});

test("malformed results are rejected", async () => {
  const badHeight = new LayersClient({ rpcUrl: RPC_URL, fetchImpl: mockFetch("-5").fetchImpl });
  await assert.rejects(() => badHeight.blockHeight(), LayersRpcError);

  const badBalance = new LayersClient({ rpcUrl: RPC_URL, fetchImpl: mockFetch("1.5").fetchImpl });
  await assert.rejects(() => badBalance.balance(ADDRESS), LayersRpcError);

  const badNetwork = new LayersClient({ rpcUrl: RPC_URL, fetchImpl: mockFetch(43114).fetchImpl });
  await assert.rejects(() => badNetwork.networkId(), LayersRpcError);
});

test("formatTLAY formats 8-decimal base units without floating point", () => {
  assert.equal(formatTLAY(0n), "0");
  assert.equal(formatTLAY(100000000n), "1");
  assert.equal(formatTLAY(150000000n), "1.5");
  assert.equal(formatTLAY(1n), "0.00000001");
  assert.equal(formatTLAY("123456789"), "1.23456789");
});

test("constructor requires rpcUrl", () => {
  assert.throws(() => new LayersClient({}), LayersRpcError);
  assert.throws(() => new LayersClient(), LayersRpcError);
});

// Day 2: validators()/block() target the planned RPC surface (Day 12);
// no public RPC exists yet, so these run against mocked fetch only.
const VALIDATOR_ADDRESSES = ["11", "22", "33", "44", "55"].map((pair) => "0x" + pair.repeat(32));

test("validators() returns the 5-validator set with voting power as BigInt", async () => {
  const { fetchImpl, calls } = mockFetch(
    VALIDATOR_ADDRESSES.map((address) => ({ address, votingPower: "20" })),
  );
  const client = new LayersClient({ rpcUrl: RPC_URL, fetchImpl });
  const validators = await client.validators();
  assert.deepEqual(
    validators,
    VALIDATOR_ADDRESSES.map((address) => ({ address, votingPower: 20n })),
  );
  assert.equal(calls[0].request.method, "layers_validators");
  assert.deepEqual(calls[0].request.params, []);
});

test("validators() rejects duplicate, zero-power, empty and malformed sets", async () => {
  const cases = [
    // duplicate address (case-insensitive)
    [
      { address: VALIDATOR_ADDRESSES[0], votingPower: 20 },
      { address: VALIDATOR_ADDRESSES[0].toUpperCase().replace("0X", "0x"), votingPower: 20 },
    ],
    [{ address: VALIDATOR_ADDRESSES[0], votingPower: 0 }], // zero voting power
    [], // empty set
    "not-an-array",
    [{ address: "0x1234", votingPower: 20 }], // malformed address
    [{ address: VALIDATOR_ADDRESSES[0], votingPower: "-1" }], // malformed voting power
    [null],
  ];
  for (const result of cases) {
    const client = new LayersClient({ rpcUrl: RPC_URL, fetchImpl: mockFetch(result).fetchImpl });
    await assert.rejects(() => client.validators(), LayersRpcError);
  }
});

const BLOCK = {
  height: "7",
  hash: "0x" + "CD".repeat(32),
  parentHash: "0x" + "ef".repeat(32),
  proposer: "0x" + "AB".repeat(32),
  timestamp: "1700000000",
  txCount: "3",
};

test("block() returns a validated, normalized block", async () => {
  const { fetchImpl, calls } = mockFetch(BLOCK);
  const client = new LayersClient({ rpcUrl: RPC_URL, fetchImpl });
  assert.deepEqual(await client.block(7), {
    height: 7,
    hash: "0x" + "cd".repeat(32),
    parentHash: "0x" + "ef".repeat(32),
    proposer: ADDRESS,
    timestamp: 1700000000n,
    txCount: 3,
  });
  assert.equal(calls[0].request.method, "layers_block");
  assert.deepEqual(calls[0].request.params, [7]);
  assert.equal(isValidHash(BLOCK.hash), true);
  assert.equal(isValidHash("0x1234"), false);
});

test("block() rejects height mismatch and malformed hash", async () => {
  const mismatch = new LayersClient({
    rpcUrl: RPC_URL,
    fetchImpl: mockFetch({ ...BLOCK, height: 8 }).fetchImpl,
  });
  await assert.rejects(() => mismatch.block(7), LayersRpcError);

  const badHash = new LayersClient({
    rpcUrl: RPC_URL,
    fetchImpl: mockFetch({ ...BLOCK, hash: "0x1234" }).fetchImpl,
  });
  await assert.rejects(() => badHash.block(7), LayersRpcError);

  const badParent = new LayersClient({
    rpcUrl: RPC_URL,
    fetchImpl: mockFetch({ ...BLOCK, parentHash: null }).fetchImpl,
  });
  await assert.rejects(() => badParent.block(7), LayersRpcError);
});

test("block() rejects an invalid height argument before any network call", async () => {
  const { fetchImpl, calls } = mockFetch(BLOCK);
  const client = new LayersClient({ rpcUrl: RPC_URL, fetchImpl });
  for (const height of [-1, 1.5, "7", Number.MAX_SAFE_INTEGER + 1, NaN, null]) {
    await assert.rejects(() => client.block(height), LayersRpcError);
  }
  assert.equal(calls.length, 0); // rejected before any network call
});

// Day 3/4: Move entry-function ids and the provisional, unsigned moveCall.
// No signing yet, no VM in the node (Day 9), no public RPC (Day 12):
// mocked fetch only, and moveCall does not submit a real transaction.
// Day 4 (Sui switch): objectInputs, and abortCode as decimal-string u64
// on the wire returned as BigInt (breaking: was Number).
const ENTRY_FUNCTION = `${ADDRESS}::coin::transfer`;

test("validateEntryFunctionId accepts string and object forms and normalizes", () => {
  assert.deepEqual(validateEntryFunctionId(`${"0x" + "AB".repeat(32)}::coin::transfer`), {
    address: ADDRESS,
    module: "coin",
    function: "transfer",
  });
  assert.deepEqual(
    validateEntryFunctionId({ address: "0x" + "AB".repeat(32), module: "_agent_account2", function: "spend" }),
    { address: ADDRESS, module: "_agent_account2", function: "spend" },
  );
});

test("validateEntryFunctionId rejects bad addresses and identifiers", () => {
  const bad = [
    "0x1234::coin::transfer", // short address
    `${ADDRESS}::9coin::transfer`, // identifier starting with a digit
    `${ADDRESS}::coin::transfer-now`, // hyphen in identifier
    `${ADDRESS}::::transfer`, // empty module
    `${ADDRESS}::coin::`, // empty function
    `${ADDRESS}::coin`, // missing function
    `${ADDRESS}::coin::transfer::extra`, // extra segment
    { address: ADDRESS, module: "coin", function: "transfer now" },
    { address: ADDRESS, module: "", function: "transfer" },
    { module: "coin", function: "transfer" }, // missing address
    null,
    42,
  ];
  for (const entryFunction of bad) {
    assert.throws(() => validateEntryFunctionId(entryFunction), LayersRpcError);
  }
});

test("formatEntryFunctionId formats as 0x<64 hex>::module::function", () => {
  assert.equal(
    formatEntryFunctionId({ address: "0x" + "AB".repeat(32), module: "coin", function: "transfer" }),
    ENTRY_FUNCTION,
  );
  assert.equal(formatEntryFunctionId(ENTRY_FUNCTION), ENTRY_FUNCTION);
  assert.throws(() => formatEntryFunctionId("coin::transfer"), LayersRpcError);
});

test("moveCall sends a structured params object and returns the validated result", async () => {
  const { fetchImpl, calls } = mockFetch({ success: true, gasUsed: 42 });
  const client = new LayersClient({ rpcUrl: RPC_URL, fetchImpl });
  const result = await client.moveCall({
    sender: "0x" + "AB".repeat(32),
    entryFunction: { address: ADDRESS, module: "coin", function: "transfer" },
    args: [ADDRESS, "100000000"],
    maxGasUnits: 1000,
  });
  assert.deepEqual(result, { success: true, gasUsed: 42, abortCode: null });
  assert.equal(calls.length, 1);
  assert.equal(calls[0].request.method, "layers_moveCall");
  assert.deepEqual(calls[0].request.params, {
    sender: ADDRESS,
    entryFunction: ENTRY_FUNCTION,
    args: [ADDRESS, "100000000"],
    objectInputs: [],
    maxGasUnits: 1000,
  });

  // Inline { address, module, function }, default args, failure with abort
  // code as a decimal string on the wire, returned as BigInt.
  const failing = new LayersClient({
    rpcUrl: RPC_URL,
    fetchImpl: mockFetch({ success: false, gasUsed: 7, abortCode: "3" }).fetchImpl,
  });
  assert.deepEqual(
    await failing.moveCall({ sender: ADDRESS, address: ADDRESS, module: "coin", function: "transfer", maxGasUnits: 10 }),
    { success: false, gasUsed: 7, abortCode: 3n },
  );
});

test("moveCall rejects invalid inputs before any network call", async () => {
  const { fetchImpl, calls } = mockFetch({ success: true, gasUsed: 1 });
  const client = new LayersClient({ rpcUrl: RPC_URL, fetchImpl });
  const valid = { sender: ADDRESS, entryFunction: ENTRY_FUNCTION, maxGasUnits: 100 };
  for (const input of [
    { ...valid, sender: "0x1234" },
    { ...valid, entryFunction: `${ADDRESS}::coin::9bad` },
    { ...valid, args: "not-an-array" },
    { ...valid, maxGasUnits: 0 },
    { ...valid, maxGasUnits: -5 },
    { ...valid, maxGasUnits: 1.5 },
    { ...valid, maxGasUnits: "100" },
    { sender: ADDRESS, entryFunction: ENTRY_FUNCTION }, // missing maxGasUnits
    undefined,
  ]) {
    await assert.rejects(() => client.moveCall(input), LayersRpcError);
  }
  assert.equal(calls.length, 0);
});

test("moveCall rejects malformed responses", async () => {
  const input = { sender: ADDRESS, entryFunction: ENTRY_FUNCTION, maxGasUnits: 100 };
  for (const result of [
    "ok",
    null,
    { gasUsed: 1 }, // missing success
    { success: "true", gasUsed: 1 },
    { success: true }, // missing gasUsed
    { success: true, gasUsed: -1 },
    { success: true, gasUsed: 1.5 },
    { success: true, gasUsed: "42" },
    { success: true, gasUsed: 1, abortCode: "3" }, // abortCode on success
    { success: true, gasUsed: 1, abortCode: null }, // abortCode present on success
    { success: false, gasUsed: 1 }, // abortCode missing on failure
    { success: false, gasUsed: 1, abortCode: 3 }, // JSON number: rejected, u64 must be a string
    { success: false, gasUsed: 1, abortCode: -1 },
    { success: false, gasUsed: 1, abortCode: "-1" }, // negative
    { success: false, gasUsed: 1, abortCode: "3.5" }, // float
    { success: false, gasUsed: 1, abortCode: "0x3" }, // hex, not decimal
    { success: false, gasUsed: 1, abortCode: "03" }, // leading zero, non-canonical
    { success: false, gasUsed: 1, abortCode: "" },
    { success: false, gasUsed: 1, abortCode: "18446744073709551616" }, // 2^64, above u64 max
  ]) {
    const client = new LayersClient({ rpcUrl: RPC_URL, fetchImpl: mockFetch(result).fetchImpl });
    await assert.rejects(() => client.moveCall(input), LayersRpcError);
  }
  // Failure with abortCode null (unknown code) is well-formed.
  const unknown = new LayersClient({
    rpcUrl: RPC_URL,
    fetchImpl: mockFetch({ success: false, gasUsed: 100, abortCode: null }).fetchImpl,
  });
  assert.deepEqual(await unknown.moveCall(input), { success: false, gasUsed: 100, abortCode: null });
});

test("moveCall rejects gasUsed above maxGasUnits, accepts gasUsed equal to it", async () => {
  const input = { sender: ADDRESS, entryFunction: ENTRY_FUNCTION, maxGasUnits: 100 };
  const over = new LayersClient({
    rpcUrl: RPC_URL,
    fetchImpl: mockFetch({ success: true, gasUsed: 101 }).fetchImpl,
  });
  await assert.rejects(() => over.moveCall(input), LayersRpcError);

  const atCap = new LayersClient({
    rpcUrl: RPC_URL,
    fetchImpl: mockFetch({ success: true, gasUsed: 100 }).fetchImpl,
  });
  assert.deepEqual(await atCap.moveCall(input), { success: true, gasUsed: 100, abortCode: null });
});

test("moveCall returns abort codes above 2^53 exactly, up to u64 max", async () => {
  const input = { sender: ADDRESS, entryFunction: ENTRY_FUNCTION, maxGasUnits: 100 };
  // 2^53 + 1: not representable as a JSON number, exact as decimal string.
  const aboveSafe = new LayersClient({
    rpcUrl: RPC_URL,
    fetchImpl: mockFetch({ success: false, gasUsed: 1, abortCode: "9007199254740993" }).fetchImpl,
  });
  const result = await aboveSafe.moveCall(input);
  assert.equal(typeof result.abortCode, "bigint");
  assert.equal(result.abortCode, 9007199254740993n);

  const atMax = new LayersClient({
    rpcUrl: RPC_URL,
    fetchImpl: mockFetch({ success: false, gasUsed: 1, abortCode: MAX_U64.toString() }).fetchImpl,
  });
  assert.equal((await atMax.moveCall(input)).abortCode, MAX_U64);
});

// Day 4: Sui Move object inputs. Owned objects pin version+digest; shared
// objects carry initialSharedVersion and a mutable flag instead.
const OBJECT_ID = "0x" + "11".repeat(32);
const OBJECT_ID_2 = "0x" + "22".repeat(32);
const DIGEST = "0x" + "cd".repeat(32);

test("validateObjectInputs normalizes owned and shared inputs", () => {
  assert.deepEqual(validateObjectInputs(), []);
  assert.deepEqual(
    validateObjectInputs([
      { kind: "owned", objectId: "0x" + "11".repeat(32).toUpperCase(), version: 5, digest: "0x" + "CD".repeat(32) },
      { kind: "shared", objectId: OBJECT_ID_2, initialSharedVersion: "2", mutable: true },
      { kind: "shared", objectId: "0x" + "33".repeat(32), initialSharedVersion: 1, mutable: false },
    ]),
    [
      { kind: "owned", objectId: OBJECT_ID, version: "5", digest: DIGEST },
      { kind: "shared", objectId: OBJECT_ID_2, initialSharedVersion: "2", mutable: true },
      { kind: "shared", objectId: "0x" + "33".repeat(32), initialSharedVersion: "1", mutable: false },
    ],
  );
});

test("validateObjectInputs rejects malformed, duplicate and excess inputs", () => {
  const owned = { kind: "owned", objectId: OBJECT_ID, version: "5", digest: DIGEST };
  const shared = { kind: "shared", objectId: OBJECT_ID_2, initialSharedVersion: "2", mutable: true };
  const bad = [
    "not-an-array",
    [null],
    [{ objectId: OBJECT_ID, version: "5", digest: DIGEST }], // missing kind
    [{ ...owned, kind: "immutable" }],
    [{ ...owned, objectId: "0x1234" }],
    [{ ...owned, digest: "0x1234" }],
    [{ kind: "owned", objectId: OBJECT_ID, version: "5" }], // missing digest
    [{ ...owned, version: 0 }],
    [{ ...owned, version: "0" }],
    [{ ...owned, version: -1 }],
    [{ ...owned, version: 1.5 }],
    [{ ...owned, version: "1.5" }],
    [{ ...owned, version: "05" }], // leading zero
    [{ ...owned, version: Number.MAX_SAFE_INTEGER + 1 }], // unsafe number
    [{ ...owned, version: "18446744073709551616" }], // above u64 max
    [{ ...owned, mutable: true }], // owned takes no mutable flag
    [{ ...shared, mutable: "yes" }],
    [{ kind: "shared", objectId: OBJECT_ID_2, initialSharedVersion: "2" }], // missing mutable
    [{ ...shared, version: "5", digest: DIGEST }], // shared pins no version/digest
    [{ ...shared, initialSharedVersion: 0 }],
    [owned, { ...shared, objectId: OBJECT_ID.toUpperCase().replace("0X", "0x") }], // duplicate id
    Array.from({ length: MAX_OBJECT_INPUTS + 1 }, (_, i) => ({
      kind: "shared",
      objectId: "0x" + i.toString(16).padStart(64, "0"),
      initialSharedVersion: "1",
      mutable: false,
    })),
  ];
  for (const inputs of bad) {
    assert.throws(() => validateObjectInputs(inputs), LayersRpcError);
  }
});

test("moveCall sends normalized objectInputs and rejects bad ones before any network call", async () => {
  const { fetchImpl, calls } = mockFetch({ success: true, gasUsed: 9 });
  const client = new LayersClient({ rpcUrl: RPC_URL, fetchImpl });
  await client.moveCall({
    sender: ADDRESS,
    entryFunction: ENTRY_FUNCTION,
    objectInputs: [
      { kind: "owned", objectId: OBJECT_ID, version: 5, digest: DIGEST },
      { kind: "shared", objectId: OBJECT_ID_2, initialSharedVersion: "2", mutable: true },
    ],
    maxGasUnits: 100,
  });
  assert.deepEqual(calls[0].request.params.objectInputs, [
    { kind: "owned", objectId: OBJECT_ID, version: "5", digest: DIGEST },
    { kind: "shared", objectId: OBJECT_ID_2, initialSharedVersion: "2", mutable: true },
  ]);

  await assert.rejects(
    () =>
      client.moveCall({
        sender: ADDRESS,
        entryFunction: ENTRY_FUNCTION,
        objectInputs: [{ kind: "owned", objectId: OBJECT_ID, version: "5", digest: "0x1234" }],
        maxGasUnits: 100,
      }),
    LayersRpcError,
  );
  assert.equal(calls.length, 1); // bad input rejected before any network call
});

// Day 4: coin-object selection. Balances fragment across Coin objects;
// selection is largest-first (fewest coins), deterministic on ties.
function coin(idByte, balance) {
  return { objectId: "0x" + idByte.repeat(32), balance };
}

test("sumBalances sums fragmented coin objects as BigInt", () => {
  assert.equal(sumBalances([]), 0n);
  assert.equal(sumBalances([coin("11", "100"), coin("22", 50n), coin("33", "1")]), 151n);
  assert.throws(() => sumBalances([coin("11", "100"), coin("11", "1")]), LayersRpcError);
  assert.throws(() => sumBalances([coin("11", "-5")]), LayersRpcError);
  assert.throws(() => sumBalances("not-an-array"), LayersRpcError);
});

test("selectCoins picks fewest coins, largest first, with change", () => {
  // Fragmented wallet: many small coins plus one large. Paying 120 needs
  // only the 100 + 50 coins, not the small fragments.
  const coins = [coin("11", "10"), coin("22", "10"), coin("33", "10"), coin("44", "100"), coin("55", "50")];
  const { selected, total, change } = selectCoins(coins, "120");
  assert.deepEqual(selected, [
    { objectId: "0x" + "44".repeat(32), balance: 100n },
    { objectId: "0x" + "55".repeat(32), balance: 50n },
  ]);
  assert.equal(total, 150n);
  assert.equal(change, 30n);

  // Exact cover from fragments, BigInt amount, zero-balance coin ignored.
  const exact = selectCoins([coin("11", 0n), coin("22", "30"), coin("33", "70")], 100n);
  assert.deepEqual(
    exact.selected.map((c) => c.balance),
    [70n, 30n],
  );
  assert.equal(exact.change, 0n);

  // Zero amount selects nothing.
  assert.deepEqual(selectCoins(coins, "0"), { selected: [], total: 0n, change: 0n });
});

test("selectCoins breaks balance ties by objectId for determinism", () => {
  const coins = [coin("ff", "50"), coin("11", "50"), coin("88", "50")];
  const { selected } = selectCoins(coins, "50");
  assert.deepEqual(selected, [{ objectId: "0x" + "11".repeat(32), balance: 50n }]);
  // Same set in a different input order selects the same coins.
  assert.deepEqual(selectCoins([...coins].reverse(), "100").selected, selectCoins(coins, "100").selected);
});

test("selectCoins throws on insufficient funds and invalid inputs", () => {
  assert.throws(() => selectCoins([coin("11", "10")], "11"), LayersRpcError);
  assert.throws(() => selectCoins([], "1"), LayersRpcError);
  assert.throws(() => selectCoins([coin("11", "10")], "-1"), LayersRpcError);
  assert.throws(() => selectCoins([coin("11", "10")], "1.5"), LayersRpcError);
  assert.throws(() => selectCoins([coin("11", "10"), coin("11", "10")], "5"), LayersRpcError);
  assert.throws(() => selectCoins([{ objectId: "0x1234", balance: "10" }], "5"), LayersRpcError);
  assert.throws(() => selectCoins([coin("11", "18446744073709551616")], "5"), LayersRpcError);
});
