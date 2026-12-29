#!/usr/bin/env python3
"""Health check for a future Layers RPC endpoint (stdlib only).

Day 1 status: layers-node does not serve RPC yet. This checker defines the
expected contract for when RPC lands (roadmap Day 12): a JSON-RPC 2.0 POST
to method `layers_status` returning a result object like:

    {"network": "layers-testnet-1", "version": "0.1.0", "block_height": 0}

Exit codes: 0 healthy, 1 unreachable / RPC error / network mismatch,
2 bad arguments. It never sends keys and is read-only.
"""

import argparse
import json
import sys
import urllib.error
import urllib.request


def check(url: str, expected_network: str, method: str, timeout: float) -> int:
    payload = json.dumps(
        {"jsonrpc": "2.0", "id": 1, "method": method, "params": []}
    ).encode("utf-8")
    request = urllib.request.Request(
        url,
        data=payload,
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            body = response.read().decode("utf-8", errors="replace")
    except urllib.error.HTTPError as exc:
        print(f"UNHEALTHY: HTTP {exc.code} from {url}")
        return 1
    except (urllib.error.URLError, TimeoutError, OSError) as exc:
        print(f"UNHEALTHY: could not reach {url}: {exc}")
        return 1

    try:
        data = json.loads(body)
    except json.JSONDecodeError:
        print(f"UNHEALTHY: non-JSON response from {url}")
        return 1

    if isinstance(data, dict) and data.get("error"):
        print(f"UNHEALTHY: RPC error from {url}: {data['error']}")
        return 1

    result = data.get("result") if isinstance(data, dict) else None
    if not isinstance(result, dict):
        print(f"UNHEALTHY: missing result object from {url}")
        return 1

    network = result.get("network")
    if expected_network and network != expected_network:
        print(
            f"UNHEALTHY: network mismatch, expected {expected_network!r}, "
            f"got {network!r}"
        )
        return 1

    height = result.get("block_height", result.get("height", "unknown"))
    version = result.get("version", "unknown")
    print(
        f"HEALTHY: {url} network={network} version={version} "
        f"block_height={height}"
    )
    return 0


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(
        description="Check a Layers RPC endpoint (future layers_status method)."
    )
    parser.add_argument("url", help="RPC URL, e.g. http://127.0.0.1:8080/rpc")
    parser.add_argument(
        "--expected-network",
        default="layers-testnet-1",
        help="Expected network name (default: layers-testnet-1)",
    )
    parser.add_argument(
        "--method",
        default="layers_status",
        help="JSON-RPC method to call (default: layers_status)",
    )
    parser.add_argument(
        "--timeout",
        type=float,
        default=5.0,
        help="Timeout in seconds (default: 5)",
    )
    args = parser.parse_args(argv)
    if args.timeout <= 0:
        parser.error("--timeout must be positive")
    return check(args.url, args.expected_network, args.method, args.timeout)


if __name__ == "__main__":
    sys.exit(main())
