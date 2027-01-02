//! Layers node CLI — Day 4 testnet prototype (Sui Move switch day).
//!
//! `run --dev` produces blocks on a single in-memory node (see
//! [`chain::SingleNodeChain`]). It does not run networking, consensus
//! finality or Move execution, and persists nothing, so nobody mistakes it
//! for a live chain.

mod chain;
// Admission checks and counters land on Day 5 ahead of the run loop
// consuming the pool, so most of the module is exercised by its tests
// only until block production takes transactions from it.
#[allow(dead_code)]
mod txpool;
mod vm;

use std::env;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const NETWORK: &str = "layers-testnet-1";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The genesis template.
///
/// Deterministic on purpose: `layers-node init` writes exactly this, and
/// `chain/genesis.template.json` in the repo is a copy of it. Validator
/// public keys are placeholders, not real keys. They must be replaced with
/// keys generated offline by each validator operator before any network
/// with real processes is started.
fn genesis_json() -> &'static str {
    r#"{
  "network": "layers-testnet-1",
  "chain_name": "Layers Testnet",
  "genesis_version": 1,
  "testnet_only": true,
  "native_coin": {
    "symbol": "tLAY",
    "decimals": 8,
    "note": "Testnet gas coin only. No value, no token sale."
  },
  "consensus": {
    "family": "snowman-style sampling",
    "status": "Snowman-style state machine implemented in layers-consensus, not yet networked; single-node block production in layers-node"
  },
  "execution": {
    "vm": "sui-move (move-vm-runtime)",
    "dialect": "sui move (object model)",
    "licence": "Apache-2.0 (pinned revision inventory pending Day 9)",
    "framework_address": "0x0 placeholder; published package address assigned at genesis/publish",
    "status": "planned, not yet embedded in layers-node; Day 9 coin transfer executing in the Rust node is the proof",
    "genesis_objects": [
      "TreasuryCap for tLAY (8 decimals), held by the genesis mint authority",
      "AdminCap for validator-set administration",
      "shared ValidatorSet object, created at genesis",
      "Clock object, created at genesis and advanced by consensus",
      "identity registry is an owned object per owner, verified off-chain; it is not a shared genesis object"
    ]
  },
  "validators": [
    {
      "id": "validator-1",
      "public_key": "PLACEHOLDER_REPLACE_WITH_OFFLINE_GENERATED_PUBLIC_KEY_1",
      "voting_power": 20
    },
    {
      "id": "validator-2",
      "public_key": "PLACEHOLDER_REPLACE_WITH_OFFLINE_GENERATED_PUBLIC_KEY_2",
      "voting_power": 20
    },
    {
      "id": "validator-3",
      "public_key": "PLACEHOLDER_REPLACE_WITH_OFFLINE_GENERATED_PUBLIC_KEY_3",
      "voting_power": 20
    },
    {
      "id": "validator-4",
      "public_key": "PLACEHOLDER_REPLACE_WITH_OFFLINE_GENERATED_PUBLIC_KEY_4",
      "voting_power": 20
    },
    {
      "id": "validator-5",
      "public_key": "PLACEHOLDER_REPLACE_WITH_OFFLINE_GENERATED_PUBLIC_KEY_5",
      "voting_power": 20
    }
  ],
  "warnings": [
    "Testnet prototype only. No mainnet, no real funds, not audited.",
    "Placeholder validator keys must be replaced before starting a real validator set.",
    "Never put private keys or mnemonics in this file or in the repository."
  ]
}
"#
}

