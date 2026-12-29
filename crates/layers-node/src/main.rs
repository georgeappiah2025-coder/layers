//! Layers node CLI — Day 1 testnet prototype.
//!
//! This binary intentionally does not run networking or consensus yet.
//! `run --dev` prints the planned boot sequence and exits cleanly so nobody
//! mistakes this skeleton for a live chain.

use std::env;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const NETWORK: &str = "layers-testnet-1";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The Day 1 genesis template.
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
    "status": "planned, not yet implemented in layers-node"
  },
  "execution": {
    "vm": "move",
    "status": "planned, Move VM integration not yet implemented in layers-node"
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
         \x20   layers-node run --dev\n\
         \n\
         init    Write genesis.json for {NETWORK} (refuses to overwrite)\n\
         status  Print network, version and testnet warning\n\
         run     Day 1 boot-sequence stub only; no networking or consensus yet"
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
    println!("  status:   Day 1 prototype; networking and consensus not yet implemented");
    println!("WARNING: testnet prototype only. No mainnet, no real funds, not audited.");
    ExitCode::SUCCESS
}

fn cmd_run(args: &[String]) -> ExitCode {
    if !args.iter().any(|a| a == "--dev") {
        eprintln!("error: only `layers-node run --dev` exists on Day 1");
        print_usage();
        return ExitCode::from(2);
    }
    if args.iter().any(|a| a != "--dev") {
        eprintln!("error: unknown run argument");
        print_usage();
        return ExitCode::from(2);
    }

    println!("Layers node {VERSION} starting in --dev mode");
    println!("  network: {NETWORK}");
    println!("Boot sequence (stub):");
    println!("  [stub] load genesis and validator set");
    println!("  [stub] open local storage");
    println!("  [stub] start peer networking");
    println!("  [stub] start Snowman-style consensus");
    println!("  [stub] start Move execution");
    println!("  [stub] start RPC");
    println!("Not yet networking or consensus: no peers were contacted, no blocks");
    println!("were produced, and this is not a live chain. Exiting cleanly.");
    println!("WARNING: testnet prototype only. No mainnet, no real funds, not audited.");
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("init") => cmd_init(&args[1..]),
        Some("status") if args.len() == 1 => cmd_status(),
        Some("run") => cmd_run(&args[1..]),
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