fn print_usage() {
    eprintln!(
        "layers-node {VERSION} — Layers testnet prototype\n\
         \n\
         USAGE:\n\
         \x20   layers-node init [--out <path>]\n\
         \x20   layers-node status\n\
         \x20   layers-node run --dev [--blocks N]\n\
         \x20   layers-node vm\n\
         \n\
         init    Write genesis.json for {NETWORK} (refuses to overwrite)\n\
         status  Print network, version and testnet warning\n\
         run     Produce N empty blocks (default 3, max 1000) on a single\n\
         \x20       in-memory dev node; no peers, no consensus finality,\n\
         \x20       no Move execution, nothing persisted\n\
         vm      Print Move VM backend and execution status as JSON\n\
         \x20       (`vm smoke` is the same report); execution is not\n\
         \x20       enabled until the Day 9 coin-transfer proof"
    );
}

/// Write genesis to `path`, refusing to overwrite an existing file.
fn write_genesis(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(genesis_json().as_bytes())?;
    file.sync_all()
}

fn cmd_init(args: &[String]) -> ExitCode {
    let mut out = PathBuf::from("genesis.json");
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" | "--path" | "-o" => {
                i += 1;
                match args.get(i) {
                    Some(p) => out = PathBuf::from(p),
                    None => {
                        eprintln!("error: --out needs a path");
                        return ExitCode::from(2);
                    }
                }
            }
            other if !other.starts_with('-') => out = PathBuf::from(other),
            other => {
                eprintln!("error: unknown init argument: {other}");
                print_usage();
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    match write_genesis(&out) {
        Ok(()) => {
            println!("Wrote genesis for {NETWORK} to {}", out.display());
            println!("5 placeholder validators included. Replace placeholder public keys");
            println!("with keys generated offline before starting any real validator set.");
            println!("WARNING: testnet prototype only. No mainnet, no real funds, not audited.");
            ExitCode::SUCCESS
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            eprintln!(
                "error: {} already exists; refusing to overwrite genesis",
                out.display()
            );
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("error: could not write {}: {e}", out.display());
            ExitCode::FAILURE
        }
    }
}

fn cmd_status() -> ExitCode {
    println!("Layers node");
    println!("  network:  {NETWORK}");
    println!("  version:  {VERSION}");
    println!("  coin:     tLAY (8 decimals, testnet only, no value)");
    println!("  status:   Day 4 prototype; Sui Move chosen but not embedded, single-node in-memory block production, networking and consensus finality not yet implemented");
    println!("WARNING: testnet prototype only. No mainnet, no real funds, not audited.");
    ExitCode::SUCCESS
}

fn cmd_run(args: &[String]) -> ExitCode {
    let mut dev = false;
    let mut blocks: u64 = 3;
    let mut blocks_seen = false;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "--dev" {
            dev = true;
        } else if arg == "--blocks" || arg.starts_with("--blocks=") {
            if blocks_seen {
                eprintln!("error: --blocks given more than once");
                print_usage();
                return ExitCode::from(2);
            }
            blocks_seen = true;
            let value = if arg == "--blocks" {
                i += 1;
                match args.get(i) {
                    Some(v) => v.as_str(),
                    None => {
                        eprintln!("error: --blocks needs a value (0..=1000)");
                        return ExitCode::from(2);
                    }
                }
            } else {
                &arg["--blocks=".len()..]
            };
            match value.parse::<u64>() {
                Ok(n) if n <= 1000 => blocks = n,
                _ => {
                    eprintln!("error: --blocks must be an integer in 0..=1000, got {value:?}");
                    return ExitCode::from(2);
                }
            }
        } else {
            eprintln!("error: unknown run argument: {arg}");
            print_usage();
            return ExitCode::from(2);
        }
        i += 1;
    }
    if !dev {
        eprintln!("error: only `layers-node run --dev [--blocks N]` exists in this prototype");
        print_usage();
        return ExitCode::from(2);
    }

    let genesis_timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut chain = match chain::SingleNodeChain::dev(genesis_timestamp) {
        Ok(chain) => chain,
        Err(problems) => {
            for problem in &problems {
                eprintln!("error: invalid dev genesis: {problem}");
            }
            return ExitCode::FAILURE;
        }
    };

    println!("Layers node {VERSION} starting in --dev mode");
    println!("  network: {}", chain.genesis().network_name);
    println!("  mode:    single node, in-memory only; no peers, no consensus");
    println!("           finality, no Move execution, nothing persisted");
    println!(
        "  validators: {} dev placeholders, total stake weight {}",
        chain.validator_set().len(),
        chain.validator_set().total_stake_weight()
    );
    let genesis = chain.tip().clone();
    println!(
        "  genesis: height {} hash {} proposer {}",
        genesis.height,
        genesis.hash().to_hex(),
        genesis.proposer.to_hex()
    );
    for n in 1..=blocks {
        match chain.produce_block(Vec::new(), genesis_timestamp + n) {
            Ok(block) => println!(
                "  block:   height {} hash {} proposer {}",
                block.height,
                block.hash().to_hex(),
                block.proposer.to_hex()
            ),
            Err(problems) => {
                for problem in &problems {
                    eprintln!("error: could not produce block {n}: {problem}");
                }
                return ExitCode::FAILURE;
            }
        }
    }
    println!(
        "Produced {blocks} empty block(s) in memory; tip height {}, {} block(s) held.",
        chain.height(),
        chain.blocks().len()
    );
    println!("This is not a live chain: no peers were contacted, no consensus");
    println!("finality was reached, no Move code ran, and nothing was persisted.");
    println!("WARNING: testnet prototype only. No mainnet, no real funds, not audited.");
    ExitCode::SUCCESS
}

fn cmd_vm() -> ExitCode {
    // Pure JSON on stdout so scripts can parse it; the testnet warning
    // travels inside the JSON rather than around it.
    print!("{}", vm::VmStatus::current().to_json());
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("init") => cmd_init(&args[1..]),
        Some("status") if args.len() == 1 => cmd_status(),
        Some("run") => cmd_run(&args[1..]),
        Some("vm") if args.len() == 1 || (args.len() == 2 && args[1] == "smoke") => cmd_vm(),
        Some("help" | "--help" | "-h") => {
            print_usage();
            ExitCode::SUCCESS
        }
        Some("--version" | "-V") => {
            println!("layers-node {VERSION}");
            ExitCode::SUCCESS
        }
        _ => {
            print_usage();
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genesis_is_layers_testnet_with_five_placeholder_validators() {
        let g = genesis_json();
        assert!(g.contains("\"network\": \"layers-testnet-1\""));
        assert!(g.contains("\"symbol\": \"tLAY\""));
        assert_eq!(g.matches("\"id\": \"validator-").count(), 5);
        assert_eq!(
            g.matches("PLACEHOLDER_REPLACE_WITH_OFFLINE_GENERATED_PUBLIC_KEY_")
                .count(),
            5
        );
        assert!(g.contains("\"testnet_only\": true"));
        // Day 4 Sui switch: backend, placeholder package address and the
        // genesis system objects are recorded in the template.
        assert!(g.contains("\"vm\": \"sui-move (move-vm-runtime)\""));
        assert!(g.contains("0x0 placeholder"));
        assert!(g.contains("\"genesis_objects\""));
        assert!(g.contains("TreasuryCap"));
        assert!(g.contains("shared ValidatorSet object"));
        assert!(g.contains("Clock object"));
    }

    #[test]
    fn genesis_has_no_secret_fields() {
        let g = genesis_json().to_lowercase();
        assert!(!g.contains("\"private_key\""));
        assert!(!g.contains("\"mnemonic\""));
    }

    #[test]
    fn write_genesis_refuses_overwrite() {
        let dir = env::temp_dir().join(format!(
            "layers-node-test-{}-{}",
            std::process::id(),
            "overwrite"
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let path = dir.join("genesis.json");

        write_genesis(&path).expect("first write succeeds");
        let err = write_genesis(&path).expect_err("second write must refuse overwrite");
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);

        let written = std::fs::read_to_string(&path).expect("read genesis");
        assert_eq!(written, genesis_json());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
